// SPDX-License-Identifier: GPL-2.0-only
//! Import a Wayland client's DMA-BUF directly into a sampled Vulkan image.
//! Implicit-sync protocol only: export a read fence and wait before sampling;
//! the compositor completes its submission before releasing a client buffer.
use ash::vk;
use grafito_wayland_lab::native::{AllocatorBuffer,DmaFormat,DmaFourcc,DmaModifier,DmaWindow,Dmabuf,WeakDmabuf};
use std::{collections::HashMap,os::fd::{AsFd,AsRawFd,BorrowedFd,FromRawFd,IntoRawFd,OwnedFd},time::{Duration,Instant}};
use crate::Res;
const DMA:vk::ExternalMemoryHandleTypeFlags=vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT;
const MAX_BYTES:u64=256*1024*1024;
pub(crate) const MAX_IMAGES:usize=48;
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct CacheStats {
    pub live:usize,
    pub referenced_bytes:u64,
    pub peak_live:usize,
    pub peak_referenced_bytes:u64,
    pub pruned:u64,
    pub pruned_bytes:u64,
}
fn cache_capacity_ok(live:usize,used:u64,request:u64)->bool{
    live<MAX_IMAGES&&request>0&&request<=MAX_BYTES&&used.checked_add(request).is_some_and(|n|n<=MAX_BYTES)
}
/// Weak keys are authoritative: even an invisible client buffer may still be
/// owned/reused by Wayland. Never evict a strong/live buffer merely to save bytes.
fn prune_dead<T>(images:&mut HashMap<WeakDmabuf,T>,completed:bool,bytes:impl Fn(&T)->u64)->(u64,u64){
    if !completed{return (0,0);}
    let mut removed=0u64;let mut released=0u64;
    images.retain(|k,t|{
        if !k.is_gone(){return true;}
        removed=removed.saturating_add(1);
        released=released.saturating_add(bytes(t));false
    });
    (removed,released)
}
#[derive(Clone,Copy)]
struct Format { code:DmaFourcc, modifier:u64, vk:vk::Format, opaque:bool }
pub struct Importer {
    dev:ash::Device,
    instance:ash::Instance,
    memory_props:vk::PhysicalDeviceMemoryProperties,
    formats:Vec<Format>,
    layout:vk::DescriptorSetLayout,
    sampler:vk::Sampler,
    images:HashMap<WeakDmabuf,Texture>,
    pub imports:u64,
    pub draws:u64,
    cache:CacheStats,
    gpu_pending:bool,
    pending:HashMap<WeakDmabuf,OwnedFd>,
    attempt:HashMap<WeakDmabuf,FenceState>,
    pending_generation:Option<u64>,
    blocked:Option<(u64,Instant)>,
    pub fence_exports:u64, pub fence_reuses:u64, pub fence_queries:u64, pub attempt_reuses:u64, pub quarantines:u64,
}
impl Drop for Importer{fn drop(&mut self){crate::guardian::mark(crate::guardian::Stage::Cleanup);unsafe{let _=self.dev.device_wait_idle();} self.images.clear();}}
struct Texture {
    dev:ash::Device,
    image:vk::Image,
    memory:vk::DeviceMemory,
    view:vk::ImageView,
    pool:vk::DescriptorPool,
    set:vk::DescriptorSet,
    bytes:u64,
}
impl Drop for Texture{
    fn drop(&mut self){unsafe{
        self.dev.destroy_descriptor_pool(self.pool,None);
        self.dev.destroy_image_view(self.view,None);
        self.dev.destroy_image(self.image,None);
        self.dev.free_memory(self.memory,None);
    }}
}
#[repr(C)]
struct ExportSyncFile{flags:u32,fd:i32}
fn dma_fence(d:&Dmabuf)->Res<OwnedFd>{
    let f=d.handles().next().ok_or("missing dma plane")?;
    // _IOWR('b', 2, struct dma_buf_export_sync_file), Linux x86_64.
    // Reject ordinary files masquerading as buffers; no mapping or CPU read.
    let mut info=ExportSyncFile{flags:1,fd:-1};
    if unsafe{libc::ioctl(f.as_raw_fd(),0xc0086202u64,&mut info)}!=0{
        return Err(std::io::Error::last_os_error().into());
    }
    if info.fd<0{return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,"dma fence fd missing").into());}
    Ok(unsafe{OwnedFd::from_raw_fd(info.fd)})
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum FenceState { Ready, Pending, Invalid }
/// Within ONE preparation attempt only: one export/query per distinct buffer.
/// Ready is never retained across attempts, even for the same generation.
fn attempt_state<K:Eq+std::hash::Hash>(cache:&mut HashMap<K,FenceState>,key:K,
    inspect:impl FnOnce()->FenceState)->(FenceState,bool){
    match cache.entry(key){
        std::collections::hash_map::Entry::Occupied(e)=>(*e.get(),true),
        std::collections::hash_map::Entry::Vacant(e)=>{let state=inspect();e.insert(state);(state,false)}
    }
}
fn memory_index(req:u32,fd:u32,count:u32)->Option<u32>{
    (0..count.min(32)).find(|i|(req&fd)&(1u32<<i)!=0)
}
/// Linux sync_file UAPI: a signaled fence can also represent producer failure.
/// Poll is a wake notification only; query aggregate status without allocating
/// the optional per-fence array. See include/uapi/linux/sync_file.h.
#[repr(C)]
struct SyncFileInfo { name:[u8;32], status:i32, flags:u32, num_fences:u32, pad:u32, fence_info:u64 }
const SYNC_IOC_FILE_INFO:libc::c_ulong=0xc0383e04;
const _:()=assert!(core::mem::size_of::<SyncFileInfo>()==56);
fn sync_state(result:i32,status:i32,transient:bool)->FenceState{
    if result!=0{return if transient{FenceState::Pending}else{FenceState::Invalid};}
    match status{1=>FenceState::Ready,0=>FenceState::Pending,_=>FenceState::Invalid}
}
fn query_fence(f:&OwnedFd)->FenceState{
    let mut info=SyncFileInfo{name:[0;32],status:0,flags:0,num_fences:0,pad:0,fence_info:0};
    let result=unsafe{libc::ioctl(f.as_raw_fd(),SYNC_IOC_FILE_INFO,&mut info)};
    let transient=result!=0&&matches!(std::io::Error::last_os_error().kind(),std::io::ErrorKind::Interrupted|std::io::ErrorKind::WouldBlock);
    sync_state(result,info.status,transient)
}
/// Kernel-backed PRIME/sync_file fixture, reachable only via QEMU-only
/// command. No sampled client image or actual GPU work is claimed.
pub fn probe_kernel_dma_fence(fd:OwnedFd,pitch:u32)->Res<()>{
    use grafito_wayland_lab::native::DmaFlags;
    let mut b=Dmabuf::builder((64,64),DmaFourcc::Xrgb8888,DmaModifier::Linear,DmaFlags::empty());
    if !b.add_plane(fd,0,0,pitch){return Err("kernel dma fixture plane".into());}
    let d=b.build().ok_or("kernel dma fixture incomplete")?;
    if !valid_size(64,64,pitch,0){return Err("kernel dma fixture pitch".into());}
    let mut states=HashMap::with_capacity(1);
    let mut exports=0u32;let mut queries=0u32;let mut reuses=0u32;
    for _ in 0..2{
        states.clear();
        for _ in 0..512{
            let (value,reused)=attempt_state(&mut states,d.weak(),||{
                let f=match dma_fence(&d){Ok(f)=>f,Err(_)=>return FenceState::Invalid};
                exports+=1;queries+=1;query_fence(&f)
            });
            if value!=FenceState::Ready{return Err("kernel exported fence not ready".into());}
            reuses+=u32::from(reused);
        }
    }
    if (exports,queries,reuses)!=(2,2,1022){return Err("kernel dma dedup counts".into());}
    println!("GRAFITO_REAL_DMA_FENCE_PASS exports={exports} queries={queries} repeated_refs=1024 same_attempt_reuses={reuses} fresh_attempt=true scope=virtio_gpu_prime_no_gpu_work");
    Ok(())
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Blocked { Pending(u64), Invalid(u64), TimedOut(u64) }
const MAX_PENDING:Duration=Duration::from_secs(5);
fn pending_outcome(previous:&mut Option<(u64,Instant)>,id:u64,now:Instant)->Blocked{
    if previous.as_ref().is_none_or(|(old,_)|*old!=id){*previous=Some((id,now));}
    if previous.as_ref().is_some_and(|(_,since)|now.saturating_duration_since(*since)>=MAX_PENDING){Blocked::TimedOut(id)}else{Blocked::Pending(id)}
}
fn valid_size(w:i32,h:i32,stride:u32,offset:u32)->bool{
    (1..=4096).contains(&w)&&(1..=4096).contains(&h)&&u64::from(stride)>=w as u64*4
        && u64::from(offset)+u64::from(stride)*h as u64<=MAX_BYTES
}
/// Strict geometry for a *TEST_ONLY* direct scanout candidate. No alpha, scale,
/// offset, clipping, rotation or second plane. It isn't permission to present.
fn exact_geometry(origin:(i32,i32),size:(i32,i32),width:u32,height:u32,
                  clip:(u32,u32,u32,u32),visible:&[(u32,u32,u32,u32)])->bool{
    let full=(0,0,width,height);
    origin==(0,0)&&size==(width as i32,height as i32)&&clip==full&&visible==[full]
}
pub fn scanout_candidate(window:&DmaWindow,width:u32,height:u32)->Option<(u32,u64,u32,u32)>{
    let d=&window.buffer;let size=d.size();let fmt=d.format();
    let clip=(window.clip.x(),window.clip.y(),window.clip.width(),window.clip.height());
    let [only]=window.visible.as_slice() else{return None};
    let visible=[(only.x(),only.y(),only.width(),only.height())];
    if !matches!(fmt.code,DmaFourcc::Xrgb8888|DmaFourcc::Xbgr8888)
        ||d.num_planes()!=1||d.y_inverted()||size.w!=width as i32||size.h!=height as i32
        ||!exact_geometry(window.origin,window.size,width,height,clip,&visible){return None}
    let stride=d.strides().next()?;let offset=d.offsets().next()?;
    if !valid_size(size.w,size.h,stride,offset){return None}
    Some((fmt.code as u32,u64::from(fmt.modifier),stride,offset))
}
impl Importer {
    pub fn new(inst:&ash::Instance,dev:&ash::Device,p:vk::PhysicalDevice,layout:vk::DescriptorSetLayout,sampler:vk::Sampler)->Res<Self>{
        let mut formats=Vec::new();
        for (code,vk,opaque) in [
            (DmaFourcc::Argb8888,vk::Format::B8G8R8A8_UNORM,false),
            (DmaFourcc::Xrgb8888,vk::Format::B8G8R8A8_UNORM,true),
            (DmaFourcc::Abgr8888,vk::Format::R8G8B8A8_UNORM,false),
            (DmaFourcc::Xbgr8888,vk::Format::R8G8B8A8_UNORM,true),
        ]{
            let mut list=vk::DrmFormatModifierPropertiesListEXT::default();
            unsafe{inst.get_physical_device_format_properties2(p,vk,&mut vk::FormatProperties2::default().push_next(&mut list));}
            if list.drm_format_modifier_count>4096{return Err("excessive DMA format modifiers".into());}
            let mut mods=vec![vk::DrmFormatModifierPropertiesEXT::default();list.drm_format_modifier_count as usize];
            let mut list=vk::DrmFormatModifierPropertiesListEXT::default().drm_format_modifier_properties(&mut mods);
            unsafe{inst.get_physical_device_format_properties2(p,vk,&mut vk::FormatProperties2::default().push_next(&mut list));}
            let n=list.drm_format_modifier_count as usize;
            if n>mods.len(){return Err("changed DMA format modifiers".into());}
            for m in mods.into_iter().take(n){
                if m.drm_format_modifier_plane_count!=1||!m.drm_format_modifier_tiling_features.contains(vk::FormatFeatureFlags::SAMPLED_IMAGE){continue;}
                let mut ext=vk::PhysicalDeviceExternalImageFormatInfo::default().handle_type(DMA);
                let mut modi=vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default().drm_format_modifier(m.drm_format_modifier).sharing_mode(vk::SharingMode::EXCLUSIVE);
                let info=vk::PhysicalDeviceImageFormatInfo2::default().format(vk).ty(vk::ImageType::TYPE_2D).tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT).usage(vk::ImageUsageFlags::SAMPLED).push_next(&mut ext).push_next(&mut modi);
                let mut ex=vk::ExternalImageFormatProperties::default();
                if unsafe{inst.get_physical_device_image_format_properties2(p,&info,&mut vk::ImageFormatProperties2::default().push_next(&mut ex))}.is_ok()
                    &&ex.external_memory_properties.external_memory_features.contains(vk::ExternalMemoryFeatureFlags::IMPORTABLE)
                    &&ex.external_memory_properties.compatible_handle_types.contains(DMA){
                    formats.push(Format{code,modifier:m.drm_format_modifier,vk,opaque});
                }
            }
        }
        // Immutable for this physical-device lifetime. Do not query Vulkan
        // again for every imported client's texture.
        let memory_props=unsafe{inst.get_physical_device_memory_properties(p)};
        Ok(Self{dev:dev.clone(),instance:inst.clone(),memory_props,formats,layout,sampler,images:HashMap::new(),imports:0,draws:0,cache:CacheStats::default(),gpu_pending:false,pending:HashMap::with_capacity(MAX_IMAGES),attempt:HashMap::with_capacity(MAX_IMAGES),pending_generation:None,blocked:None,fence_exports:0,fence_reuses:0,fence_queries:0,attempt_reuses:0,quarantines:0})
    }
    pub fn formats(&self)->Vec<DmaFormat>{self.formats.iter().map(|f|DmaFormat{code:f.code,modifier:DmaModifier::from(f.modifier)}).collect()}
    pub fn cache_stats(&self)->CacheStats{
        CacheStats{live:self.images.len(),referenced_bytes:self.images.values().map(|t|t.bytes).sum(),..self.cache}
    }
    /// Call at a frame boundary only, after every submission that could sample
    /// these images has completed. Direct client scanout is TEST_ONLY, so KMS
    /// owns our compositor framebuffer, never these sampled textures.
    pub fn prune_completed(&mut self,all_submissions_completed:bool){
        let (removed,bytes)=prune_dead(&mut self.images,all_submissions_completed&&!self.gpu_pending,|t|t.bytes);
        if removed==0{return;}
        self.cache.pruned=self.cache.pruned.saturating_add(removed);
        self.cache.pruned_bytes=self.cache.pruned_bytes.saturating_add(bytes);
        let s=self.cache_stats();
        println!("GRAFITO_CLIENT_DMA_PRUNE removed={removed} referenced_bytes_released={bytes} live={} referenced_bytes={} total_pruned={} peak_live={} peak_referenced_bytes={}",s.live,s.referenced_bytes,s.pruned,s.peak_live,s.peak_referenced_bytes);
    }
    pub fn set_gpu_pending(&mut self,pending:bool){self.gpu_pending=pending;}
    pub fn import(&mut self,d:&Dmabuf)->Res<()>{
        // Wayland can import while a composition submission is in flight.
        // Never prune then; the frame also pins Dmabuf keys and protocol leases.
        // Admission retains the existing hard count/byte budget.
        self.prune_completed(true);
        if self.images.contains_key(&d.weak()){return Ok(());}
        let size=d.size();let fmt=d.format();
        let format=self.formats.iter().copied().find(|f|f.code==fmt.code&&f.modifier==u64::from(fmt.modifier)).ok_or("unsupported client DMA format")?;
        if d.num_planes()!=1||d.y_inverted(){return Err("multi-plane or inverted DMA buffer unsupported".into());}
        let stride=d.strides().next().ok_or("missing stride")?;
        let offset=d.offsets().next().ok_or("missing offset")?;
        if !valid_size(size.w,size.h,stride,offset){return Err("invalid DMA dimensions/stride".into());}
        let _=dma_fence(d)?;
        if self.images.len()>=MAX_IMAGES{return Err("client GPU texture limit".into());}
        let mut tex=Texture{dev:self.dev.clone(),image:vk::Image::null(),memory:vk::DeviceMemory::null(),view:vk::ImageView::null(),pool:vk::DescriptorPool::null(),set:vk::DescriptorSet::null(),bytes:0};
        unsafe{
            let plane=[vk::SubresourceLayout{offset:offset as u64,size:0,row_pitch:stride as u64,array_pitch:0,depth_pitch:0}];
            let mut explicit=vk::ImageDrmFormatModifierExplicitCreateInfoEXT::default().drm_format_modifier(format.modifier).plane_layouts(&plane);
            let mut external=vk::ExternalMemoryImageCreateInfo::default().handle_types(DMA);
            tex.image=self.dev.create_image(&vk::ImageCreateInfo::default().image_type(vk::ImageType::TYPE_2D).format(format.vk).extent(vk::Extent3D{width:size.w as u32,height:size.h as u32,depth:1}).mip_levels(1).array_layers(1).samples(vk::SampleCountFlags::TYPE_1).tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT).usage(vk::ImageUsageFlags::SAMPLED).sharing_mode(vk::SharingMode::EXCLUSIVE).push_next(&mut explicit).push_next(&mut external),None)?;
            let r=self.dev.get_image_memory_requirements(tex.image);
            let used=self.images.values().map(|t|t.bytes).sum::<u64>();
            if !cache_capacity_ok(self.images.len(),used,r.size){return Err("DMA texture memory budget".into());}
            let fd=d.handles().next().ok_or("missing fd")?.try_clone_to_owned()?;
            let loader=ash::khr::external_memory_fd::Device::new(&self.instance,&self.dev);
            let mut props=vk::MemoryFdPropertiesKHR::default();
            loader.get_memory_fd_properties(DMA,fd.as_raw_fd(),&mut props)?;
            // The fd-specific bits remain mandatory; device-wide memory
            // properties were cached at negotiation, not guessed.
            let index=memory_index(r.memory_type_bits,props.memory_type_bits,self.memory_props.memory_type_count).ok_or("client DMA memory type mismatch")?;
            let mut dma=vk::ImportMemoryFdInfoKHR::default().handle_type(DMA).fd(fd.as_raw_fd());
            let mut dedicated=vk::MemoryDedicatedAllocateInfo::default().image(tex.image);
            tex.memory=self.dev.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(r.size).memory_type_index(index).push_next(&mut dma).push_next(&mut dedicated),None)?;
            let _=fd.into_raw_fd(); // Vulkan owns the duplicate only after successful allocation.
            self.dev.bind_image_memory(tex.image,tex.memory,0)?;
            tex.bytes=r.size;
            let components=if format.opaque{vk::ComponentMapping::default().a(vk::ComponentSwizzle::ONE)}else{vk::ComponentMapping::default()};
            tex.view=self.dev.create_image_view(&vk::ImageViewCreateInfo::default().image(tex.image).view_type(vk::ImageViewType::TYPE_2D).format(format.vk).components(components).subresource_range(range()),None)?;
            let sizes=[vk::DescriptorPoolSize{ty:vk::DescriptorType::SAMPLED_IMAGE,descriptor_count:1},vk::DescriptorPoolSize{ty:vk::DescriptorType::SAMPLER,descriptor_count:1}];
            tex.pool=self.dev.create_descriptor_pool(&vk::DescriptorPoolCreateInfo::default().max_sets(1).pool_sizes(&sizes),None)?;
            tex.set=self.dev.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default().descriptor_pool(tex.pool).set_layouts(&[self.layout]))?[0];
            let image=[vk::DescriptorImageInfo::default().image_view(tex.view).image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let sampler=[vk::DescriptorImageInfo::default().sampler(self.sampler)];
            self.dev.update_descriptor_sets(&[
                vk::WriteDescriptorSet::default().dst_set(tex.set).dst_binding(0).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&image),
                vk::WriteDescriptorSet::default().dst_set(tex.set).dst_binding(1).descriptor_type(vk::DescriptorType::SAMPLER).image_info(&sampler)],&[]);
        }
        self.images.insert(d.weak(),tex);self.imports+=1;
        let stats=self.cache_stats();
        self.cache.peak_live=self.cache.peak_live.max(stats.live);
        self.cache.peak_referenced_bytes=self.cache.peak_referenced_bytes.max(stats.referenced_bytes);
        println!("GRAFITO_CLIENT_DMA_IMPORT {}x{} fourcc={:?} modifier=0x{:x}",size.w,size.h,fmt.code,format.modifier);
        Ok(())
    }
    /// A pending sync-file is a snapshot of the producer dependency. Re-use
    /// only while the scene/commit generation is unchanged; never cache Ready.
    pub fn pending_fds(&self)->impl Iterator<Item=BorrowedFd<'_>>{
        self.pending.values().map(|fd|fd.as_fd())
    }
    pub fn prepare(&mut self,windows:&[DmaWindow],generation:u64,draws:&mut Vec<DrawClient>)->(usize,Option<Blocked>){
        draws.clear();
        if self.pending_generation!=Some(generation){self.pending.clear();self.pending_generation=Some(generation);}
        self.attempt.clear(); // no Ready state survives a call
        let mut ready_surfaces=0;let mut pending_id=None;
        for w in windows {
            if w.visible.is_empty(){continue;}
            let key=w.buffer.weak();
            let Some(t)=self.images.get(&key) else{self.pending.clear();self.blocked=None;draws.clear();return (0,Some(Blocked::Invalid(w.id)));};
            let (state,reused)=attempt_state(&mut self.attempt,key.clone(),||{
                if !self.pending.contains_key(&key){
                    match dma_fence(&w.buffer){
                        Ok(fd)=>{self.fence_exports=self.fence_exports.saturating_add(1);self.pending.insert(key.clone(),fd);}
                        Err(e)=>{
                            return if e.downcast_ref::<std::io::Error>().is_some_and(|e|matches!(e.kind(),std::io::ErrorKind::Interrupted|std::io::ErrorKind::WouldBlock)){
                                FenceState::Pending
                            }else{FenceState::Invalid};
                        }
                    }
                }else{self.fence_reuses=self.fence_reuses.saturating_add(1);}
                self.fence_queries=self.fence_queries.saturating_add(1);
                let result=query_fence(&self.pending[&key]);
                if result==FenceState::Ready{self.pending.remove(&key);}
                result
            });
            if reused{self.attempt_reuses=self.attempt_reuses.saturating_add(1);}
            match state{
                FenceState::Pending=>{pending_id.get_or_insert(w.id);continue;}
                FenceState::Invalid=>{self.pending.clear();self.blocked=None;draws.clear();return (0,Some(Blocked::Invalid(w.id)));}
                FenceState::Ready=>{}
            }
            ready_surfaces+=1;
            for r in &w.visible{
                draws.push(DrawClient{image:t.image,set:t.set,origin:w.origin,size:w.size,clip:(r.x(),r.y(),r.width(),r.height())});
            }
        }
        if let Some(id)=pending_id {
            let outcome=pending_outcome(&mut self.blocked,id,Instant::now());
            if matches!(outcome,Blocked::TimedOut(_)){self.pending.clear();self.blocked=None;}
            draws.clear();return (0,Some(outcome));
        }
        self.blocked=None;self.pending.clear();
        self.draws+=draws.len() as u64;(ready_surfaces,None)
    }

}
pub struct DrawClient{image:vk::Image,pub set:vk::DescriptorSet,origin:(i32,i32),size:(i32,i32),clip:(u32,u32,u32,u32)}
fn range()->vk::ImageSubresourceRange{vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1)}
/// Build the ownership list once per submission. The same imported image
/// can appear in many visible clips. Keep the original order of first use.
pub struct Transfers {
    barriers: Vec<vk::ImageMemoryBarrier<'static>>,
    seen: std::collections::HashSet<vk::Image>,
}
impl Transfers {
    pub fn new() -> Self {
        Self { barriers: Vec::with_capacity(MAX_IMAGES), seen: std::collections::HashSet::with_capacity(MAX_IMAGES) }
    }
    pub fn prepare(&mut self, q: u32, draws: &[DrawClient]) -> Res<()> {
        self.barriers.clear();
        self.seen.clear();
        // Single-image fullscreen frames need no hash table operations.
        for d in draws {
            if self.barriers.last().is_some_and(|b| b.image == d.image) { continue; }
            if draws.len() > 1 && !self.seen.insert(d.image) { continue; }
            if self.barriers.len() == MAX_IMAGES {
                self.barriers.clear();
                return Err("DMA image count exceeds importer capacity".into());
            }
            self.barriers.push(vk::ImageMemoryBarrier::default()
                .image(d.image).subresource_range(range())
                .old_layout(vk::ImageLayout::GENERAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_FOREIGN_EXT)
                .dst_queue_family_index(q).dst_access_mask(vk::AccessFlags::SHADER_READ));
        }
        Ok(())
    }
    fn reverse(&mut self) {
        for b in &mut self.barriers {
            std::mem::swap(&mut b.old_layout, &mut b.new_layout);
            std::mem::swap(&mut b.src_queue_family_index, &mut b.dst_queue_family_index);
            std::mem::swap(&mut b.src_access_mask, &mut b.dst_access_mask);
        }
    }
    /// SAFETY: these are host-side parameters copied during command recording.
    /// Texture lifetime remains pinned by the importer until GPU retirement.
    pub unsafe fn record(&mut self, dev:&ash::Device, cmd:vk::CommandBuffer, acquire:bool) {
        if self.barriers.is_empty() { return; }
        use vk::PipelineStageFlags as Stage;
        let (src,dst) = if acquire {
            (Stage::TOP_OF_PIPE, Stage::FRAGMENT_SHADER)
        } else {
            self.reverse();
            (Stage::FRAGMENT_SHADER, Stage::BOTTOM_OF_PIPE)
        };
        dev.cmd_pipeline_barrier(cmd,src,dst,vk::DependencyFlags::empty(),&[],&[],&self.barriers);
    }
}

#[cfg(test)]
mod transfer_tests {
    use super::*;
    use ash::vk::Handle;
    fn draw(id:u64)->DrawClient {
        let mut d=DrawClient::fixture(vk::DescriptorSet::null());
        d.image=vk::Image::from_raw(id);
        d
    }
    #[test]
    fn duplicate_clips_reverse_exactly_once_and_do_not_leak_between_frames() {
        let mut t=Transfers::new();
        let base=t.barriers.as_ptr();
        t.prepare(7,&[draw(4),draw(4),draw(9),draw(4)]).unwrap();
        assert_eq!(t.barriers.iter().map(|b|b.image.as_raw()).collect::<Vec<_>>(),[4,9]);
        assert_eq!(t.barriers[0].dst_access_mask,vk::AccessFlags::SHADER_READ);
        t.reverse();
        for b in &t.barriers {
            assert_eq!((b.src_queue_family_index,b.dst_queue_family_index),(7,vk::QUEUE_FAMILY_FOREIGN_EXT));
            assert_eq!((b.old_layout,b.new_layout),(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,vk::ImageLayout::GENERAL));
            assert_eq!((b.src_access_mask,b.dst_access_mask),(vk::AccessFlags::SHADER_READ,vk::AccessFlags::empty()));
        }
        t.prepare(2,&[draw(9)]).unwrap();
        assert_eq!(t.barriers[0].dst_queue_family_index,2);
        assert!(t.seen.is_empty());
        t.prepare(7,&[]).unwrap();
        assert!(t.barriers.is_empty());
        assert_eq!(base,t.barriers.as_ptr());
    }
    #[test]
    fn fail_closed_above_import_budget() {
        let mut t=Transfers::new();
        let all:Vec<_>=(1..=MAX_IMAGES as u64+1).map(draw).collect();
        t.prepare(0,&all[..MAX_IMAGES]).unwrap();
        assert_eq!(t.barriers.len(),MAX_IMAGES);
        assert!(t.prepare(0,&all).is_err());
        assert!(t.barriers.is_empty());
    }
}
impl DrawClient{
    #[cfg(test)]
    pub fn fixture(set:vk::DescriptorSet)->Self{Self{image:vk::Image::null(),set,origin:(640,0),size:(640,360),clip:(640,0,640,360)}}
    #[cfg(test)]
    pub fn fixture_full(set:vk::DescriptorSet,w:u32,h:u32)->Self{Self{image:vk::Image::null(),set,origin:(0,0),size:(w as i32,h as i32),clip:(0,0,w,h)}}
    pub fn bounds(&self,w:u32,h:u32,logical_w:u32,logical_h:u32)->Option<(vk::Viewport,vk::Rect2D)>{
        if logical_w==0||logical_h==0{return None;} let sx=w as f32/logical_w as f32;let sy=h as f32/logical_h as f32;
        let (x,y,cw,ch)=self.clip;
        let l=(x as f32*sx).floor().max(0.) as u32;let t=(y as f32*sy).floor().max(0.) as u32;
        let r=(((x+cw) as f32*sx).ceil() as u32).min(w);let b=(((y+ch) as f32*sy).ceil() as u32).min(h);
        if r<=l||b<=t||self.size.0<=0||self.size.1<=0{return None;}
        Some((vk::Viewport{x:self.origin.0 as f32*sx,y:self.origin.1 as f32*sy,width:self.size.0 as f32*sx,height:self.size.1 as f32*sy,min_depth:0.,max_depth:1.},vk::Rect2D{offset:vk::Offset2D{x:l as i32,y:t as i32},extent:vk::Extent2D{width:r-l,height:b-t}}))
    }
}
#[cfg(test)]
mod tests{use super::*;#[test]fn input_bounds(){assert!(valid_size(1920,1080,7680,0));assert!(!valid_size(1920,1080,4,0));assert!(!valid_size(0,1080,7680,0));assert!(!valid_size(8192,8192,32768,0));assert!(!valid_size(1920,1080,u32::MAX,0));}
#[test]fn ordinary_file_is_not_dmabuf(){
    use std::os::fd::FromRawFd;
    use grafito_wayland_lab::native::{DmaFlags};
    let f=unsafe{libc::memfd_create(c"grafito-invalid".as_ptr(),libc::MFD_CLOEXEC)};
    assert!(f>=0); let fd=unsafe{OwnedFd::from_raw_fd(f)};
    let mut b=Dmabuf::builder((64,64),DmaFourcc::Xrgb8888,DmaModifier::Linear,DmaFlags::empty());
    assert!(b.add_plane(fd,0,0,256));let buffer=b.build().unwrap();
    assert!(dma_fence(&buffer).is_err());
}
#[test]fn cache_limits_are_exact_and_overflow_safe(){
    assert!(cache_capacity_ok(MAX_IMAGES-1,MAX_BYTES-1,1));
    assert!(!cache_capacity_ok(MAX_IMAGES,0,1));
    assert!(!cache_capacity_ok(0,MAX_BYTES,1));
    assert!(!cache_capacity_ok(0,0,0));
    assert!(!cache_capacity_ok(0,u64::MAX,1));
}
#[test]fn dead_weak_imports_prune_only_after_completed_submission(){
    use grafito_wayland_lab::native::DmaFlags;
    fn buffer()->Dmabuf{
        let f=unsafe{libc::memfd_create(c"grafito-cache-fixture".as_ptr(),libc::MFD_CLOEXEC)};
        assert!(f>=0);
        let fd=unsafe{OwnedFd::from_raw_fd(f)};
        let mut b=Dmabuf::builder((64,64),DmaFourcc::Xrgb8888,DmaModifier::Linear,DmaFlags::empty());
        assert!(b.add_plane(fd,0,0,256));b.build().unwrap()
    }
    let live=buffer();let retained=live.clone();let dead=buffer();
    let mut images=HashMap::from([(live.weak(),8u64),(dead.weak(),16u64)]);
    drop(dead);drop(live);
    assert_eq!(prune_dead(&mut images,false,|n|*n),(0,0));
    assert_eq!(images.len(),2);
    assert_eq!(prune_dead(&mut images,true,|n|*n),(1,16));
    assert_eq!(images.len(),1);
    assert!(images.contains_key(&retained.weak()));
    assert_eq!(prune_dead(&mut images,true,|n|*n),(0,0));
    drop(retained);
    assert_eq!(prune_dead(&mut images,true,|n|*n),(1,8));
    assert!(images.is_empty());
}
#[test]fn scanout_geometry_rejects_scaling_clipping_and_offset(){
    let full=(0,0,1920,1080);
    assert!(exact_geometry((0,0),(1920,1080),1920,1080,full,&[full]));
    assert!(!exact_geometry((1,0),(1920,1080),1920,1080,full,&[full]));
    assert!(!exact_geometry((0,0),(960,540),1920,1080,full,&[full]));
    assert!(!exact_geometry((0,0),(1920,1080),1920,1080,full,&[(0,0,1920,1079)]));
    assert!(!exact_geometry((0,0),(1920,1080),1920,1080,full,&[(0,0,960,1080),(960,0,960,1080)]));
}
#[test]fn clip_physical(){let d=DrawClient{image:vk::Image::null(),set:vk::DescriptorSet::null(),origin:(30,54),size:(1220,568),clip:(30,54,1220,568)};let(v,s)=d.bounds(1920,1080,1280,720).unwrap();assert_eq!(v.x,45.);assert_eq!(s.extent.width,1830);assert_eq!(s.offset.y,81);}}

#[cfg(test)]
mod fault_tests{
    use super::*;
    #[test]fn one_query_per_buffer_per_attempt_and_never_cache_ready_across_attempts(){
        use std::cell::Cell;
        let n=Cell::new(0);let mut cache=HashMap::with_capacity(MAX_IMAGES);
        let ready=||{n.set(n.get()+1);FenceState::Ready};
        assert_eq!(attempt_state(&mut cache,1,ready),(FenceState::Ready,false));
        for _ in 0..512{assert_eq!(attempt_state(&mut cache,1,ready),(FenceState::Ready,true));}
        assert_eq!(n.get(),1);
        assert_eq!(attempt_state(&mut cache,2,||FenceState::Pending),(FenceState::Pending,false));
        assert_eq!(attempt_state(&mut cache,2,||panic!("duplicate query")),(FenceState::Pending,true));
        cache.clear();
        assert_eq!(attempt_state(&mut cache,1,||{n.set(n.get()+1);FenceState::Invalid}),(FenceState::Invalid,false));
        assert_eq!(n.get(),2);
        assert_eq!(attempt_state(&mut cache,1,ready),(FenceState::Invalid,true));
    }
    #[test]fn memory_type_requires_fd_and_image_intersection(){
        assert_eq!(memory_index(0b1010,0b1100,4),Some(3));
        assert_eq!(memory_index(0b1010,0b0101,32),None);
        assert_eq!(memory_index(u32::MAX,1<<31,31),None);
        assert_eq!(memory_index(u32::MAX,1<<31,255),Some(31));
    }
    #[test]fn fences_distinguish_pending_ready_and_permanent_error(){
        assert_eq!(sync_state(0,0,false),FenceState::Pending);
        assert_eq!(sync_state(-1,0,true),FenceState::Pending);
        assert_eq!(sync_state(-1,0,false),FenceState::Invalid);
        assert_eq!(sync_state(0,1,false),FenceState::Ready);
        assert_eq!(sync_state(0,-libc::EIO,false),FenceState::Invalid);
        assert_eq!(sync_state(0,-libc::ETIME,false),FenceState::Invalid);
        assert_eq!(sync_state(0,2,false),FenceState::Invalid);
    }
    #[test]fn ordinary_fd_cannot_be_a_successful_sync_file(){
        let raw=unsafe{libc::memfd_create(c"grafito-not-sync".as_ptr(),libc::MFD_CLOEXEC)};
        assert!(raw>=0);let fd=unsafe{OwnedFd::from_raw_fd(raw)};
        assert_eq!(query_fence(&fd),FenceState::Invalid);
    }
    #[test]fn timeout_is_per_blocking_window_and_never_signals_completion(){
        let start=Instant::now();let mut blocked=None;
        assert_eq!(pending_outcome(&mut blocked,1,start),Blocked::Pending(1));
        assert_eq!(pending_outcome(&mut blocked,1,start+Duration::from_secs(4)),Blocked::Pending(1));
        assert_eq!(pending_outcome(&mut blocked,1,start+MAX_PENDING),Blocked::TimedOut(1));
        assert_eq!(pending_outcome(&mut blocked,2,start+MAX_PENDING),Blocked::Pending(2));
    }
}

// SPDX-License-Identifier: GPL-2.0-only
//! Grabacion, submit Vulkan y finalizacion de fence por cuadro.
use super::{Frame,record_pattern};
use crate::Res;
use ash::vk;
use std::time::{Duration,Instant};

const FENCE_BUDGET:Duration=Duration::from_secs(2);
const SEAT_QUANTUM:Duration=Duration::from_millis(4);

/// Counts actual driver wait expirations, never estimated GPU execution time.
#[derive(Clone,Copy,Debug,Default)]
pub(super) struct WaitStats {
    pub(super) elapsed:Duration,
    pub(super) timeouts:u64,
    pub(super) seat_services:u64,
    pub(super) early_timeouts:u64,
    pub(super) gpu_elapsed:Option<Duration>,
}
struct Retired {
    stats:WaitStats,
    control_error:Option<Box<dyn std::error::Error>>,
}

/// One in-flight submission. Sleep inside the Vulkan driver, not a spin loop.
/// A control failure is remembered but cannot retire a GPU resource. Caller
/// must pin client leases and keep the import cache protected during dispatch.
fn wait_with_seat(
    budget:Duration,
    mut wait:impl FnMut(u64)->Result<(),vk::Result>,
    mut service:impl FnMut()->Res<()>,
)->Res<Retired>{
    let started=Instant::now();
    let mut stats=WaitStats::default();
    let mut control_error=None;
    loop {
        let left=budget.saturating_sub(started.elapsed());
        if left.is_zero(){return Err("Vulkan fence deadline exhausted; ownership unresolved".into());}
        let quantum=left.min(SEAT_QUANTUM);
        let slice=quantum.as_nanos() as u64;
        let slice_started=Instant::now();
        match wait(slice){
            Ok(())=>{
                stats.elapsed=started.elapsed();
                return Ok(Retired{stats,control_error});
            }
            Err(vk::Result::TIMEOUT)=>{
                stats.timeouts=stats.timeouts.saturating_add(1);
                if control_error.is_none(){
                    stats.seat_services=stats.seat_services.saturating_add(1);
                    if let Err(e)=service(){control_error=Some(e);}
                }
                // A driver returning TIMEOUT before the quantum expires must
                // not turn into a hot spin. Preserve the same absolute budget.
                let rest=quantum.saturating_sub(slice_started.elapsed());
                if !rest.is_zero(){
                    stats.early_timeouts=stats.early_timeouts.saturating_add(1);
                    std::thread::sleep(rest);
                }
            }
            Err(e)=>return Err(e.into()),
        }
    }
}

fn retire_gpu(gpu:&mut super::Gpu<'_>,pump:&mut dyn FnMut(i32)->Res<()>)->Res<Retired>{
    if !gpu.submitted{return Err("no Vulkan submission to retire".into());}
    let result=wait_with_seat(FENCE_BUDGET,
        |ns|unsafe{gpu.dev.wait_for_fences(&[gpu.fence],true,ns)},
        ||pump(0));
    match result{
        Ok(done)=>{gpu.submitted=false;Ok(done)}
        Err(e)=>{
            // No KMS commit and no reuse on an unresolved fence. Drain before
            // leaving the caller's borrowed overlay/client resources. This
            // exceptional path is marked for the report-only guardian.
            crate::guardian::mark(crate::guardian::Stage::Cleanup);
            eprintln!("GRAFITO_VULKAN_FENCE_UNRESOLVED error={e} action=exceptional_drain");
            match unsafe{gpu.dev.device_wait_idle()}{
                Ok(())|Err(vk::Result::ERROR_DEVICE_LOST)=>{gpu.submitted=false;Err(e)}
                Err(drain_error)=>{
                    // Cannot prove GPU resources safe to destroy. Fail-stop
                    // the compositor itself; seat supervisor owns recovery.
                    eprintln!("GRAFITO_VULKAN_DRAIN_UNRESOLVED {drain_error} action=compositor_fail_stop");
                    std::process::exit(70)
                }
            }
        }
    }
}

/// Opt-in composition-only GPU timestamps, never game FPS/latency. One query
/// pool per session: the single submission must retire before pool reuse.
pub(super) struct GpuTimer{
    dev:ash::Device,
    pool:vk::QueryPool,
    bits:u32,
    period_ns:f32,
}
fn timestamp_duration(bits:u32,period_ns:f32,values:[[u64;2];2])->Option<Duration>{
    if !(1..=64).contains(&bits)||!period_ns.is_finite()||period_ns<=0.0
        ||values[0][1]==0||values[1][1]==0{return None;}
    let mask=u64::MAX>>(64-bits);
    // Reject out-of-range data and ambiguous multiple-wrap samples. The GPU
    // wait budget also bounds reasonable composition measurements.
    if (values[0][0]|values[1][0])&!mask!=0{return None;}
    let ticks=values[1][0].wrapping_sub(values[0][0])&mask;
    let ns=ticks as f64*f64::from(period_ns);
    let wrap_ns=(mask as f64+1.0)*f64::from(period_ns);
    if wrap_ns<=FENCE_BUDGET.as_nanos() as f64||ns>FENCE_BUDGET.as_nanos() as f64{return None;}
    Some(Duration::from_nanos(ns.round() as u64))
}
impl GpuTimer{
    pub(super) fn requested()->bool{
        use std::{io::Read,os::unix::fs::OpenOptionsExt};
        let Some(home)=std::env::var_os("HOME").map(std::path::PathBuf::from)else{return false;};
        if !home.is_absolute(){return false;}
        let Ok(file)=std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK|libc::O_CLOEXEC)
            .open(home.join(".config/grafito-gpu-timestamps"))else{return false;};
        if !file.metadata().is_ok_and(|m|m.is_file()&&m.len()<=8){return false;}
        let mut text=String::new();
        file.take(9).read_to_string(&mut text).is_ok()&&text.len()<=8&&text.trim()=="1"
    }
    pub(super) fn new(dev:&ash::Device,bits:u32,period_ns:f32)->Res<Self>{
        if timestamp_duration(bits,period_ns,[[0,1],[0,1]]).is_none(){return Err("GPU timestamp range insufficient for fence budget".into());}
        let pool=unsafe{dev.create_query_pool(&vk::QueryPoolCreateInfo::default().query_type(vk::QueryType::TIMESTAMP).query_count(2),None)}?;
        Ok(Self{dev:dev.clone(),pool,bits,period_ns})
    }
    unsafe fn begin(&self,cmd:vk::CommandBuffer){
        self.dev.cmd_reset_query_pool(cmd,self.pool,0,2);
        self.dev.cmd_write_timestamp(cmd,vk::PipelineStageFlags::TOP_OF_PIPE,self.pool,0);
    }
    unsafe fn end(&self,cmd:vk::CommandBuffer){
        self.dev.cmd_write_timestamp(cmd,vk::PipelineStageFlags::BOTTOM_OF_PIPE,self.pool,1);
    }
    fn read(&self)->Res<Option<Duration>>{
        let mut values=[[0u64;2];2];
        // Availability + fence retirement; no WAIT flag, no additional stall.
        match unsafe{self.dev.get_query_pool_results(self.pool,0,&mut values,
            vk::QueryResultFlags::TYPE_64|vk::QueryResultFlags::WITH_AVAILABILITY)}{
            Ok(())=>Ok(timestamp_duration(self.bits,self.period_ns,values)),
            Err(vk::Result::NOT_READY)=>Ok(None),
            Err(vk::Result::ERROR_DEVICE_LOST)=>Err(vk::Result::ERROR_DEVICE_LOST.into()),
            Err(_)=>Ok(None),
        }
    }
}
impl Drop for GpuTimer{
    fn drop(&mut self){unsafe{self.dev.destroy_query_pool(self.pool,None);}}
}

// Isolated CPU-Vulkan mailbox laboratory resources. Not a physical scanout path.
const W:u32=64;const H:u32=64;const BYTES:u64=W as u64*H as u64*4;
pub(super) struct LabSlot<'a>{
    dev:&'a ash::Device,img:vk::Image,mem:vk::DeviceMemory,read:vk::Buffer,read_mem:vk::DeviceMemory,
    pool:vk::CommandPool,cmd:vk::CommandBuffer,fence:vk::Fence,timer:GpuTimer,submitted:bool,
}
impl Drop for LabSlot<'_>{
    fn drop(&mut self){unsafe{
        if self.submitted{let _=self.dev.device_wait_idle();}
        if self.fence!=vk::Fence::null(){self.dev.destroy_fence(self.fence,None);}
        if self.pool!=vk::CommandPool::null(){self.dev.destroy_command_pool(self.pool,None);}
        if self.read!=vk::Buffer::null(){self.dev.destroy_buffer(self.read,None);}
        if self.read_mem!=vk::DeviceMemory::null(){self.dev.free_memory(self.read_mem,None);}
        if self.img!=vk::Image::null(){self.dev.destroy_image(self.img,None);}
        if self.mem!=vk::DeviceMemory::null(){self.dev.free_memory(self.mem,None);}
    }}
}
impl<'a> LabSlot<'a>{
    fn new(dev:&'a ash::Device,mem:&vk::PhysicalDeviceMemoryProperties,q:u32,bits:u32,period:f32,budget:&mut u64)->Res<Self>{
        let mut s=Self{dev,img:vk::Image::null(),mem:vk::DeviceMemory::null(),read:vk::Buffer::null(),read_mem:vk::DeviceMemory::null(),
            pool:vk::CommandPool::null(),cmd:vk::CommandBuffer::null(),fence:vk::Fence::null(),timer:GpuTimer::new(dev,bits,period)?,submitted:false};
        let index=|req:vk::MemoryRequirements,flags:vk::MemoryPropertyFlags|->Res<u32>{
            (0..mem.memory_type_count).find(|i|req.memory_type_bits&(1<<i)!=0&&mem.memory_types[*i as usize].property_flags.contains(flags)).ok_or("fixture memory type".into())
        };
        unsafe{
            s.img=dev.create_image(&vk::ImageCreateInfo::default().image_type(vk::ImageType::TYPE_2D).format(vk::Format::R8G8B8A8_UNORM)
                .extent(vk::Extent3D{width:W,height:H,depth:1}).mip_levels(1).array_layers(1).samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL).usage(vk::ImageUsageFlags::TRANSFER_DST|vk::ImageUsageFlags::TRANSFER_SRC)
                .sharing_mode(vk::SharingMode::EXCLUSIVE),None)?;
            let req=dev.get_image_memory_requirements(s.img);
            *budget=budget.checked_sub(req.size).ok_or("mailbox lab allocation cap")?;
            s.mem=dev.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(index(req,vk::MemoryPropertyFlags::DEVICE_LOCAL)?),None)?;
            dev.bind_image_memory(s.img,s.mem,0)?;
            s.read=dev.create_buffer(&vk::BufferCreateInfo::default().size(BYTES).usage(vk::BufferUsageFlags::TRANSFER_DST),None)?;
            let req=dev.get_buffer_memory_requirements(s.read);
            *budget=budget.checked_sub(req.size).ok_or("mailbox lab allocation cap")?;
            s.read_mem=dev.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(req.size)
                .memory_type_index(index(req,vk::MemoryPropertyFlags::HOST_VISIBLE|vk::MemoryPropertyFlags::HOST_COHERENT)?),None)?;
            dev.bind_buffer_memory(s.read,s.read_mem,0)?;
            s.pool=dev.create_command_pool(&vk::CommandPoolCreateInfo::default().queue_family_index(q),None)?;
            s.cmd=dev.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(s.pool)
                .level(vk::CommandBufferLevel::PRIMARY).command_buffer_count(1))?[0];
            s.fence=dev.create_fence(&vk::FenceCreateInfo::default(),None)?;
        }
        Ok(s)
    }
    pub(super) fn submit(&mut self,q:u32,color:[f32;4])->Res<()>{
        if self.submitted{return Err("slot reused before producer fence".into());}
        let range=vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1);
        unsafe{
            self.dev.reset_fences(&[self.fence])?;
            self.dev.reset_command_pool(self.pool,vk::CommandPoolResetFlags::empty())?;
            self.dev.begin_command_buffer(self.cmd,&vk::CommandBufferBeginInfo::default())?;
            self.timer.begin(self.cmd);
            let b=vk::ImageMemoryBarrier::default().image(self.img).subresource_range(range)
                .old_layout(vk::ImageLayout::UNDEFINED).new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED).dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
            self.dev.cmd_pipeline_barrier(self.cmd,vk::PipelineStageFlags::TOP_OF_PIPE,vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),&[],&[],&[b]);
            self.dev.cmd_clear_color_image(self.cmd,self.img,vk::ImageLayout::TRANSFER_DST_OPTIMAL,&vk::ClearColorValue{float32:color},&[range]);
            let b=b.old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL).new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE).dst_access_mask(vk::AccessFlags::TRANSFER_READ);
            self.dev.cmd_pipeline_barrier(self.cmd,vk::PipelineStageFlags::TRANSFER,vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),&[],&[],&[b]);
            let region=vk::BufferImageCopy::default().image_subresource(vk::ImageSubresourceLayers::default()
                .aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1)).image_extent(vk::Extent3D{width:W,height:H,depth:1});
            self.dev.cmd_copy_image_to_buffer(self.cmd,self.img,vk::ImageLayout::TRANSFER_SRC_OPTIMAL,self.read,&[region]);
            let host=vk::BufferMemoryBarrier::default().buffer(self.read).size(BYTES)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED).dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE).dst_access_mask(vk::AccessFlags::HOST_READ);
            self.dev.cmd_pipeline_barrier(self.cmd,vk::PipelineStageFlags::TRANSFER,vk::PipelineStageFlags::HOST,
                vk::DependencyFlags::empty(),&[],&[host],&[]);
            self.timer.end(self.cmd);
            self.dev.end_command_buffer(self.cmd)?;
            self.dev.queue_submit(self.dev.get_device_queue(q,0),&[vk::SubmitInfo::default().command_buffers(&[self.cmd])],self.fence)?;
        }
        self.submitted=true;Ok(())
    }
    #[cfg(test)]
    fn retire(&mut self)->Res<()>{self.retire_with(&|_|Ok(()))}
    pub(super) fn retire_with(&mut self,pump:&dyn Fn(i32)->Res<()>)->Res<()>{
        if !self.submitted{return Err("slot has no pending submission".into());}
        let retired=wait_with_seat(FENCE_BUDGET,
            |ns|unsafe{self.dev.wait_for_fences(&[self.fence],true,ns)},||pump(0))?;
        self.submitted=false;
        if let Some(e)=retired.control_error{return Err(e);}
        if self.timer.read()?.is_none(){return Err("per-slot query unavailable".into());}
        Ok(())
    }
    pub(super) fn verify(&self,color:[u8;4])->Res<[u8;4]>{
        if self.submitted{return Err("unretired slot readback forbidden".into());}
        let raw=unsafe{self.dev.map_memory(self.read_mem,0,BYTES,vk::MemoryMapFlags::empty())?};
        let pixels=unsafe{std::slice::from_raw_parts(raw.cast::<u8>(),BYTES as usize)};
        let actual:[u8;4]=pixels[..4].try_into()?;
        let valid=pixels.chunks_exact(4).all(|p|p==color);
        unsafe{self.dev.unmap_memory(self.read_mem);}
        if !valid{return Err("independent slot pixel mismatch".into());}
        Ok(actual)
    }
}

pub(super) fn with_lab_slots<T>(f:impl FnOnce(&mut [LabSlot<'_>;3],u32,u64)->Res<T>)->Res<T>{
    let entry=unsafe{ash::Entry::load()}?;
    let instance=unsafe{entry.create_instance(&vk::InstanceCreateInfo::default(),None)}?;
    let ctx=super::Instance{_entry:entry,instance};
    let p=unsafe{ctx.instance.enumerate_physical_devices()}?.into_iter().find(|p|unsafe{
        ctx.instance.get_physical_device_properties(*p).device_type==vk::PhysicalDeviceType::CPU
    }).ok_or("software GPU required")?;
    let caps=unsafe{ctx.instance.get_physical_device_queue_family_properties(p)};
    let q=caps.iter().position(|q|q.queue_count>0&&q.queue_flags.contains(vk::QueueFlags::GRAPHICS)).ok_or("graphics queue")? as u32;
    let qi=[vk::DeviceQueueCreateInfo::default().queue_family_index(q).queue_priorities(&[1.0])];
    let owner=super::DeviceOwner(unsafe{ctx.instance.create_device(p,&vk::DeviceCreateInfo::default().queue_create_infos(&qi),None)}?);
    let props=unsafe{ctx.instance.get_physical_device_properties(p)};
    let mem=unsafe{ctx.instance.get_physical_device_memory_properties(p)};
    let mut budget=4*1024*1024u64;
    let mut slots=[LabSlot::new(&owner.0,&mem,q,caps[q as usize].timestamp_valid_bits,props.limits.timestamp_period,&mut budget)?,
        LabSlot::new(&owner.0,&mem,q,caps[q as usize].timestamp_valid_bits,props.limits.timestamp_period,&mut budget)?,
        LabSlot::new(&owner.0,&mem,q,caps[q as usize].timestamp_valid_bits,props.limits.timestamp_period,&mut budget)?];
    let bytes=4*1024*1024-budget;
    for i in 0..3{for j in 0..i{
        if slots[i].img==slots[j].img||slots[i].pool==slots[j].pool||slots[i].fence==slots[j].fence||
           slots[i].read==slots[j].read||slots[i].timer.pool==slots[j].timer.pool{
            return Err("mailbox slot resources aliased".into());
        }
    }}
    f(&mut slots,q,bytes)
}
pub(super) fn record_submit(
    frame: &mut Frame<'_, '_>,
    q: u32,
    w: u32,
    h: u32,
    shell: &crate::shell_state::Shell,
    mut wallpaper:Option<&mut crate::wallpaper::Wallpaper>,
    texture: Option<(&mut crate::client_overlay::Overlay, &[u8], u64,bool,Option<(u64,ultra_compositor_core::Rect)>)>,
    clients:&[crate::dma_client::DrawClient],
    opaque_cover:bool,
    top_texture:Option<(&mut crate::client_overlay::Overlay,&[u8],u64,ultra_compositor_core::Rect)>,
    mut capture:Option<&mut crate::capture::Capture>,
    timer:Option<&GpuTimer>,
) -> Res<()> {
    let gpu = &mut frame.gpu;
    let cmd = frame.cmd;
    let range = frame.range;
    if gpu.submitted{return Err("attempted command-pool reuse before GPU retirement".into());}
    unsafe {
        gpu.ui
            .as_mut()
            .ok_or("live pipeline missing")?
            .update_for_frame(shell,opaque_cover)?;
        gpu.dev.reset_fences(&[gpu.fence])?;
        gpu.dev
            .reset_command_pool(gpu.pool, vk::CommandPoolResetFlags::empty())?;
        gpu.dev.begin_command_buffer(
            cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;
        if let Some(t)=timer{t.begin(cmd);}
        let acquire = [vk::ImageMemoryBarrier::default()
            .image(gpu.img)
            .subresource_range(range)
            .old_layout(vk::ImageLayout::GENERAL)
            .new_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_FOREIGN_EXT)
            .dst_queue_family_index(q)
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)];
        gpu.dev.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &acquire,
        );
        let overlay = if let Some((overlay, pixels, generation, show_shm,damage)) = texture {
            if show_shm{overlay.upload_damage(cmd, pixels, generation,damage)?;}
            Some((&*overlay,show_shm))
        } else {
            None
        };
        if let Some(wall)=wallpaper.as_deref_mut(){wall.upload(cmd)?;}
        crate::dma_client::barriers(&gpu.dev,cmd,q,clients,true);
        let top=if let Some((o,pixels,generation,r))=top_texture{o.upload(cmd,pixels,generation)?;Some((&*o,r))}else{None};
        record_pattern(gpu, cmd, w, h, wallpaper.as_deref(),overlay,clients,opaque_cover,top)?;
        crate::dma_client::barriers(&gpu.dev,cmd,q,clients,false);
        if let Some(cap)=capture.as_ref(){cap.record(cmd,gpu.img,range);}
        let (old_layout,src_access,src_stage)=if capture.is_some(){
            (vk::ImageLayout::TRANSFER_SRC_OPTIMAL,vk::AccessFlags::COLOR_ATTACHMENT_WRITE|vk::AccessFlags::TRANSFER_READ,
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT|vk::PipelineStageFlags::TRANSFER)
        }else{(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,vk::AccessFlags::COLOR_ATTACHMENT_WRITE,vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)};
        let release = [vk::ImageMemoryBarrier::default()
            .image(gpu.img)
            .subresource_range(range)
            .old_layout(old_layout)
            .new_layout(vk::ImageLayout::GENERAL)
            .src_queue_family_index(q)
            .dst_queue_family_index(vk::QUEUE_FAMILY_FOREIGN_EXT)
            .src_access_mask(src_access)];
        gpu.dev.cmd_pipeline_barrier(
            cmd,
            src_stage,
            vk::PipelineStageFlags::BOTTOM_OF_PIPE,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &release,
        );
        if let Some(t)=timer{t.end(cmd);}
        gpu.dev.end_command_buffer(cmd)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        gpu.dev
            .queue_submit(gpu.dev.get_device_queue(q, 0), &submit, gpu.fence)?;
        gpu.submitted = true;
        if let Some(cap)=capture.as_deref_mut(){cap.in_flight=true;}
    }
    Ok(())
}

/// Caller retains frame resources and owns the only outstanding command
/// submission until this returns. No atlas rebuild or texture pruning in pump.
pub(super) fn finish_frame(
    frame:&mut Frame<'_, '_>,
    mut wallpaper:Option<&mut crate::wallpaper::Wallpaper>,
    mut capture:Option<&mut crate::capture::Capture>,
    pump:&mut dyn FnMut(i32)->Res<()>,
    timer:Option<&GpuTimer>,
)->Res<WaitStats>{
    let gpu=&mut frame.gpu;
    // GPU submission and retirement are distinct. The seat and the bounded
    // readiness-based protocol dispatch can continue during a slow fence.
    let completion=retire_gpu(gpu,pump);
    if !gpu.submitted{
        if let Some(cap)=capture.as_deref_mut(){cap.in_flight=false;}
    }
    let retired=completion?;
    unsafe {
        if let Some(wall)=wallpaper.as_deref_mut(){wall.finish_upload();}
        if let Some(e)=retired.control_error{return Err(e);}
        if let Some(cap)=capture{
            match cap.save(){
                Ok((path,file))=>{cap.saved=true;cap.clipboard_file=Some(file);let (cw,ch)=cap.dimensions();println!("GRAFITO_SCREENSHOT_SAVED {}x{} {}",cw,ch,path.display());},
                Err(e)=>eprintln!("GRAFITO_SCREENSHOT_SAVE_FAILED {e}"),
            }
        }
    }
    let mut stats=retired.stats;
    stats.gpu_elapsed=if let Some(t)=timer{t.read()?}else{None};
    Ok(stats)
}


#[cfg(test)]
mod tests{
    use super::*;
    use std::cell::Cell;
    #[test]
    fn immediate_success_never_services_seat(){
        let r=wait_with_seat(FENCE_BUDGET,|ns|{assert!(ns>0&&ns<=4_000_000);Ok(())},||panic!("unexpected service")).unwrap();
        assert_eq!(r.stats.timeouts,0);assert_eq!(r.stats.seat_services,0);
    }
    #[test]
    fn delayed_fence_services_seat_but_only_success_retires(){
        let attempts=Cell::new(0);let services=Cell::new(0);
        let r=wait_with_seat(FENCE_BUDGET,|ns|{
            assert!(ns>0&&ns<=4_000_000);attempts.set(attempts.get()+1);
            if attempts.get()<=3{Err(vk::Result::TIMEOUT)}else{Ok(())}
        },||{services.set(services.get()+1);Ok(())}).unwrap();
        assert_eq!(attempts.get(),4);assert_eq!(services.get(),3);
        assert_eq!(r.stats.timeouts,3);assert!(r.stats.early_timeouts<=3);assert!(r.control_error.is_none());
    }
    #[test]
    fn revoked_seat_does_not_release_pending_gpu(){
        let attempts=Cell::new(0);
        let r=wait_with_seat(FENCE_BUDGET,|_|{
            attempts.set(attempts.get()+1);
            if attempts.get()<4{Err(vk::Result::TIMEOUT)}else{Ok(())}
        },||Err("seat revoked".into())).unwrap();
        assert_eq!(attempts.get(),4);assert_eq!(r.stats.timeouts,3);
        assert_eq!(r.stats.seat_services,1);assert_eq!(r.control_error.unwrap().to_string(),"seat revoked");
    }
    #[test]
    fn timeout_and_driver_error_never_retire(){
        assert!(wait_with_seat(Duration::ZERO,|_|panic!("expired"),||Ok(())).is_err());
        assert!(wait_with_seat(FENCE_BUDGET,|_|Err(vk::Result::ERROR_DEVICE_LOST),||panic!("unexpected")).is_err());
        let result=wait_with_seat(Duration::from_millis(3),|ns|{
            std::thread::sleep(Duration::from_nanos(ns));Err(vk::Result::TIMEOUT)
        },||Ok(()));
        assert!(result.is_err());
    }
    #[test]
    fn gpu_timestamp_wrap_and_availability_are_checked(){
        assert_eq!(timestamp_duration(64,2.0,[[100,1],[110,1]]),Some(Duration::from_nanos(20)));
        assert_eq!(timestamp_duration(32,1.0,[[u32::MAX as u64-4,1],[5,1]]),Some(Duration::from_nanos(10)));
        assert!(timestamp_duration(0,1.0,[[1,1],[2,1]]).is_none());
        assert!(timestamp_duration(16,1.0,[[1,1],[2,1]]).is_none());
        assert!(timestamp_duration(32,1.0,[[1,0],[2,1]]).is_none());
        assert!(timestamp_duration(32,1.0,[[1,1],[u64::MAX,1]]).is_none());
        assert!(timestamp_duration(64,f32::NAN,[[1,1],[2,1]]).is_none());
        assert!(timestamp_duration(64,1.0,[[100,1],[99,1]]).is_none());
    }
    #[test]
    #[ignore="requires software Vulkan driver"]
    fn actual_vulkan_fence_retirement()->Res<()>{
        let entry=unsafe{ash::Entry::load()}?;
        let instance=unsafe{entry.create_instance(&vk::InstanceCreateInfo::default(),None)}?;
        let ctx=super::super::Instance{_entry:entry,instance};
        let p=unsafe{ctx.instance.enumerate_physical_devices()}?.into_iter().find(|p|unsafe{
            ctx.instance.get_physical_device_properties(*p).device_type==vk::PhysicalDeviceType::CPU
        }).ok_or("software GPU required")?;
        let q=unsafe{ctx.instance.get_physical_device_queue_family_properties(p)}.iter()
            .position(|q|q.queue_count>0&&q.queue_flags.contains(vk::QueueFlags::GRAPHICS)).ok_or("graphics queue")? as u32;
        let qi=[vk::DeviceQueueCreateInfo::default().queue_family_index(q).queue_priorities(&[1.0])];
        let dev=unsafe{ctx.instance.create_device(p,&vk::DeviceCreateInfo::default().queue_create_infos(&qi),None)}?;
        let mut gpu=super::super::Gpu{shared:false,_instance:&ctx,dev,img:vk::Image::null(),mem:vk::DeviceMemory::null(),
            pool:vk::CommandPool::null(),fence:vk::Fence::null(),view:vk::ImageView::null(),pass:vk::RenderPass::null(),
            framebuffer:vk::Framebuffer::null(),submitted:false,ui:None};
        gpu.fence=unsafe{gpu.dev.create_fence(&vk::FenceCreateInfo::default(),None)}?;
        // Submit only after three real driver wait expirations. No other thread
        // or mock fence: the initially unsignalled fence is real Vulkan.
        let calls=Cell::new(0);let queued=Cell::new(false);
        let result=wait_with_seat(FENCE_BUDGET,
            |ns|unsafe{gpu.dev.wait_for_fences(&[gpu.fence],true,ns)},
            ||{
                calls.set(calls.get()+1);
                if calls.get()==3{unsafe{
                    gpu.dev.queue_submit(gpu.dev.get_device_queue(q,0),&[vk::SubmitInfo::default()],gpu.fence)?;queued.set(true);
                }}
                Ok(())
            });
        gpu.submitted=queued.get()&&result.is_err();
        let r=result?;
        assert!(r.stats.timeouts>=3);assert_eq!(r.stats.seat_services,calls.get());
        assert!(unsafe{gpu.dev.get_fence_status(gpu.fence)}?);
        // Test the actual active route with a new submission and no reuse
        // before the fence is signalled.
        unsafe{
            gpu.dev.reset_fences(&[gpu.fence])?;
            gpu.dev.queue_submit(gpu.dev.get_device_queue(q,0),&[vk::SubmitInfo::default()],gpu.fence)?;
        }
        gpu.submitted=true;
        let done=retire_gpu(&mut gpu,&mut |_|Ok(()))?;
        assert!(!gpu.submitted&&done.control_error.is_none());
        println!("GRAFITO_VULKAN_FENCE_RETIRE_PASS delayed_timeouts={} seat_services={} actual_driver=software active_route_retired=true",r.stats.timeouts,r.stats.seat_services);
        let caps=unsafe{ctx.instance.get_physical_device_queue_family_properties(p)};
        let props=unsafe{ctx.instance.get_physical_device_properties(p)};
        let timer=GpuTimer::new(&gpu.dev,caps[q as usize].timestamp_valid_bits,props.limits.timestamp_period)?;
        unsafe{
            gpu.pool=gpu.dev.create_command_pool(&vk::CommandPoolCreateInfo::default().queue_family_index(q),None)?;
            let cmd=gpu.dev.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(gpu.pool)
                .level(vk::CommandBufferLevel::PRIMARY).command_buffer_count(1))?[0];
            gpu.dev.begin_command_buffer(cmd,&vk::CommandBufferBeginInfo::default())?;
            timer.begin(cmd);timer.end(cmd);
            gpu.dev.end_command_buffer(cmd)?;
            gpu.dev.reset_fences(&[gpu.fence])?;
            gpu.dev.queue_submit(gpu.dev.get_device_queue(q,0),&[vk::SubmitInfo::default().command_buffers(&[cmd])],gpu.fence)?;
        }
        gpu.submitted=true;
        retire_gpu(&mut gpu,&mut |_|Ok(()))?;
        let elapsed=timer.read()?.ok_or("GPU timestamps unavailable after fence")?;
        println!("GRAFITO_VULKAN_GPU_TIMESTAMP_PASS duration_ns={} bits={} scope=software_queue_commands wait_flag=false",elapsed.as_nanos(),timer.bits);
        Ok(())
    }
    #[test]
    #[ignore="requires software Vulkan driver"]
    fn actual_vulkan_mailbox_slots()->Res<()>{
        use ultra_compositor_core::frame_mailbox::{Mailbox,Stage,Error as MailError};
        with_lab_slots(|slots,q,_|{
        for i in 0..3{for j in 0..i{assert_ne!(slots[i].img,slots[j].img);assert_ne!(slots[i].pool,slots[j].pool);
            assert_ne!(slots[i].fence,slots[j].fence);assert_ne!(slots[i].read,slots[j].read);assert_ne!(slots[i].timer.pool,slots[j].timer.pool);}}
        let mut m=Mailbox::new(5).unwrap();
        let a=m.begin().unwrap();let b=m.begin().unwrap();
        slots[a.slot()].submit(q,[1.,0.,0.,1.])?;
        slots[b.slot()].submit(q,[0.,1.,0.,1.])?;
        assert_eq!(m.begin(),Err(MailError::Capacity));
        assert!(slots[a.slot()].verify([255,0,0,255]).is_err());
        assert!(slots[a.slot()].submit(q,[0.,0.,1.,1.]).is_err());
        // Observe B's real Vulkan fence before A's, independent of execution
        // ordering in the one queue. A remains Rendering until its own proof.
        slots[b.slot()].retire()?;m.producer_ready(b).unwrap();
        slots[b.slot()].verify([0,255,0,255])?;
        assert_eq!(m.states()[a.slot()],Stage::Rendering(a));assert_eq!(m.discard_obsolete(),None);
        m.submit(b).unwrap(); // pure model only, not a KMS commit here
        slots[a.slot()].retire()?;m.producer_ready(a).unwrap();slots[a.slot()].verify([255,0,0,255])?;
        assert_eq!(m.discard_obsolete(),Some(a));
        let c=m.begin().unwrap();assert_eq!(c.slot(),a.slot());assert_ne!(c.serial(),a.serial());
        slots[c.slot()].submit(q,[0.,0.,1.,1.])?;slots[c.slot()].retire()?;m.producer_ready(c).unwrap();
        slots[c.slot()].verify([0,0,255,255])?;slots[b.slot()].verify([0,255,0,255])?;
        assert_eq!(m.submit(c),Err(MailError::Busy));m.presented(b,b.slot()).unwrap();
        m.submit(c).unwrap();m.presented(c,c.slot()).unwrap();
        let d=m.begin().unwrap();assert_eq!(d.slot(),0);
        slots[d.slot()].submit(q,[1.,1.,1.,1.])?;slots[d.slot()].retire()?;m.producer_ready(d).unwrap();
        slots[d.slot()].verify([255,255,255,255])?;m.cancel_ready(d).unwrap();
        assert_eq!(m.states().iter().filter(|s|matches!(s,Stage::Free)).count(),2);
        println!("GRAFITO_VULKAN_MAILBOX_SLOTS_PASS images=3 command_pools=3 fences=3 query_pools=3 staging=3 submissions=4 exact_pixels=true producer_retire=true scope=software_gpu_model_output_no_kms");
        Ok(())
        })
    }

}

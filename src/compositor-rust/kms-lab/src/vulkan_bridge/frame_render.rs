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
    seat_error:Option<Box<dyn std::error::Error>>,
}

/// One in-flight submission. Sleep inside the Vulkan driver, not a spin loop.
/// A seat failure is remembered but cannot retire a GPU resource. No Wayland
/// dispatch here: dispatch can replace/release DMA textures used by the submit.
fn wait_with_seat(
    budget:Duration,
    mut wait:impl FnMut(u64)->Result<(),vk::Result>,
    mut service:impl FnMut()->Res<()>,
)->Res<Retired>{
    let started=Instant::now();
    let mut stats=WaitStats::default();
    let mut seat_error=None;
    loop {
        let left=budget.saturating_sub(started.elapsed());
        if left.is_zero(){return Err("Vulkan fence deadline exhausted; ownership unresolved".into());}
        let quantum=left.min(SEAT_QUANTUM);
        let slice=quantum.as_nanos() as u64;
        let slice_started=Instant::now();
        match wait(slice){
            Ok(())=>{
                stats.elapsed=started.elapsed();
                return Ok(Retired{stats,seat_error});
            }
            Err(vk::Result::TIMEOUT)=>{
                stats.timeouts=stats.timeouts.saturating_add(1);
                if seat_error.is_none(){
                    stats.seat_services=stats.seat_services.saturating_add(1);
                    if let Err(e)=service(){seat_error=Some(e);}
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

fn retire_gpu(gpu:&mut super::Gpu<'_>,pump:&dyn Fn(i32)->Res<()>)->Res<Retired>{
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

fn record_submit(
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

/// Exclusive call boundary holds all Vulkan-referenced resources while
/// recording, waiting and retiring. Only the seat is serviced in this
/// first adapter; a future mailbox must pin client buffers and callbacks.
pub(super) fn redraw(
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
    pump:&dyn Fn(i32)->Res<()>,
    timer:Option<&GpuTimer>,
) -> Res<WaitStats> {
    record_submit(frame,q,w,h,shell,wallpaper.as_deref_mut(),texture,clients,opaque_cover,top_texture,capture.as_deref_mut(),timer)?;
    let gpu=&mut frame.gpu;
    // GPU submission and retirement are distinct. The seat remains responsive
    // during a slow fence; no client dispatch or atlas mutation until retired.
    let completion=retire_gpu(gpu,pump);
    if !gpu.submitted{
        if let Some(cap)=capture.as_deref_mut(){cap.in_flight=false;}
    }
    let retired=completion?;
    unsafe {
        if let Some(wall)=wallpaper.as_deref_mut(){wall.finish_upload();}
        if let Some(e)=retired.seat_error{return Err(e);}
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
        assert_eq!(r.stats.timeouts,3);assert!(r.stats.early_timeouts<=3);assert!(r.seat_error.is_none());
    }
    #[test]
    fn revoked_seat_does_not_release_pending_gpu(){
        let attempts=Cell::new(0);
        let r=wait_with_seat(FENCE_BUDGET,|_|{
            attempts.set(attempts.get()+1);
            if attempts.get()<4{Err(vk::Result::TIMEOUT)}else{Ok(())}
        },||Err("seat revoked".into())).unwrap();
        assert_eq!(attempts.get(),4);assert_eq!(r.stats.timeouts,3);
        assert_eq!(r.stats.seat_services,1);assert_eq!(r.seat_error.unwrap().to_string(),"seat revoked");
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
        let done=retire_gpu(&mut gpu,&|_|Ok(()))?;
        assert!(!gpu.submitted&&done.seat_error.is_none());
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
        retire_gpu(&mut gpu,&|_|Ok(()))?;
        let elapsed=timer.read()?.ok_or("GPU timestamps unavailable after fence")?;
        println!("GRAFITO_VULKAN_GPU_TIMESTAMP_PASS duration_ns={} bits={} scope=software_queue_commands wait_flag=false",elapsed.as_nanos(),timer.bits);
        Ok(())
    }
}

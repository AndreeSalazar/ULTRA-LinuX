// SPDX-License-Identifier: GPL-2.0-only
//! Grabacion, submit Vulkan y finalizacion de fence por cuadro.
use super::{Frame,record_pattern};
use crate::Res;
use ash::vk;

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
) -> Res<std::time::Duration> {
    let fence_wait;
    let gpu = &mut frame.gpu;
    let cmd = frame.cmd;
    let range = frame.range;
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
        gpu.dev.end_command_buffer(cmd)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        gpu.dev
            .queue_submit(gpu.dev.get_device_queue(q, 0), &submit, gpu.fence)?;
        gpu.submitted = true;
        if let Some(cap)=capture.as_deref_mut(){cap.in_flight=true;}
        let fence_begin=std::time::Instant::now();
        gpu.dev.wait_for_fences(&[gpu.fence], true, 2_000_000_000)?;
        fence_wait=fence_begin.elapsed();
        gpu.submitted = false;
        if let Some(wall)=wallpaper.as_deref_mut(){wall.finish_upload();}
        if let Some(cap)=capture{
            cap.in_flight=false;
            match cap.save(){
                Ok((path,file))=>{cap.saved=true;cap.clipboard_file=Some(file);let (cw,ch)=cap.dimensions();println!("GRAFITO_SCREENSHOT_SAVED {}x{} {}",cw,ch,path.display());},
                Err(e)=>eprintln!("GRAFITO_SCREENSHOT_SAVE_FAILED {e}"),
            }
        }
    }
    Ok(fence_wait)
}

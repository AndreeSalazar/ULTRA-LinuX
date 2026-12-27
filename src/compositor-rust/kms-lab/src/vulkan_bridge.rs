// SPDX-License-Identifier: GPL-2.0-only
//! One native Vulkan image, exported by DMA-BUF and imported in the same DRM
//! device. A KMS TEST_ONLY validates scanout without ever changing the display.
mod capabilities;
mod frame_resources;
mod frame_render;
mod scanout_preflight;
mod session;
use capabilities::{candidates,checked_layout};
#[cfg(test)]
use capabilities::eligible;
use frame_resources::make_frame;
use frame_render::{record_submit,finish_frame};
use scanout_preflight::test_client_scanout;
pub use session::test;
/// QEMU-only caller provides the lifecycle; CPU Vulkan and fixed tile
/// resources here never select a physical GPU or a DMA scanout path.
pub fn with_mailbox_lab<T>(pump:&dyn Fn(i32)->Res<()>,f:impl FnOnce(&mut dyn FnMut(usize,[u8;4])->Res<[u8;4]>,u64)->Res<T>)->Res<T>{
    frame_render::with_lab_slots(|slots,q,bytes|{
        let mut draw=|slot:usize,color:[u8;4]|->Res<[u8;4]>{
            let s=slots.get_mut(slot).ok_or("invalid Vulkan mailbox slot")?;
            s.submit(q,color.map(|v|f32::from(v)/255.0))?;
            s.retire_with(pump)?;
            s.verify(color)
        };
        f(&mut draw,bytes)
    })
}

use crate::{Card,Res};
#[cfg(test)]
use crate::modifier_blob;
use ash::vk;
use drm::{
    buffer::{self,DrmFourcc,DrmModifier,PlanarBuffer},
    control::{self,Device as _},
};
const DMA: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT;
const USAGE: vk::ImageUsageFlags = vk::ImageUsageFlags::from_raw(
    vk::ImageUsageFlags::COLOR_ATTACHMENT.as_raw() | vk::ImageUsageFlags::TRANSFER_DST.as_raw(),
);
struct NativeBuffer {
    size: (u32, u32),
    format: DrmFourcc,
    modifier: DrmModifier,
    handle: buffer::Handle,
    pitch: u32,
    offset: u32,
}
impl PlanarBuffer for NativeBuffer {
    fn size(&self) -> (u32, u32) {
        self.size
    }
    fn format(&self) -> DrmFourcc {
        self.format
    }
    fn modifier(&self) -> Option<DrmModifier> {
        Some(self.modifier)
    }
    fn pitches(&self) -> [u32; 4] {
        [self.pitch, 0, 0, 0]
    }
    fn handles(&self) -> [Option<buffer::Handle>; 4] {
        [Some(self.handle), None, None, None]
    }
    fn offsets(&self) -> [u32; 4] {
        [self.offset, 0, 0, 0]
    }
}
struct Import<'a> {
    card: &'a Card,
    handle: Option<buffer::Handle>,
    fb: Option<control::framebuffer::Handle>,
    blob: Option<u64>,
}
impl Drop for Import<'_> {
    fn drop(&mut self) {
        if let Some(fb) = self.fb.take() {
            let _ = self.card.destroy_framebuffer(fb);
        }
        if let Some(blob) = self.blob.take() {
            let _ = self.card.destroy_property_blob(blob);
        }
        if let Some(h) = self.handle.take() {
            let _ = self.card.close_buffer(h);
        }
    }
}
struct Instance {
    _entry: ash::Entry,
    instance: ash::Instance,
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe { self.instance.destroy_instance(None) }
    }
}
struct DeviceOwner(ash::Device);
impl Drop for DeviceOwner {
    fn drop(&mut self) {
        unsafe { self.0.destroy_device(None) }
    }
}
struct Gpu<'a> {
    shared: bool,
    _instance: &'a Instance,
    dev: ash::Device,
    img: vk::Image,
    mem: vk::DeviceMemory,
    pool: vk::CommandPool,
    fence: vk::Fence,
    view: vk::ImageView,
    pass: vk::RenderPass,
    framebuffer: vk::Framebuffer,
    submitted: bool,
    ui: Option<crate::prisma_render::Draw>,
}
impl Drop for Gpu<'_> {
    fn drop(&mut self) {
        unsafe {
            if self.submitted {
                crate::guardian::mark(crate::guardian::Stage::Cleanup);
                let _ = self.dev.device_wait_idle();
            }
            if self.fence != vk::Fence::null() {
                self.dev.destroy_fence(self.fence, None);
            }
            if self.pool != vk::CommandPool::null() {
                self.dev.destroy_command_pool(self.pool, None);
            }
            drop(self.ui.take());
            if self.framebuffer != vk::Framebuffer::null() {
                self.dev.destroy_framebuffer(self.framebuffer, None);
            }
            if self.pass != vk::RenderPass::null() {
                self.dev.destroy_render_pass(self.pass, None);
            }
            if self.view != vk::ImageView::null() {
                self.dev.destroy_image_view(self.view, None);
            }
            if self.img != vk::Image::null() {
                self.dev.destroy_image(self.img, None);
            }
            if self.mem != vk::DeviceMemory::null() {
                self.dev.free_memory(self.mem, None);
            }
            if !self.shared {
                self.dev.destroy_device(None);
            }
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Candidate {
    fourcc: u32,
    modifier: u64,
    format: vk::Format,
    capture: bool,
}
// Native diagnostic pattern, not a desktop shell or a client texture.
unsafe fn pattern(
    gpu: &mut Gpu<'_>,
    cmd: vk::CommandBuffer,
    format: vk::Format,
    w: u32,
    h: u32,
    range: vk::ImageSubresourceRange,
    memory: &vk::PhysicalDeviceMemoryProperties,
    prisma: bool,
) -> Res<()> {
    gpu.view = gpu.dev.create_image_view(
        &vk::ImageViewCreateInfo::default()
            .image(gpu.img)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(format)
            .subresource_range(range),
        None,
    )?;
    let attachments = [vk::AttachmentDescription::default()
        .format(format)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .initial_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
        .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
    let color = [vk::AttachmentReference {
        attachment: 0,
        layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
    }];
    let subpasses = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&color)];
    gpu.pass = gpu.dev.create_render_pass(
        &vk::RenderPassCreateInfo::default()
            .attachments(&attachments)
            .subpasses(&subpasses),
        None,
    )?;
    let views = [gpu.view];
    gpu.framebuffer = gpu.dev.create_framebuffer(
        &vk::FramebufferCreateInfo::default()
            .render_pass(gpu.pass)
            .attachments(&views)
            .width(w)
            .height(h)
            .layers(1),
        None,
    )?;
    if prisma {
        gpu.ui = Some(crate::prisma_render::Draw::new(
            &gpu.dev, memory, gpu.pass, w, h,
        )?);
    }
    let first = [vk::ImageMemoryBarrier::default()
        .image(gpu.img)
        .subresource_range(range)
        .old_layout(vk::ImageLayout::UNDEFINED)
        .new_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)];
    gpu.dev.cmd_pipeline_barrier(
        cmd,
        vk::PipelineStageFlags::TOP_OF_PIPE,
        vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
        vk::DependencyFlags::empty(),
        &[],
        &[],
        &first,
    );
    record_pattern(gpu, cmd, w, h, None,None,&[],false,None)
}
unsafe fn record_pattern(
    gpu: &Gpu<'_>,
    cmd: vk::CommandBuffer,
    w: u32,
    h: u32,
    wallpaper:Option<&crate::wallpaper::Wallpaper>,
    overlay: Option<(&crate::client_overlay::Overlay,bool)>,
    clients:&[crate::dma_client::DrawClient],
    opaque_cover:bool,
    top:Option<(&crate::client_overlay::Overlay,ultra_compositor_core::Rect)>,
) -> Res<()> {
    let clear = [vk::ClearValue {
        color: vk::ClearColorValue {
            float32: if wallpaper.is_some(){[0.,0.,0.,1.]}else{[0.026, 0.032, 0.050, 1.]},
        },
    }];
    gpu.dev.cmd_begin_render_pass(
        cmd,
        &vk::RenderPassBeginInfo::default()
            .render_pass(gpu.pass)
            .framebuffer(gpu.framebuffer)
            .render_area(vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent: vk::Extent2D {
                    width: w,
                    height: h,
                },
            })
            .clear_values(&clear),
        vk::SubpassContents::INLINE,
    );
    if let Some(ui) = &gpu.ui {
        // The only skipped draw is hidden desktop content beneath a proven
        // full-output opaque DMA buffer. Visible overlays/cursor/edges remain.
        if !opaque_cover {
            if let Some(wall)=wallpaper{wall.record(cmd);}
            ui.record_base(cmd,wallpaper.is_some());
        }
        if let Some((overlay,show_shm)) = overlay {
            if show_shm {overlay.record(cmd);}
            overlay.record_clients(cmd,clients);
        }
        ui.record_decorations(cmd);
        ui.record_edges(cmd);
        if let Some((o,r))=top{o.record_rect(cmd,r.x(),r.y(),r.width(),r.height());}
        ui.record_cursor(cmd);
        gpu.dev.cmd_end_render_pass(cmd);
        return Ok(());
    }
    // Fractional coordinates are bounded to the actual mode. Colors are
    // chosen to make a correctly oriented physical scanout obvious.
    let rects = [
        (0, 0, w, h / 28, [0.09, 0.70, 0.83, 1.]),
        (0, h - h / 28, w, h / 28, [0.43, 0.22, 0.73, 1.]),
        (
            w / 20,
            h / 10,
            9 * w / 20,
            7 * h / 10,
            [0.065, 0.09, 0.14, 1.],
        ),
        (w / 20, h / 10, 9 * w / 20, h / 70, [0.22, 0.83, 0.89, 1.]),
        (
            11 * w / 20,
            h / 10,
            8 * w / 20,
            h / 3,
            [0.105, 0.09, 0.18, 1.],
        ),
        (
            11 * w / 20,
            h / 10,
            8 * w / 20,
            h / 70,
            [0.62, 0.44, 0.90, 1.],
        ),
        (
            11 * w / 20,
            h / 2,
            8 * w / 20,
            3 * h / 10,
            [0.09, 0.12, 0.17, 1.],
        ),
        (
            11 * w / 20,
            h / 2,
            8 * w / 20,
            h / 70,
            [0.14, 0.55, 0.70, 1.],
        ),
        (w / 3, 9 * h / 10, w / 3, h / 25, [0.13, 0.19, 0.26, 1.]),
    ];
    for (x, y, rw, rh, rgba) in rects {
        if rw == 0 || rh == 0 {
            continue;
        }
        let a = [vk::ClearAttachment {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            color_attachment: 0,
            clear_value: vk::ClearValue {
                color: vk::ClearColorValue { float32: rgba },
            },
        }];
        let r = [vk::ClearRect {
            rect: vk::Rect2D {
                offset: vk::Offset2D {
                    x: x as i32,
                    y: y as i32,
                },
                extent: vk::Extent2D {
                    width: rw,
                    height: rh,
                },
            },
            base_array_layer: 0,
            layer_count: 1,
        }];
        gpu.dev.cmd_clear_attachments(cmd, &a, &r);
    }
    gpu.dev.cmd_end_render_pass(cmd);
    Ok(())
}
struct Frame<'a, 'b> {
    // DRM framebuffer must be released before the Vulkan memory.
    imported: Import<'a>,
    gpu: Gpu<'b>,
    cmd: vk::CommandBuffer,
    range: vk::ImageSubresourceRange,
}
impl Frame<'_, '_> {
    fn cleanup(mut self) -> Res<()> {
        if let Some(fb) = self.imported.fb {
            self.imported.card.destroy_framebuffer(fb)?;
            self.imported.fb = None;
        }
        if let Some(h) = self.imported.handle {
            self.imported.card.close_buffer(h)?;
            self.imported.handle = None;
        }
        Ok(())
    }
}

#[cfg(test)]
include!("vulkan_bridge/regression_tests.rs");

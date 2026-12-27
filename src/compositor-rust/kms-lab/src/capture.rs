// SPDX-License-Identifier: GPL-2.0-only
//! Explicit screenshot of the composed Vulkan frame. No resident staging
//! allocation, screen scraping service, continuous GPU readback or networking.
use crate::Res;
use ash::vk;
#[path = "capture_writer.rs"]
mod writer;
pub use writer::Writer;
#[cfg(test)]
pub(crate) use writer::png;
use writer::{Pixels, pixel_bytes, MAX_PIXELS};

pub struct Capture {
    dev: ash::Device,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    x:u32,
    y:u32,
    w: u32,
    h: u32,
    bgra: bool,
    len: usize,
    /// Protect against destruction if the submission's bounded wait failed.
    pub in_flight: bool,
}

impl Drop for Capture {
    fn drop(&mut self) {
        unsafe {
            if self.in_flight {
                let _ = self.dev.device_wait_idle();
            }
            if self.buffer != vk::Buffer::null() {
                self.dev.destroy_buffer(self.buffer, None);
            }
            if self.memory != vk::DeviceMemory::null() {
                self.dev.free_memory(self.memory, None);
            }
        }
    }
}

impl Capture {
    pub fn bytes_readback(&self)->u64{self.len as u64}
    pub fn new_region(dev:&ash::Device,memory:&vk::PhysicalDeviceMemoryProperties,screen_w:u32,screen_h:u32,format:vk::Format,rect:ultra_compositor_core::Rect)->Res<Self>{
        let full=ultra_compositor_core::Rect::new(0,0,screen_w,screen_h).map_err(|_|"bad capture screen")?;
        if !full.contains(rect){return Err("capture region outside output".into());}
        let (w,h)=(rect.width(),rect.height());
        let len = pixel_bytes(w, h)?;
        let bgra = match format {
            vk::Format::B8G8R8A8_UNORM => true,
            vk::Format::R8G8B8A8_UNORM => false,
            _ => return Err("unsupported capture pixel format".into()),
        };
        let mut this = Self {
            dev: dev.clone(),
            buffer: vk::Buffer::null(),
            memory: vk::DeviceMemory::null(),
            x:rect.x(),y:rect.y(),w,h,
            bgra,
            len,
            in_flight: false,
        };
        unsafe {
            this.buffer = dev.create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(len as u64)
                    .usage(vk::BufferUsageFlags::TRANSFER_DST)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE),
                None,
            )?;
            let req = dev.get_buffer_memory_requirements(this.buffer);
            let bits = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            let i = (0..memory.memory_type_count)
                .find(|&i| {
                    req.memory_type_bits & (1 << i) != 0
                        && memory.memory_types[i as usize].property_flags.contains(bits)
                })
                .ok_or("capture requires host-coherent staging memory")?;
            if req.size > MAX_PIXELS * 4 + 1024 * 1024 {
                return Err("capture allocation exceeds bound".into());
            }
            this.memory = dev.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(req.size)
                    .memory_type_index(i),
                None,
            )?;
            dev.bind_buffer_memory(this.buffer, this.memory, 0)?;
        }
        Ok(this)
    }

    /// Call only after render pass completion on the compositor's own image,
    /// before releasing image ownership to the foreign/KMS queue.
    pub unsafe fn record(
        &self,
        cmd: vk::CommandBuffer,
        image: vk::Image,
        range: vk::ImageSubresourceRange,
    ) {
        let to_copy = [vk::ImageMemoryBarrier::default()
            .image(image)
            .subresource_range(range)
            .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::TRANSFER_READ)];
        self.dev.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &to_copy,
        );
        let region = [vk::BufferImageCopy::default()
            .image_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .layer_count(1),
            )
            .image_offset(vk::Offset3D{x:self.x as i32,y:self.y as i32,z:0})
            .image_extent(vk::Extent3D {
                width: self.w,
                height: self.h,
                depth: 1,
            })];
        self.dev.cmd_copy_image_to_buffer(
            cmd,
            image,
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            self.buffer,
            &region,
        );
        let to_host = [vk::BufferMemoryBarrier::default()
            .buffer(self.buffer)
            .size(self.len as u64)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::HOST_READ)];
        self.dev.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::HOST,
            vk::DependencyFlags::empty(),
            &[],
            &to_host,
            &[],
        );
    }
    /// Called only after GPU completion and framebuffer confirmation. Never
    /// lend the worker a pointer, Vulkan device, or client-owned storage.
    pub fn snapshot(&self) -> Res<Pixels> {
        if self.in_flight { return Err("capture fence pending".into()); }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(self.len)?;
        // SAFETY: coherent allocation bound for exactly the validated region.
        // The transfer and host barrier completed before this mapping.
        unsafe {
            let ptr=self.dev.map_memory(self.memory,0,self.len as u64,vk::MemoryMapFlags::empty())?;
            bytes.extend_from_slice(std::slice::from_raw_parts(ptr.cast::<u8>(),self.len));
            self.dev.unmap_memory(self.memory);
        }
        Ok(Pixels { bytes, w:self.w, h:self.h, bgra:self.bgra })
    }
    #[cfg(test)]
    pub fn test_pixels(&self)->Res<Vec<u8>> { Ok(self.snapshot()?.bytes) }
}

// SPDX-License-Identifier: GPL-2.0-only
//! Vulkan WSI swapchain. One GPU blit from scene image, no CPU readback.
//! Never acquires DRM master, opens KMS, or changes the compositor.
use crate::{host_window, Res, H, W};
use ash::{vk, Entry};
const MAX_IMAGES: usize = 8;
pub struct Surface {
    loader: ash::khr::surface::Instance,
    pub handle: vk::SurfaceKHR,
}
impl Surface {
    pub unsafe fn new(
        entry: &Entry,
        instance: &ash::Instance,
        window: &host_window::Window,
    ) -> Res<Self> {
        let (display, surface) = window.handles()?;
        let wayland = ash::khr::wayland_surface::Instance::new(entry, instance);
        let handle = wayland.create_wayland_surface(
            &vk::WaylandSurfaceCreateInfoKHR::default()
                .display(display.cast())
                .surface(surface.cast()),
            None,
        )?;
        Ok(Self {
            loader: ash::khr::surface::Instance::new(entry, instance),
            handle,
        })
    }
    pub unsafe fn supports(&self, p: vk::PhysicalDevice, family: u32) -> Res<bool> {
        Ok(self
            .loader
            .get_physical_device_surface_support(p, family, self.handle)?)
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe { self.loader.destroy_surface(self.handle, None) }
    }
}
pub struct Swapchain {
    dev: ash::Device,
    loader: ash::khr::swapchain::Device,
    handle: vk::SwapchainKHR,
    images: Vec<vk::Image>,
    extent: vk::Extent2D,
    acquired: vk::Semaphore,
    completed: Vec<vk::Semaphore>,
}
fn select_extent(caps: &vk::SurfaceCapabilitiesKHR, size: (u32, u32)) -> Res<vk::Extent2D> {
    let e = if caps.current_extent.width != u32::MAX {
        caps.current_extent
    } else {
        vk::Extent2D {
            width: size
                .0
                .clamp(caps.min_image_extent.width, caps.max_image_extent.width),
            height: size
                .1
                .clamp(caps.min_image_extent.height, caps.max_image_extent.height),
        }
    };
    if e.width == 0 || e.height == 0 || e.width > 4096 || e.height > 4096 {
        return Err("unsupported WSI extent".into());
    }
    Ok(e)
}
fn select_count(caps: &vk::SurfaceCapabilitiesKHR) -> Res<u32> {
    let n = caps
        .min_image_count
        .saturating_add(1)
        .min(if caps.max_image_count == 0 {
            MAX_IMAGES as u32
        } else {
            caps.max_image_count.min(MAX_IMAGES as u32)
        });
    if n < caps.min_image_count || n == 0 {
        return Err("unsupported WSI image count".into());
    }
    Ok(n)
}
impl Swapchain {
    pub unsafe fn new(
        instance: &ash::Instance,
        p: vk::PhysicalDevice,
        dev: &ash::Device,
        s: &Surface,
        size: (u32, u32),
    ) -> Res<Self> {
        let caps = s
            .loader
            .get_physical_device_surface_capabilities(p, s.handle)?;
        if !caps
            .supported_usage_flags
            .contains(vk::ImageUsageFlags::TRANSFER_DST)
        {
            return Err("WSI transfer destination unsupported".into());
        }
        let formats = s.loader.get_physical_device_surface_formats(p, s.handle)?;
        let src = instance.get_physical_device_format_properties(p, vk::Format::R8G8B8A8_UNORM);
        if !src
            .optimal_tiling_features
            .contains(vk::FormatFeatureFlags::BLIT_SRC)
        {
            return Err("scene blit source unsupported".into());
        }
        let format = formats
            .into_iter()
            .find(|f| {
                matches!(
                    f.format,
                    vk::Format::B8G8R8A8_UNORM | vk::Format::R8G8B8A8_UNORM
                ) && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
                    && instance
                        .get_physical_device_format_properties(p, f.format)
                        .optimal_tiling_features
                        .contains(vk::FormatFeatureFlags::BLIT_DST)
            })
            .ok_or("no compatible UNORM WSI format")?;
        let extent = select_extent(&caps, size)?;
        let count = select_count(&caps)?;
        let alpha = [
            vk::CompositeAlphaFlagsKHR::OPAQUE,
            vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED,
            vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED,
            vk::CompositeAlphaFlagsKHR::INHERIT,
        ]
        .into_iter()
        .find(|f| caps.supported_composite_alpha.contains(*f))
        .ok_or("no composite alpha")?;
        let loader = ash::khr::swapchain::Device::new(instance, dev);
        let handle = loader.create_swapchain(
            &vk::SwapchainCreateInfoKHR::default()
                .surface(s.handle)
                .min_image_count(count)
                .image_format(format.format)
                .image_color_space(format.color_space)
                .image_extent(extent)
                .image_array_layers(1)
                .image_usage(vk::ImageUsageFlags::TRANSFER_DST)
                .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                .pre_transform(caps.current_transform)
                .composite_alpha(alpha)
                .present_mode(vk::PresentModeKHR::FIFO)
                .clipped(true),
            None,
        )?;
        let mut out = Self {
            dev: dev.clone(),
            loader,
            handle,
            images: Vec::new(),
            extent,
            acquired: vk::Semaphore::null(),
            completed: Vec::new(),
        };
        out.images = out.loader.get_swapchain_images(handle)?;
        if out.images.len() > MAX_IMAGES || out.images.is_empty() {
            return Err("WSI image limit".into());
        }
        out.acquired = dev.create_semaphore(&vk::SemaphoreCreateInfo::default(), None)?;
        for _ in &out.images {
            out.completed
                .push(dev.create_semaphore(&vk::SemaphoreCreateInfo::default(), None)?);
        }
        println!(
            "GRAFITO_WSI_SWAPCHAIN extent={}x{} images={} format={:?} mode=FIFO transfer_dst=true",
            extent.width,
            extent.height,
            out.images.len(),
            format.format
        );
        Ok(out)
    }
    pub unsafe fn acquire(&self) -> Res<u32> {
        let (index, _) = self.loader.acquire_next_image(
            self.handle,
            2_000_000_000,
            self.acquired,
            vk::Fence::null(),
        )?;
        if index as usize >= self.images.len() {
            return Err("invalid acquired image".into());
        }
        Ok(index)
    }
    pub unsafe fn record(&self, cmd: vk::CommandBuffer, source: vk::Image, index: u32) {
        let image = self.images[index as usize];
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        let before = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .image(image)
            .subresource_range(range);
        self.dev.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[before],
        );
        let layers = vk::ImageSubresourceLayers::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .layer_count(1);
        let blit = vk::ImageBlit::default()
            .src_subresource(layers)
            .dst_subresource(layers)
            .src_offsets([
                vk::Offset3D { x: 0, y: 0, z: 0 },
                vk::Offset3D {
                    x: W as i32,
                    y: H as i32,
                    z: 1,
                },
            ])
            .dst_offsets([
                vk::Offset3D { x: 0, y: 0, z: 0 },
                vk::Offset3D {
                    x: self.extent.width as i32,
                    y: self.extent.height as i32,
                    z: 1,
                },
            ]);
        self.dev.cmd_blit_image(
            cmd,
            source,
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &[blit],
            vk::Filter::NEAREST,
        );
        let after = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::PRESENT_SRC_KHR)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .image(image)
            .subresource_range(range);
        self.dev.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::BOTTOM_OF_PIPE,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[after],
        );
    }
    pub unsafe fn submit_present(
        &self,
        queue: vk::Queue,
        cmd: vk::CommandBuffer,
        fence: vk::Fence,
        index: u32,
    ) -> Res<()> {
        // Acquisition semaphore consumed by the fence-completed submit.
        // Presentation semaphore is dedicated to each swapchain image, and
        // re-used only after the same image is acquired again.
        let wait = [self.acquired];
        let signal = [self.completed[index as usize]];
        let stages = [vk::PipelineStageFlags::TRANSFER];
        let cmds = [cmd];
        self.dev.queue_submit(
            queue,
            &[vk::SubmitInfo::default()
                .wait_semaphores(&wait)
                .wait_dst_stage_mask(&stages)
                .command_buffers(&cmds)
                .signal_semaphores(&signal)],
            fence,
        )?;
        self.loader.queue_present(
            queue,
            &vk::PresentInfoKHR::default()
                .wait_semaphores(&signal)
                .swapchains(&[self.handle])
                .image_indices(&[index]),
        )?;
        Ok(())
    }
}
impl Drop for Swapchain {
    fn drop(&mut self) {
        unsafe {
            let _ = self.dev.device_wait_idle();
            for s in self.completed.drain(..) {
                self.dev.destroy_semaphore(s, None);
            }
            self.dev.destroy_semaphore(self.acquired, None);
            self.loader.destroy_swapchain(self.handle, None);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extent_count_bounds() {
        let mut c = vk::SurfaceCapabilitiesKHR::default()
            .current_extent(vk::Extent2D {
                width: u32::MAX,
                height: u32::MAX,
            })
            .min_image_extent(vk::Extent2D {
                width: 1,
                height: 1,
            })
            .max_image_extent(vk::Extent2D {
                width: 1920,
                height: 1080,
            })
            .min_image_count(2)
            .max_image_count(0);
        assert_eq!(
            select_extent(&c, (1280, 720)).unwrap(),
            vk::Extent2D {
                width: 1280,
                height: 720
            }
        );
        assert_eq!(select_count(&c).unwrap(), 3);
        c.min_image_count = 9;
        assert!(select_count(&c).is_err());
        c.current_extent = vk::Extent2D {
            width: 0,
            height: 720,
        };
        assert!(select_extent(&c, (1280, 720)).is_err());
    }
}

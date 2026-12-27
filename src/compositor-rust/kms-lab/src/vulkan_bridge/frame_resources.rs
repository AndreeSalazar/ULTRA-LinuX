// SPDX-License-Identifier: GPL-2.0-only
//! Creacion, inicializacion y export de framebuffer Vulkan.
use super::{Candidate,Frame,Gpu,Instance,Import,NativeBuffer,checked_layout,pattern,DMA,USAGE};
use crate::{gbm_path,Card,Res};
use ash::vk;
use drm::{buffer::{DrmFourcc,DrmModifier},control::{self,AtomicCommitFlags,Device as _,FbCmd2Flags}};
use std::os::fd::{AsFd,FromRawFd,OwnedFd};

#[allow(clippy::too_many_arguments)]
pub(super) fn make_frame<'a, 'b>(
    ctx: &'b Instance,
    dev: &ash::Device,
    physical: vk::PhysicalDevice,
    q: u32,
    c: Candidate,
    card: &'a Card,
    con: control::connector::Handle,
    crtc: control::crtc::Handle,
    plane: control::plane::Handle,
    mode: control::Mode,
    mode_blob: u64,
    present: bool,
    prisma: bool,
) -> Res<Frame<'a, 'b>> {
    let inst = &ctx.instance;
    let (w, h) = mode.size();
    let (w, h) = (u32::from(w), u32::from(h));
    let mut gpu = Gpu {
        _instance: ctx,
        shared: true,
        dev: dev.clone(),
        img: vk::Image::null(),
        mem: vk::DeviceMemory::null(),
        pool: vk::CommandPool::null(),
        fence: vk::Fence::null(),
        view: vk::ImageView::null(),
        pass: vk::RenderPass::null(),
        framebuffer: vk::Framebuffer::null(),
        submitted: false,
        ui: None,
    };
    let extent = vk::Extent3D {
        width: w,
        height: h,
        depth: 1,
    };
    let mods = [c.modifier];
    let mut tiling =
        vk::ImageDrmFormatModifierListCreateInfoEXT::default().drm_format_modifiers(&mods);
    let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(DMA);
    let info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(c.format)
        .extent(extent)
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
        .usage(if c.capture{USAGE|vk::ImageUsageFlags::TRANSFER_SRC}else{USAGE})
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .push_next(&mut tiling)
        .push_next(&mut external);
    gpu.img = unsafe { gpu.dev.create_image(&info, None) }?;
    let req = unsafe { gpu.dev.get_image_memory_requirements(gpu.img) };
    if req.size == 0 || req.size > 512 * 1024 * 1024 {
        return Err("image allocation outside diagnostic bound".into());
    }
    let mem = unsafe { inst.get_physical_device_memory_properties(physical) };
    let idx = (0..mem.memory_type_count)
        .filter(|i| req.memory_type_bits & (1 << i) != 0)
        .find(|i| {
            mem.memory_types[*i as usize]
                .property_flags
                .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
        })
        .ok_or("no device-local memory type")?;
    let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(DMA);
    let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(gpu.img);
    gpu.mem = unsafe {
        gpu.dev.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(idx)
                .push_next(&mut export)
                .push_next(&mut dedicated),
            None,
        )
    }?;
    unsafe { gpu.dev.bind_image_memory(gpu.img, gpu.mem, 0) }?;
    let mod_api = ash::ext::image_drm_format_modifier::Device::new(inst, &gpu.dev);
    let mut actual = vk::ImageDrmFormatModifierPropertiesEXT::default();
    unsafe { mod_api.get_image_drm_format_modifier_properties(gpu.img, &mut actual) }?;
    if actual.drm_format_modifier != c.modifier {
        return Err("driver changed negotiated modifier".into());
    }
    let layout = unsafe {
        gpu.dev.get_image_subresource_layout(
            gpu.img,
            vk::ImageSubresource {
                aspect_mask: vk::ImageAspectFlags::MEMORY_PLANE_0_EXT,
                mip_level: 0,
                array_layer: 0,
            },
        )
    };
    let (pitch, offset) =
        checked_layout(w, h, layout.row_pitch, layout.offset, layout.size, req.size)?;
    // Initialize the Vulkan image on the GPU; no readback or CPU mapping. The
    // fence is bounded. TEST_ONLY never reads/scans the image.
    gpu.pool = unsafe {
        gpu.dev.create_command_pool(
            &vk::CommandPoolCreateInfo::default().queue_family_index(q),
            None,
        )
    }?;
    let cmd = unsafe {
        gpu.dev.allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::default()
                .command_pool(gpu.pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1),
        )
    }?[0];
    let range = vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .level_count(1)
        .layer_count(1);
    unsafe {
        gpu.dev.begin_command_buffer(
            cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;
        if present {
            pattern(&mut gpu, cmd, c.format, w, h, range, &mem, prisma)?;
            let barrier = [vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                .new_layout(vk::ImageLayout::GENERAL)
                .src_queue_family_index(q)
                .dst_queue_family_index(vk::QUEUE_FAMILY_FOREIGN_EXT)
                .image(gpu.img)
                .subresource_range(range)
                .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)];
            gpu.dev.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &barrier,
            );
        } else {
            let barrier = [vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(gpu.img)
                .subresource_range(range)
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
            gpu.dev.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &barrier,
            );
            gpu.dev.cmd_clear_color_image(
                cmd,
                gpu.img,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &vk::ClearColorValue {
                    float32: [0.08, 0.78, 0.90, 1.],
                },
                &[range],
            );
            let barrier = [vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .new_layout(vk::ImageLayout::GENERAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(gpu.img)
                .subresource_range(range)
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
            gpu.dev.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &barrier,
            );
        }
        gpu.dev.end_command_buffer(cmd)?;
        gpu.fence = gpu
            .dev
            .create_fence(&vk::FenceCreateInfo::default(), None)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        gpu.dev
            .queue_submit(gpu.dev.get_device_queue(q, 0), &submit, gpu.fence)?;
        gpu.submitted = true;
        gpu.dev.wait_for_fences(&[gpu.fence], true, 2_000_000_000)?;
        gpu.submitted = false;
    }
    println!(
        "GRAFITO_VULKAN_CLEAR_PASS {}x{} fence=true readback=0 foreign_release={present}",
        w, h
    );
    let fd_api = ash::khr::external_memory_fd::Device::new(inst, &gpu.dev);
    let fd = unsafe {
        fd_api.get_memory_fd(
            &vk::MemoryGetFdInfoKHR::default()
                .memory(gpu.mem)
                .handle_type(DMA),
        )
    }?;
    if fd < 0 {
        return Err("invalid exported DMA-BUF descriptor".into());
    }
    let owned = unsafe { OwnedFd::from_raw_fd(fd) };
    let handle = card.prime_fd_to_buffer(owned.as_fd())?;
    let mut imported = Import {
        card,
        handle: Some(handle),
        fb: None,
        blob: None,
    };
    let fmt = DrmFourcc::try_from(c.fourcc)?;
    let buffer = NativeBuffer {
        size: (w, h),
        format: fmt,
        modifier: DrmModifier::from(c.modifier),
        handle,
        pitch,
        offset,
    };
    let fb = card.add_planar_framebuffer(&buffer, FbCmd2Flags::MODIFIERS)?;
    imported.fb = Some(fb);
    let blob = mode_blob;
    let (mut request, _, fb_prop) = gbm_path::build_request(card, con, crtc, plane, mode, blob)?;
    request.add_raw_property(plane.into(), fb_prop, u32::from(fb) as u64);
    card.atomic_commit(
        AtomicCommitFlags::TEST_ONLY | AtomicCommitFlags::ALLOW_MODESET,
        request,
    )?;
    println!("GRAFITO_VULKAN_DMA_KMS_TEST_PASS {}x{} pitch={} offset={} modifier=0x{:016x} no_modeset=true",w,h,pitch,offset,c.modifier);
    Ok(Frame {
        imported,
        gpu,
        cmd,
        range,
    })
}

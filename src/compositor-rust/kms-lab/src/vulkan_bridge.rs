// SPDX-License-Identifier: GPL-2.0-only
//! One native Vulkan image, exported by DMA-BUF and imported in the same DRM
//! device. A KMS TEST_ONLY validates scanout without ever changing the display.
use crate::{gbm_path, modifier_blob, Card, Props, Res};
use ash::vk;
use drm::{
    buffer::{self, DrmFourcc, DrmModifier, PlanarBuffer},
    control::{self, AtomicCommitFlags, Device as _, FbCmd2Flags},
    Device as _, DriverCapability,
};
use std::{
    collections::BTreeSet,
    ffi::CStr,
    fs,
    os::fd::{AsFd, FromRawFd, OwnedFd},
    path::Path,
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
fn eligible(
    pair: (u32, u64),
    m: vk::DrmFormatModifierPropertiesEXT,
    p: vk::ImageFormatProperties,
    e: vk::ExternalMemoryProperties,
    w: u32,
    h: u32,
) -> bool {
    let features = vk::FormatFeatureFlags::COLOR_ATTACHMENT | vk::FormatFeatureFlags::TRANSFER_DST;
    m.drm_format_modifier == pair.1
        && m.drm_format_modifier_plane_count == 1
        && m.drm_format_modifier_tiling_features.contains(features)
        && e.compatible_handle_types.contains(DMA)
        && e.external_memory_features
            .contains(vk::ExternalMemoryFeatureFlags::EXPORTABLE)
        && p.max_extent.width >= w
        && p.max_extent.height >= h
        && p.max_extent.depth >= 1
        && p.max_mip_levels >= 1
        && p.max_array_layers >= 1
        && p.sample_counts.contains(vk::SampleCountFlags::TYPE_1)
        && p.max_resource_size >= u64::from(w) * u64::from(h) * 4
}
fn checked_layout(
    w: u32,
    h: u32,
    pitch: u64,
    offset: u64,
    size: u64,
    allocation: u64,
) -> Res<(u32, u32)> {
    if w == 0
        || h == 0
        || pitch < u64::from(w) * 4
        || size == 0
        || offset.checked_add(size).is_none_or(|end| end > allocation)
    {
        return Err("invalid exported image layout".into());
    }
    Ok((pitch.try_into()?, offset.try_into()?))
}
fn candidates(
    inst: &ash::Instance,
    physical: vk::PhysicalDevice,
    pairs: &BTreeSet<(u32, u64)>,
    w: u32,
    h: u32,
) -> Res<Vec<Candidate>> {
    let mut result = Vec::new();
    for (fourcc, format) in [
        (modifier_blob::XR24, vk::Format::B8G8R8A8_UNORM),
        (modifier_blob::XB24, vk::Format::R8G8B8A8_UNORM),
    ] {
        let mut list = vk::DrmFormatModifierPropertiesListEXT::default();
        unsafe {
            inst.get_physical_device_format_properties2(
                physical,
                format,
                &mut vk::FormatProperties2::default().push_next(&mut list),
            );
        }
        let n = list.drm_format_modifier_count;
        if n > 4096 {
            return Err("excessive modifier count".into());
        }
        if n == 0 {
            continue;
        }
        let mut mods = vec![vk::DrmFormatModifierPropertiesEXT::default(); n as usize];
        let mut list = vk::DrmFormatModifierPropertiesListEXT::default()
            .drm_format_modifier_properties(&mut mods);
        unsafe {
            inst.get_physical_device_format_properties2(
                physical,
                format,
                &mut vk::FormatProperties2::default().push_next(&mut list),
            );
        }
        let actual = list.drm_format_modifier_count as usize;
        if actual > mods.len() {
            return Err("modifier list changed".into());
        }
        for m in mods.into_iter().take(actual) {
            let pair = (fourcc, m.drm_format_modifier);
            if !pairs.contains(&pair) || m.drm_format_modifier_plane_count != 1 {
                continue;
            }
            let mut external =
                vk::PhysicalDeviceExternalImageFormatInfo::default().handle_type(DMA);
            let mut modifier = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default()
                .drm_format_modifier(pair.1)
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            let info = vk::PhysicalDeviceImageFormatInfo2::default()
                .format(format)
                .ty(vk::ImageType::TYPE_2D)
                .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
                .usage(USAGE)
                .push_next(&mut external)
                .push_next(&mut modifier);
            let mut memory = vk::ExternalImageFormatProperties::default();
            let mut out = vk::ImageFormatProperties2::default().push_next(&mut memory);
            let p = match unsafe {
                inst.get_physical_device_image_format_properties2(physical, &info, &mut out)
            } {
                Ok(()) => out.image_format_properties,
                Err(vk::Result::ERROR_FORMAT_NOT_SUPPORTED) => continue,
                Err(e) => return Err(e.into()),
            };
            if eligible(pair, m, p, memory.external_memory_properties, w, h) {
                // Keep the previously selected pair; ask for TRANSFER_SRC only
                // if the *combined* external image usage is also exportable.
                let capture = if m.drm_format_modifier_tiling_features.contains(vk::FormatFeatureFlags::TRANSFER_SRC) {
                    let cap_info = info.usage(USAGE | vk::ImageUsageFlags::TRANSFER_SRC);
                    let mut cap_mem = vk::ExternalImageFormatProperties::default();
                    let mut cap_out = vk::ImageFormatProperties2::default().push_next(&mut cap_mem);
                    unsafe { inst.get_physical_device_image_format_properties2(physical, &cap_info, &mut cap_out) }.is_ok()
                        && eligible(pair, m, cap_out.image_format_properties, cap_mem.external_memory_properties, w, h)
                } else { false };
                result.push(Candidate {
                    fourcc,
                    modifier: pair.1,
                    format,
                    capture,
                });
            }
        }
    }
    result.sort_by_key(|c| (c.fourcc != modifier_blob::XR24, c.modifier));
    result.dedup();
    Ok(result)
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
/// Validate a client's exact-size opaque DMA buffer against the current
/// primary plane without changing it. No live client scanout or release.
fn test_client_scanout(
    card:&Card,plane:control::plane::Handle,w:u32,h:u32,
    pairs:&BTreeSet<(u32,u64)>,client:&grafito_wayland_lab::native::DmaWindow,
    description:(u32,u64,u32,u32),owned:[Option<buffer::Handle>;2],
)->Res<()>{
    let (fourcc,modifier,pitch,offset)=description;
    if !pairs.contains(&(fourcc,modifier)){return Err("primary plane format/modifier unsupported".into())}
    let fd=client.buffer.handles().next().ok_or("client DMA fd absent")?;
    let handle=card.prime_fd_to_buffer(fd)?;
    // PRIME returns the existing handle for a duplicate import in this
    // DRM file namespace. Never close one of our two live framebuffer handles.
    if owned.contains(&Some(handle)){return Err("client aliases compositor framebuffer".into())}
    let mut import=Import{card,handle:Some(handle),fb:None,blob:None};
    let spec=NativeBuffer{size:(w,h),format:DrmFourcc::try_from(fourcc)?,modifier:DrmModifier::from(modifier),handle,pitch,offset};
    let fb=card.add_planar_framebuffer(&spec,FbCmd2Flags::MODIFIERS)?;
    import.fb=Some(fb);
    let before=card.get_plane(plane)?.framebuffer();
    let fb_prop=Props::read(card,plane)?.get("FB_ID")?.0;
    let mut req=control::atomic::AtomicModeReq::new();
    req.add_raw_property(plane.into(),fb_prop,u32::from(fb) as u64);
    card.atomic_commit(AtomicCommitFlags::TEST_ONLY,req)?;
    if card.get_plane(plane)?.framebuffer()!=before{return Err("TEST_ONLY changed primary framebuffer".into())}
    // Explicit cleanup before continuing composition: this was never a live framebuffer.
    card.destroy_framebuffer(fb)?;import.fb=None;
    card.close_buffer(handle)?;import.handle=None;
    Ok(())
}
pub fn test(
    card: &Card,
    path: &Path,
    con: control::connector::Handle,
    crtc: control::crtc::Handle,
    plane: control::plane::Handle,
    mode: control::Mode,
    present: bool,
    prisma: bool,
    pump: &dyn Fn(i32) -> Res<()>,
    live: Option<&[std::fs::File]>,
    native_wayland: bool,
    persistent:bool,
) -> Res<()> {
    let (w, h) = mode.size();
    let (w, h) = (u32::from(w), u32::from(h));
    let plane_info = card.get_plane(plane)?;
    let blob_id = Props::read(card, plane)?.get("IN_FORMATS")?.1;
    if blob_id == 0 {
        return Err("missing IN_FORMATS blob".into());
    }
    let pairs =
        modifier_blob::parse(&card.get_property_blob(blob_id)?).ok_or("malformed IN_FORMATS")?;
    let pairs: BTreeSet<_> = pairs
        .into_iter()
        .filter(|(f, _)| plane_info.formats().contains(f))
        .collect();
    if pairs.is_empty() {
        return Err("no explicit plane pairs".into());
    }
    if card
        .get_driver_capability(DriverCapability::AddFB2Modifiers)
        .unwrap_or(0)
        == 0
    {
        return Err("KMS AddFB2Modifiers unavailable".into());
    }
    let node = path.file_name().ok_or("DRM node")?;
    let sys = fs::read_to_string(Path::new("/sys/class/drm").join(node).join("dev"))?;
    let (major, minor) = sys.trim().split_once(':').ok_or("DRM device identity")?;
    let (major, minor) = (major.parse::<i64>()?, minor.parse::<i64>()?);
    // No window system or EGL loader: choose only the physical Vulkan device matching the DRM card.
    let entry = unsafe { ash::Entry::load() }?;
    let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_2);
    let instance = unsafe {
        entry.create_instance(
            &vk::InstanceCreateInfo::default().application_info(&app),
            None,
        )
    }?;
    let ctx = Instance {
        _entry: entry,
        instance,
    };
    let inst = &ctx.instance;
    let req_ext = [
        ash::khr::external_memory_fd::NAME,
        ash::ext::external_memory_dma_buf::NAME,
        ash::ext::image_drm_format_modifier::NAME,
        ash::ext::physical_device_drm::NAME,
    ];
    let mut matches = Vec::new();
    for p in unsafe { inst.enumerate_physical_devices() }? {
        let ext = unsafe { inst.enumerate_device_extension_properties(p) }?;
        if !req_ext.iter().all(|n| {
            ext.iter()
                .any(|e| unsafe { CStr::from_ptr(e.extension_name.as_ptr()) } == *n)
        }) {
            continue;
        }
        let mut drm = vk::PhysicalDeviceDrmPropertiesEXT::default();
        unsafe {
            inst.get_physical_device_properties2(
                p,
                &mut vk::PhysicalDeviceProperties2::default().push_next(&mut drm),
            );
        }
        if drm.has_primary != 0
            && drm.primary_major == major
            && drm.primary_minor == minor
            && unsafe { inst.get_physical_device_properties(p) }.api_version >= vk::API_VERSION_1_2
        {
            matches.push(p)
        }
    }
    if matches.len() != 1 {
        return Err("Vulkan DRM identity/required extensions did not uniquely match".into());
    }
    let physical = matches[0];
    let props = unsafe { inst.get_physical_device_properties(physical) };
    println!(
        "GRAFITO_VULKAN_DRM_MATCH {} primary={major}:{minor}",
        unsafe { CStr::from_ptr(props.device_name.as_ptr()) }.to_string_lossy()
    );
    let candidates = candidates(inst, physical, &pairs, w, h)?;
    for c in &candidates {
        println!(
            "GRAFITO_DMA_CANDIDATE fourcc=0x{:08x} modifier=0x{:016x} {}x{}",
            c.fourcc, c.modifier, w, h
        )
    }
    let mut c = *candidates
        .first()
        .ok_or("no exact exportable Vulkan/KMS pair")?;
    let queues = unsafe { inst.get_physical_device_queue_family_properties(physical) };
    let q = queues
        .iter()
        .position(|p| p.queue_count > 0 && p.queue_flags.contains(vk::QueueFlags::GRAPHICS))
        .ok_or("no graphics queue")? as u32;
    if persistent{
        // Read-only profile for the uniquely matched physical Vulkan/DRM device.
        println!("GRAFITO_GPU_CAPS vendor=0x{:04x} device=0x{:04x} driver_raw=0x{:08x} api={}.{}.{} timestamp_ns={} graphics_family={q} scope=linux_drm_match",
            props.vendor_id,props.device_id,props.driver_version,
            vk::api_version_major(props.api_version),vk::api_version_minor(props.api_version),
            vk::api_version_patch(props.api_version),props.limits.timestamp_period);
        for (i,f) in queues.iter().enumerate(){
            println!("GRAFITO_GPU_QUEUE family={i} count={} flags=0x{:x} timestamp_bits={}",f.queue_count,f.queue_flags.as_raw(),f.timestamp_valid_bits);
        }
        let mem=unsafe{inst.get_physical_device_memory_properties(physical)};
        for (i,h) in mem.memory_heaps[..(mem.memory_heap_count as usize).min(mem.memory_heaps.len())].iter().enumerate(){
            println!("GRAFITO_GPU_HEAP heap={i} bytes={} flags=0x{:x}",h.size,h.flags.as_raw());
        }
        println!("GRAFITO_GPU_POLICY selected_graphics_family={q} queues_requested=1 experimental_profile=false");
    }
    if live.is_some(){crate::telemetry::startup_mark("vulkan_device_selected");}
    let priorities = [1f32];
    let qinfo = [vk::DeviceQueueCreateInfo::default()
        .queue_family_index(q)
        .queue_priorities(&priorities)];
    let mut enabled = vec![
        req_ext[0].as_ptr(),
        req_ext[1].as_ptr(),
        req_ext[2].as_ptr(),
    ];
    let extensions = unsafe { inst.enumerate_device_extension_properties(physical) }?;
    let foreign=extensions.iter().any(|e|unsafe{CStr::from_ptr(e.extension_name.as_ptr())}==ash::ext::queue_family_foreign::NAME);
    println!("GRAFITO_FOREIGN_QUEUE supported={foreign}");
    if present && !foreign {
        return Err("VK_EXT_queue_family_foreign unavailable; direct scanout not attempted".into());
    }
    if present {
        enabled.push(ash::ext::queue_family_foreign::NAME.as_ptr());
    }

    // EXT_image_drm_format_modifier requires bind_memory2/get_memory_requirements2
    // already core in Vulkan 1.1, and image_format_list in Vulkan 1.2.
    let dev = unsafe {
        inst.create_device(
            physical,
            &vk::DeviceCreateInfo::default()
                .queue_create_infos(&qinfo)
                .enabled_extension_names(&enabled),
            None,
        )
    }?;
    let owner = DeviceOwner(dev);
    let blob: u64 = card.create_property_blob(&mode)?.into();
    let _mode = Import {
        card,
        handle: None,
        fb: None,
        blob: Some(blob),
    };
    // Do not request transfer-source usage for diagnostics or non-live paths.
    c.capture &= persistent && live.is_some();
    let mut first = match make_frame(
        &ctx, &owner.0, physical, q, c, card, con, crtc, plane, mode, blob, present, prisma,
    ) {
        Ok(frame) => frame,
        Err(e) if c.capture => {
            eprintln!("GRAFITO_SCREENSHOT_DISABLE reason={e}");
            c.capture = false;
            make_frame(&ctx, &owner.0, physical, q, c, card, con, crtc, plane, mode, blob, present, prisma)?
        }
        Err(e) => return Err(e),
    };
    let fb = first.imported.fb.ok_or("framebuffer missing")?;
    if let Some(inputs) = live {
        let mut second = match make_frame(
            &ctx, &owner.0, physical, q, c, card, con, crtc, plane, mode, blob, true, true,
        ) {
            Ok(frame)=>frame,
            Err(e) if c.capture=>{
                eprintln!("GRAFITO_SCREENSHOT_DISABLE_SECOND reason={e}");
                c.capture=false;
                make_frame(&ctx,&owner.0,physical,q,c,card,con,crtc,plane,mode,blob,true,true)?
            }
            Err(e)=>return Err(e),
        };
        println!("GRAFITO_SCREENSHOT_SUPPORTED {} explicit_only=true",c.capture);
        let fb2 = second.imported.fb.ok_or("second framebuffer missing")?;
        if first.imported.handle == second.imported.handle {
            return Err("duplicate GEM handle".into());
        }
        let mut input = crate::native_input::Live::new();
        let mut dock_pending=[None::<std::time::Instant>;7];
        if persistent{input.persistent(); input.shell.physical_mode=Some((w as u16,h as u16,mode.vrefresh()));}
        let mut frames = 0u64;
        input.set_display_size(w,h);
        println!("GRAFITO_DISPLAY_ACTIVE {} client_resolution={}x{} chrome_design=1280x720 native_millihz={}",crate::mode_label(mode),w,h,crate::mode_refresh_millihz(mode));
        let mut server = if native_wayland {
            let runtime =
                std::env::var_os("XDG_RUNTIME_DIR").ok_or("private Wayland runtime missing")?;
            input.capture_events();
            Some(grafito_wayland_lab::native::NativeSession::new_with_mode(Path::new(&runtime),w,h,crate::mode_refresh_millihz(mode) as i32)?)
        } else {
            None
        };
        if persistent{if let Some(s)=server.as_mut(){s.switch(0);}}
        let mem = unsafe { inst.get_physical_device_memory_properties(physical) };
        let mut overlay = if server.is_some() {
            Some(unsafe {
                crate::client_overlay::Overlay::new_with_atlas(&owner.0,&mem,first.gpu.pass,w,h,w,h)
            }?)
        } else {
            None
        };
        let mut top_overlay:Option<(crate::client_overlay::Overlay,u32,u32)>=None;
        let mut wallpaper=if persistent{
            match unsafe{crate::wallpaper::Wallpaper::load(&owner.0,&mem,first.gpu.pass,w,h)}{
                Ok(value)=>value,Err(e)=>{eprintln!("GRAFITO_WALLPAPER_FALLBACK {e}");None}
            }
        }else{None};
        let importer=if persistent {
            if let (Some(s),Some(o))=(server.as_mut(),overlay.as_ref()){
                let renderer=crate::dma_client::Importer::new(inst,&owner.0,physical,o.descriptor_layout(),o.sampler())?;
                let formats=renderer.formats();
                if formats.is_empty(){println!("GRAFITO_CLIENT_DMA_UNAVAILABLE");None}
                else{
                    let shared=std::rc::Rc::new(std::cell::RefCell::new(renderer));
                    let cb=std::rc::Rc::downgrade(&shared);
                    // The selected physical device's DRM render node is the advertised device.
                    let mut prop=vk::PhysicalDeviceDrmPropertiesEXT::default();
                    unsafe{inst.get_physical_device_properties2(physical,&mut vk::PhysicalDeviceProperties2::default().push_next(&mut prop));}
                    if prop.has_render==0{return Err("Vulkan render node missing".into());}
                    let device=libc::makedev(prop.render_major as u32,prop.render_minor as u32);
                    println!("GRAFITO_CLIENT_DMA_GLOBAL formats={} sync=implicit_read_fence",formats.len());
                    s.enable_dmabuf(device,formats,Box::new(move|d|cb.upgrade().is_some_and(|r|match r.borrow_mut().import(d){Ok(())=>true,Err(e)=>{eprintln!("GRAFITO_CLIENT_DMA_REJECT {e}");false}})))?;
                    Some(shared)
                }
            }else{None}
        }else{None};
        #[cfg(feature="xwayland")]
        let mut pending_steam=false;
        let mut apps = if server.is_some() {
            Some(crate::native_app::AppSet::new(
                crate::mode_label(mode),
                card.get_connector(con,false)?.modes().iter().copied()
                    .filter(|m|crate::daily_mode(*m)).map(crate::mode_label).collect::<Vec<_>>().join(","),importer.is_some(),persistent
            )?)
        } else {
            None
        };
        let own_handles=[first.imported.handle,second.imported.handle];
        let mut preflight_attempts=0u32;let mut preflight_pass=0u32;
        let mut probed_fullscreen=false;
        let mut no_shm_frames=0u64;let mut atlas_uploads=0u64;let mut atlas_bytes=0u64;
        let mut fullscreen_frames=0u64;let mut dma_frames=0u64;
        let mut hidden_base_skips=0u64;
        let mut candidate_without_transaction=0u64;
        let mut redraw_wall=crate::direct_present::Timing::default();
        let mut fence_wall=crate::direct_present::Timing::default();
        // Fixed-size host timing bins only, no per-frame logs or disk writes.
        // Frame phases are recorded for completed non-screenshot draws;
        // retries and blocking idle waits belong to their own populations.
        let mut dispatch_wall=crate::direct_present::Timing::default();
        let mut input_control_wall=crate::direct_present::Timing::default();
        let mut dma_prepare_wall=crate::direct_present::Timing::default();
        let mut scene_setup_wall=crate::direct_present::Timing::default();
        let mut command_wall=crate::direct_present::Timing::default();
        let mut event_wait_wall=crate::direct_present::Timing::default();
        let mut dma_retry_wall=crate::direct_present::Timing::default();
        let mut last_report=std::time::Instant::now();
        crate::telemetry::startup_mark("apps_and_buffers_ready");
        let mut waiting_for_flip = false;
        let mut pending_surface = false;
        let mut pending_dma=0usize; let mut dma_presented=0u64;let mut dma_deferred=0u64;
        let mut native_generations = 0u64;
        let mut saw_surface = false;
        let mut scene_dirty = true;
        let mut screenshot_pending:Option<ultra_compositor_core::Rect>=None;
        let mut screenshot_copies=0u64;let mut screenshot_files=0u64;let mut screenshot_bytes=0u64;
        let mut telemetry=crate::telemetry::Sampler::new();
        crate::direct_present::loop_frames(
            card,
            con,
            crtc,
            plane,
            mode,
            &[fb, fb2],
            blob,
            if persistent{0}else{60000},
            pump,
            &mut |front,ownership| {
                use crate::direct_present::Step;
                let dispatch_begin=std::time::Instant::now();
                if let Some(s) = server.as_mut() {
                    if waiting_for_flip {
                        s.presented()?;
                        waiting_for_flip = false;
                        saw_surface |= pending_surface;
                        if pending_dma>0{
                            if dma_presented==0{println!("GRAFITO_CLIENT_DMA_PRESENT_PASS surfaces={pending_dma} readback=0");}
                            dma_presented+=pending_dma as u64;
                            pending_dma=0;
                        }
                    }
                    if s.pump()? {
                        scene_dirty = true;
                        native_generations += 1;
                    }
                }
                // The previous redraw waits its fence before returning. Do not retire imported textures
                // while either frame has unresolved GPU work; this also runs on the idle path.
                if let Some(d)=importer.as_ref(){d.borrow_mut().prune_completed(!first.gpu.submitted && !second.gpu.submitted);}
                let dispatch_elapsed=dispatch_begin.elapsed();
                let control_begin=std::time::Instant::now();
                if let Some(s)=server.as_ref(){
                    input.set_top_layer_rects(s.top_layer_rects());
                    input.set_window_state(s.fullscreen(),s.maximized());
                    input.pointer_state(s.pointer_position(),s.pointer_constrained());
                }
                if !input.poll(inputs)? {
                    return Ok(Step::Stop);
                }
                if let Some(s) = server.as_mut() {
                    for event in input.drain_packets() {
                        match event{
                            crate::native_input::PhysicalEvent::Logical(event)=>{s.route(event);}
                            crate::native_input::PhysicalEvent::Relative{raw,delta,gain}=>{s.route_relative(raw,delta,gain);}
                        }
                    }
                    input.pointer_state(s.pointer_position(),s.pointer_constrained());
                    let (hscroll,vscroll)=input.take_scroll();s.scroll(hscroll,vscroll);
                    input.sync_leds(inputs,s.leds());
                    // Clicking a workspace in the chrome or using Super+number operates real window placement.
                    // Route decisions are synchronized rather than creating preview windows.
                    if input.shell.active != s.workspace() {
                        // Physical workspace short-cut and chrome agree; input has priority for this event.
                        s.switch(input.shell.active);
                    }
                    if persistent {
                        let now=std::time::Instant::now();
                        let clicks=std::mem::take(&mut input.dock_clicked);
                        for i in 0..7{
                            if clicks&(1<<i)==0{continue;}
                            if s.activate_dock_app(i){
                                dock_pending[i]=None;input.shell.active=s.workspace();scene_dirty=true;
                            }else if dock_pending[i].is_none_or(|t|now.duration_since(t).as_secs()>=2){
                                dock_pending[i]=Some(now);input.launches|=ultra_compositor_core::dock::launch_flag(i);
                            }
                        }
                    }
                    if s.surfaces > 0 {input.shell.panel = false;}
                    if persistent{
                        telemetry.poll();input.set_sensitivity(telemetry.sensitivity);
                        if let Some((glass,accent))=telemetry.appearance{if input.shell.glass!=glass||input.shell.accent!=accent{input.shell.glass=glass;input.shell.accent=accent;scene_dirty=true;}}
                        let (occupied,total,visible,minimized)=s.workspace_status();
                        let real=crate::shell_state::RealStatus{occupied,windows:total as u8,visible:visible as u8,minimized:minimized as u8,cpu:telemetry.cpu_percent,ram_mib:telemetry.used_mib,dock:s.dock_status()};
                        if input.shell.real_status!=Some(real){input.shell.real_status=Some(real);scene_dirty=true;}
                    }
                }
                if let Some(apps)=apps.as_mut(){
                    let (flags,workspace)=apps.requests();
                    if let Some(n)=workspace{input.shell.active=n;if let Some(s)=server.as_mut(){s.switch(n);}scene_dirty=true;}
                    let mut flags=std::mem::take(&mut input.launches)|flags;
                    if persistent&&flags&8!=0{
                        if let Some(s)=server.as_mut(){if s.activate_dock_app(6){
                            input.shell.active=s.workspace();scene_dirty=true;flags&=!8;
                        }}
                    }
                    apps.update(flags);
                    let extras=input.take_extra()|apps.take_extra();
                    apps.update_extra(extras);
                    #[cfg(feature="xwayland")]
                    if persistent {
                        if let Some(s)=server.as_mut(){
                            // Steam/URI launch requests the authenticated X server on demand.
                            // Retain it for this session: tray/update windows may temporarily disappear.
                            if flags&16384!=0 || (flags&8192!=0&&!apps.steam_running()){
                                match s.start_xwayland(None){
                                    Ok(_)=>{pending_steam|=flags&8192!=0&&!apps.steam_running();}
                                    Err(e)=>eprintln!("GRAFITO_NATIVE_X11_START_FAIL {e}"),
                                }
                            }
                            if pending_steam {
                                if let Some((display,auth))=s.xwayland_connection(){
                                    pending_steam=false;
                                    if let Err(e)=apps.launch_steam(&display,&auth){eprintln!("GRAFITO_STEAM_LAUNCH_FAIL {e}");}
                                }else if !s.xwayland_running(){pending_steam=false;}
                            }
                        }
                    }
                }
                let capture_window=input.take_screenshot_window();
                let capture_screen=input.take_screenshot_request();
                if capture_window||capture_screen{
                    if c.capture{
                        let full=ultra_compositor_core::Rect::new(0,0,w,h).ok();
                        let chosen=if capture_window{server.as_ref().and_then(|s|s.focused_rect()).and_then(|r|full.and_then(|f|ultra_compositor_core::shm_blit::intersect(r,f)))}else{full};
                        if let Some(rect)=chosen{screenshot_pending=Some(rect);scene_dirty=true;}
                        else{eprintln!("GRAFITO_SCREENSHOT_UNAVAILABLE reason=no_focused_window");}
                    }else{eprintln!("GRAFITO_SCREENSHOT_UNAVAILABLE reason=transfer_src");}
                }
                scene_dirty |= input.take_dirty();
                let control_elapsed=control_begin.elapsed();
                if !scene_dirty {
                    if persistent{
                        if let Some(s)=server.as_ref(){
                            let wait_begin=std::time::Instant::now();
                            s.wait_for_activity(inputs)?;
                            event_wait_wall.record(wait_begin.elapsed());
                            return Ok(Step::AlreadyWaited);
                        }
                    }
                    return Ok(Step::Idle);
                }
                let prepare_begin=std::time::Instant::now();
                let show_shm=server.as_ref().is_some_and(|s|s.has_shm_clients());
                use crate::dma_client::Blocked;
                let (clients,ready_dma,blocked)=if let (Some(d),Some(s))=(importer.as_ref(),server.as_ref()){
                    d.borrow_mut().prepare(s.dma_windows(),s.generation)
                }else{(Vec::new(),0,server.as_ref().and_then(|s|s.dma_windows().iter().find(|w|!w.visible.is_empty())).map(|w|Blocked::Invalid(w.id)))};
                let prepare_elapsed=prepare_begin.elapsed();
                let setup_begin=std::time::Instant::now();
                // Front remains unchanged and no callback for an unseen scene.
                if let Some(blocked)=blocked {
                    dma_retry_wall.record(prepare_elapsed);
                    dma_deferred=dma_deferred.saturating_add(1);
                    scene_dirty=true;
                    match blocked {
                        Blocked::Pending(_)=>{
                            if let (Some(d),Some(s))=(importer.as_ref(),server.as_ref()){
                                let d=d.borrow();let wait_begin=std::time::Instant::now();
                                s.wait_for_dma_activity(inputs,d.pending_fds())?;
                                event_wait_wall.record(wait_begin.elapsed());
                                return Ok(Step::DmaWaited);
                            }
                        }
                        Blocked::Invalid(id)|Blocked::TimedOut(id)=>{
                            let reason=if matches!(blocked,Blocked::Invalid(_)){"invalid"}else{"timeout"};
                            if server.as_mut().is_some_and(|s|s.quarantine_dma_window(id)){
                                if let Some(d)=importer.as_ref(){let mut d=d.borrow_mut();d.quarantines=d.quarantines.saturating_add(1);}
                                eprintln!("GRAFITO_DMA_QUARANTINE id={id} reason={reason} minimized=true client_alive=true retained_front=true");
                            }else{return Err("DMA quarantine failed; restore session".into());}
                        }
                    }
                    return Ok(Step::DmaDeferred);
                }
                let texture = overlay
                    .as_mut()
                    .zip(server.as_ref())
                    .map(|(o, s)| (o, s.atlas(), s.atlas_generation,show_shm,s.atlas_damage()));
                if let Some(s)=server.as_ref(){
                    if !s.fullscreen(){probed_fullscreen=false;}
                    if persistent&&s.fullscreen()&&!probed_fullscreen&&preflight_attempts<8
                        &&s.surfaces==1&&s.dma_windows().len()==1&&clients.len()==1&&ready_dma==1
                        &&s.decorations().is_empty()&&input.edges()==(false,false)&&screenshot_pending.is_none(){
                        let client=&s.dma_windows()[0];
                        if let Some(desc)=crate::dma_client::scanout_candidate(client,w,h){
                            probed_fullscreen=true;preflight_attempts+=1;
                            match test_client_scanout(card,plane,w,h,&pairs,client,desc,own_handles){
                                Ok(())=>{preflight_pass+=1;println!("GRAFITO_CLIENT_SCANOUT_TEST_ONLY_PASS {}x{} fourcc=0x{:08x} modifier=0x{:016x} scope=single_buffer active=false composition_retained=true",w,h,desc.0,desc.1);}
                                Err(e)=>eprintln!("GRAFITO_CLIENT_SCANOUT_TEST_ONLY_REJECT {e} active=false composition_retained=true"),
                            }
                        }
                    }
                }
                // A notification, dialog, alpha format, partial viewport or
                // scaled client disables the optimisation. Keep the same DRM
                // presentation, cursor, screenshots and fence ownership path.
                use ultra_compositor_core::render_policy::{Scene,ScanoutBlocker};
                let cursor=if input.cursor_shell_owned(){Default::default()}else{server.as_ref().map(|s|s.cursor_frame()).unwrap_or_default()};
                let mut scene=Scene::default();
                if let Some(s)=server.as_ref(){
                    let desc=if s.dma_windows().len()==1&&clients.len()==1&&ready_dma==1{
                        crate::dma_client::scanout_candidate(&s.dma_windows()[0],w,h)
                    }else{None};
                    scene=Scene{fullscreen:s.fullscreen(),single_surface:s.surfaces==1,shm:show_shm,
                        top_layer:s.top_layer_atlas().is_some(),decorations:!s.decorations().is_empty(),
                        edges:input.edges()!=(false,false),capture:screenshot_pending.is_some(),
                        software_cursor:!matches!(&cursor,grafito_wayland_lab::native::CursorFrame::Hidden),
                        exact_opaque_dma:desc.is_some(),
                        compatible_plane_format:desc.is_some_and(|(fmt,modif,_,_)|pairs.contains(&(fmt,modif)))};
                }
                // Edges were always composited even when wallpaper was hidden.
                // Conservative admission: no skipped mesh unless all shell content is obscured.
                let opaque_cover=scene.desktop_mesh_hidden();
                let blocker=scene.blocker();
                if blocker==ScanoutBlocker::TransactionUnavailable{
                    candidate_without_transaction=candidate_without_transaction.saturating_add(1);
                }
                let top_data=server.as_ref().and_then(|s|s.top_layer_atlas());
                if let Some((_,_,r))=top_data{
                    if top_overlay.as_ref().is_none_or(|(_,aw,ah)|(*aw,*ah)!=(r.width(),r.height())){
                        top_overlay=None;
                        match unsafe{crate::client_overlay::Overlay::new_with_atlas(&owner.0,&mem,first.gpu.pass,w,h,r.width(),r.height())}{
                            Ok(o)=>top_overlay=Some((o,r.width(),r.height())),Err(_)=>eprintln!("GRAFITO_TOP_LAYER_ALLOCATION_FAIL"),
                        }
                    }
                }else{top_overlay=None;}
                let top_texture=top_overlay.as_mut().zip(top_data).map(|((o,_,_),(pixels,generation,r))|(o,pixels,generation,r));
                let back = if front == 0 { &mut second } else { &mut first };
                if let Some(ui)=back.gpu.ui.as_mut(){
                    ui.set_edges(input.edges());
                    ui.set_decorations(server.as_ref().map(|s|s.decorations()).unwrap_or(&[]));
                    ui.set_cursor(cursor,input.position_pixels());
                }
                let mut capture=if let Some(rect)=screenshot_pending.take(){
                    match crate::capture::Capture::new_region(&owner.0,&mem,w,h,c.format,rect){
                        Ok(capture)=>Some(capture),
                        Err(e)=>{eprintln!("GRAFITO_SCREENSHOT_UNAVAILABLE reason={e}");None}
                    }
                }else{None};
                let setup_elapsed=setup_begin.elapsed();
                let draw_begin=std::time::Instant::now();
                let tx=ownership.begin(1-front).map_err(|e|format!("frame begin: {e:?}"))?;
                crate::guardian::mark(crate::guardian::Stage::Vulkan);
                let fence_wait=redraw(back, q, w, h, &input.shell, if input.shell.gaming||opaque_cover{None}else{wallpaper.as_mut()},texture,&clients,opaque_cover,top_texture,capture.as_mut())?;
                // redraw returns only after this GPU fence succeeded.
                ownership.gpu_ready(tx).map_err(|e|format!("frame GPU ready: {e:?}"))?;
                if opaque_cover{hidden_base_skips+=1;}
                if capture.is_none(){
                    let draw_elapsed=draw_begin.elapsed();
                    redraw_wall.record(draw_elapsed);fence_wall.record(fence_wait);
                    dispatch_wall.record(dispatch_elapsed);input_control_wall.record(control_elapsed);
                    dma_prepare_wall.record(prepare_elapsed);scene_setup_wall.record(setup_elapsed);
                    command_wall.record(draw_elapsed.saturating_sub(fence_wait));
                }
                if !show_shm{no_shm_frames+=1;}
                if let Some(o)=overlay.as_ref(){let stats=o.upload_stats();atlas_uploads=stats.full.saturating_add(stats.partial);atlas_bytes=stats.bytes;}
                if !clients.is_empty(){dma_frames+=1;}
                if server.as_ref().is_some_and(|s|s.fullscreen()){fullscreen_frames+=1;}
                if persistent&&last_report.elapsed()>=std::time::Duration::from_secs(5){
                    let shm_bytes=server.as_ref().map_or(0,|s|s.copied.saturating_mul(4));
                    println!("GRAFITO_RENDER_WINDOW hidden_base_skips={hidden_base_skips} fullscreen_frames={fullscreen_frames} dma_frames={dma_frames} no_shm_frames={no_shm_frames} atlas_uploads={atlas_uploads} atlas_upload_bytes={atlas_bytes} shm_visible_pixel_bytes={shm_bytes} redraw_wall_mean_us={} fence_wait_mean_us={} dma_readback=0 client_scanout_active=false scope=cumulative_composite_host_timing",redraw_wall.mean_us(),fence_wall.mean_us());
                    println!("GRAFITO_SCANOUT_ROUTE mode=composite reason={} candidate_without_transaction={candidate_without_transaction} active=false scope=current_frame",blocker.label());
                    last_report=std::time::Instant::now();
                }
                if let Some(cap)=capture.as_mut(){
                    screenshot_copies=screenshot_copies.saturating_add(1);screenshot_bytes=screenshot_bytes.saturating_add(cap.bytes_readback());
                    if cap.saved{screenshot_files=screenshot_files.saturating_add(1);}
                    if let (Some(file),Some(s))=(cap.clipboard_file.take(),server.as_mut()){
                        if let Err(e)=s.screenshot_to_clipboard(file){eprintln!("GRAFITO_SCREENSHOT_CLIPBOARD_FAILED {e}");}
                    }
                }

                scene_dirty = false;
                frames += 1;
                waiting_for_flip = server.is_some();
                pending_surface = server.as_ref().is_some_and(|s| s.surfaces>s.dma_windows().len())||!clients.is_empty();
                pending_dma=ready_dma;
                Ok(Step::Flip(tx))
            },
        )?;
        if let Some(o)=overlay.as_ref(){let s=o.upload_stats();println!("GRAFITO_SHM_TRANSFER_STATS full={} partial={} bytes={} scope=main_atlas",s.full,s.partial,s.bytes);}
        println!("GRAFITO_RENDER_STATS hidden_base_skips={hidden_base_skips} fullscreen_frames={fullscreen_frames} dma_frames={dma_frames} no_shm_frames={no_shm_frames} atlas_uploads={atlas_uploads} atlas_upload_bytes={atlas_bytes} redraw_wall_mean_us={} redraw_wall_p95_ms={:?} fence_wait_mean_us={} fence_wait_p95_ms={:?} client_scanout_tests={preflight_attempts} client_scanout_test_pass={preflight_pass} client_scanout_active=false scope=composite_host_timing_excluding_screenshot",redraw_wall.mean_us(),redraw_wall.percentile_ms(95),fence_wall.mean_us(),fence_wall.percentile_ms(95));
        println!("GRAFITO_RENDER_PHASES draws={} dispatch_mean_us={} dispatch_p95_ms={:?} input_control_mean_us={} input_control_p95_ms={:?} dma_prepare_mean_us={} dma_prepare_p95_ms={:?} setup_mean_us={} setup_p95_ms={:?} command_host_mean_us={} command_host_p95_ms={:?} event_wait_count={} event_wait_mean_us={} dma_retry_count={} dma_retry_prepare_mean_us={} scope=host_cumulative_non_screenshot_draws",
            dispatch_wall.count,dispatch_wall.mean_us(),dispatch_wall.percentile_ms(95),
            input_control_wall.mean_us(),input_control_wall.percentile_ms(95),dma_prepare_wall.mean_us(),dma_prepare_wall.percentile_ms(95),
            scene_setup_wall.mean_us(),scene_setup_wall.percentile_ms(95),command_wall.mean_us(),command_wall.percentile_ms(95),
            event_wait_wall.count,event_wait_wall.mean_us(),dma_retry_wall.count,dma_retry_wall.mean_us());
        println!("GRAFITO_SCREENSHOT_STATS copies={screenshot_copies} files={screenshot_files} bytes={} continuous_readback=0",screenshot_bytes);
        if let Some(s) = server.as_ref() {
            if !persistent&&!saw_surface {
                return Err("no real wl_shm application reached scanout".into());
            }
            println!("GRAFITO_DMA_DEFERRED count={dma_deferred} policy=retain_front");
            println!("GRAFITO_SHM_CACHE_STATS rebuilds={} skipped={} texture_generation={}",s.atlas_rebuilds,s.atlas_skips,s.atlas_generation);
            println!("GRAFITO_NATIVE_WAYLAND_PASS frames={frames} commits={native_generations} presented={} copied_client_pixels={} readback=0 dma_presented={dma_presented} scope=actual_wayland",s.presented,s.copied);
        } else {
            println!(
                "GRAFITO_NATIVE_LIVE_PASS frames={frames} readback=0 pipelines=2 actual_apps=false"
            );
        }
        let a=first.gpu.ui.as_ref().map(|x|x.stats()).unwrap_or_default();
        let b=second.gpu.ui.as_ref().map(|x|x.stats()).unwrap_or_default();
        if persistent{println!("GRAFITO_TELEMETRY compositor_pss_kib={:?} system_used_mib={:?} cpu_percent={:?}",crate::telemetry::snapshot_pss(),telemetry.used_mib,telemetry.cpu_percent);}
        println!("GRAFITO_MESH_STATS rebuilds={} cursor_updates={} upload_bytes={}",a.0+b.0,a.1+b.1,a.2+b.2);
        let hidden_rounds=first.gpu.ui.as_ref().map_or(0,|x|x.hidden_mesh_rounds())+second.gpu.ui.as_ref().map_or(0,|x|x.hidden_mesh_rounds());
        println!("GRAFITO_HIDDEN_MESH_STATS rounds={hidden_rounds} candidate_without_transaction={candidate_without_transaction} bypass_active=false");
        if let Some(d)=importer.as_ref(){let d=d.borrow();let c=d.cache_stats();println!("GRAFITO_CLIENT_DMA_STATS imports={} draws={} readback=0 live={} referenced_bytes={} peak_live={} peak_referenced_bytes={} pruned={} pruned_bytes={} fence_exports={} fence_reuses={} quarantines={}",d.imports,d.draws,c.live,c.referenced_bytes,c.peak_live,c.peak_referenced_bytes,c.pruned,c.pruned_bytes,d.fence_exports,d.fence_reuses,d.quarantines);}
        drop(apps);drop(server);drop(importer);drop(overlay);
        second.cleanup()?;
    } else if present {
        crate::direct_present::once(
            card,
            con,
            crtc,
            plane,
            mode,
            fb,
            blob,
            if prisma { 15000 } else { 8000 },
            pump,
        )?;
    }
    first.cleanup()?;
    println!("GRAFITO_VULKAN_DMA_CLEANUP_PASS");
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
#[allow(clippy::too_many_arguments)]
fn make_frame<'a, 'b>(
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
fn redraw(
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
#[cfg(test)]
fn dump_visual_test_frame(name:&str,w:u32,h:u32,pixels:&[u8])->Res<()>{
    use std::io::Write;
    let Some(directory)=std::env::var_os("GRAFITO_VISUAL_CAPTURE_DIR") else{return Ok(())};
    if pixels.len()!=w as usize*h as usize*4||w>3840||h>2160{return Err("visual capture dimensions".into())}
    let path=std::path::PathBuf::from(directory).join(name);
    let mut out=std::io::BufWriter::new(std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?);
    write!(out,"P6\n{} {}\n255\n",w,h)?;
    let mut row=vec![0u8;w as usize*3];
    for source in pixels.chunks_exact(w as usize*4){
        for (rgba,rgb) in source.chunks_exact(4).zip(row.chunks_exact_mut(3)){
            rgb.copy_from_slice(&[rgba[2],rgba[1],rgba[0]]);
        }
        out.write_all(&row)?;
    }
    out.flush()?;println!("GRAFITO_VISUAL_CAPTURE_PASS {} scope=actual_vulkan_offscreen",path.display());
    Ok(())
}
// GPU regression only: no DRM device and no modeset; explicit software ICD.
#[cfg(test)]
#[test]
#[ignore = "requires software Vulkan driver"]
fn prisma_native_shader_offscreen() -> Res<()> {
    let entry = unsafe { ash::Entry::load() }?;
    let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_2);
    let instance = unsafe {
        entry.create_instance(
            &vk::InstanceCreateInfo::default().application_info(&app),
            None,
        )
    }?;
    let ctx = Instance {
        _entry: entry,
        instance,
    };
    let inst = &ctx.instance;
    let p=unsafe{inst.enumerate_physical_devices()}?.into_iter().find(|&p|unsafe{inst.get_physical_device_properties(p)}.device_type==vk::PhysicalDeviceType::CPU).ok_or("software GPU required")?;
    let queues = unsafe { inst.get_physical_device_queue_family_properties(p) };
    let q = queues
        .iter()
        .position(|f| f.queue_count > 0 && f.queue_flags.contains(vk::QueueFlags::GRAPHICS))
        .ok_or("graphics queue")? as u32;
    let priorities = [1.0];
    let qi = [vk::DeviceQueueCreateInfo::default()
        .queue_family_index(q)
        .queue_priorities(&priorities)];
    let dev = unsafe {
        inst.create_device(
            p,
            &vk::DeviceCreateInfo::default().queue_create_infos(&qi),
            None,
        )
    }?;
    let mut gpu = Gpu {
        _instance: &ctx,
        shared: false,
        dev,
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
    let mem = unsafe { inst.get_physical_device_memory_properties(p) };
    let memory_type = |bits: u32, flags: vk::MemoryPropertyFlags| -> Res<u32> {
        (0..mem.memory_type_count)
            .find(|&i| {
                bits & (1 << i) != 0 && mem.memory_types[i as usize].property_flags.contains(flags)
            })
            .ok_or("memory type".into())
    };
    let (w, h) = (1920, 1080);
    let format = vk::Format::B8G8R8A8_UNORM;
    let extent = vk::Extent3D {
        width: w,
        height: h,
        depth: 1,
    };
    let bytes = u64::from(w) * u64::from(h) * 4;
    struct Readback {
        dev: ash::Device,
        buffer: vk::Buffer,
        memory: vk::DeviceMemory,
    }
    impl Drop for Readback {
        fn drop(&mut self) {
            unsafe {
                let _ = self.dev.device_wait_idle();
                self.dev.destroy_buffer(self.buffer, None);
                self.dev.free_memory(self.memory, None);
            }
        }
    }
    unsafe {
        gpu.img = gpu.dev.create_image(
            &vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(format)
                .extent(extent)
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC)
                .sharing_mode(vk::SharingMode::EXCLUSIVE),
            None,
        )?;
        let r = gpu.dev.get_image_memory_requirements(gpu.img);
        gpu.mem = gpu.dev.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(r.size)
                .memory_type_index(memory_type(
                    r.memory_type_bits,
                    vk::MemoryPropertyFlags::DEVICE_LOCAL,
                )?),
            None,
        )?;
        gpu.dev.bind_image_memory(gpu.img, gpu.mem, 0)?;
        let mut readback = Readback {
            dev: gpu.dev.clone(),
            buffer: vk::Buffer::null(),
            memory: vk::DeviceMemory::null(),
        };
        readback.buffer = gpu.dev.create_buffer(
            &vk::BufferCreateInfo::default()
                .size(bytes)
                .usage(vk::BufferUsageFlags::TRANSFER_DST)
                .sharing_mode(vk::SharingMode::EXCLUSIVE),
            None,
        )?;
        let r = gpu.dev.get_buffer_memory_requirements(readback.buffer);
        readback.memory = gpu.dev.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(r.size)
                .memory_type_index(memory_type(
                    r.memory_type_bits,
                    vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                )?),
            None,
        )?;
        gpu.dev
            .bind_buffer_memory(readback.buffer, readback.memory, 0)?;
        gpu.pool = gpu.dev.create_command_pool(
            &vk::CommandPoolCreateInfo::default().queue_family_index(q),
            None,
        )?;
        let cmd = gpu.dev.allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::default()
                .command_pool(gpu.pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1),
        )?[0];
        gpu.dev
            .begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default())?;
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        pattern(&mut gpu, cmd, format, w, h, range, &mem, true)?;
        let b = [vk::ImageMemoryBarrier::default()
            .image(gpu.img)
            .subresource_range(range)
            .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)];
        gpu.dev.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &b,
        );
        let region = [vk::BufferImageCopy::default()
            .image_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .layer_count(1),
            )
            .image_extent(extent)];
        gpu.dev.cmd_copy_image_to_buffer(
            cmd,
            gpu.img,
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            readback.buffer,
            &region,
        );
        gpu.dev.end_command_buffer(cmd)?;
        gpu.fence = gpu
            .dev
            .create_fence(&vk::FenceCreateInfo::default(), None)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        gpu.dev
            .queue_submit(gpu.dev.get_device_queue(q, 0), &submit, gpu.fence)?;
        gpu.submitted = true;
        gpu.dev.wait_for_fences(&[gpu.fence], true, 5_000_000_000)?;
        gpu.submitted = false;
        let data = gpu
            .dev
            .map_memory(readback.memory, 0, bytes, vk::MemoryMapFlags::empty())?;
        let pixels = std::slice::from_raw_parts(data.cast::<u8>(), bytes as usize);
        let unique: std::collections::BTreeSet<_> = pixels
            .chunks_exact(4)
            .map(|p| u32::from_le_bytes(p.try_into().unwrap()))
            .collect();
        let nonblack = pixels
            .chunks_exact(4)
            .filter(|p| p[0] > 15 || p[1] > 15 || p[2] > 15)
            .count();
        let cyan = pixels
            .chunks_exact(4)
            .filter(|p| p[1] > 140 && p[0] > 100 && p[2] < 120)
            .count();
        let opaque = pixels.chunks_exact(4).filter(|p| p[3] == 255).count();
        let first = pixels.to_vec();
        dump_visual_test_frame("panel.ppm",w,h,pixels)?;
        gpu.dev.unmap_memory(readback.memory);
        println!("PRISMA_OFFSCREEN_PASS {}x{} unique={} nonblack={nonblack} cyan={cyan} opaque={opaque} scope=software_test_only",w,h,unique.len());
        assert!(
            unique.len() > 500
                && nonblack > 1_000_000
                && cyan > 1000
                && opaque == w as usize * h as usize
        );
        // Test repeated rendering with the same pipeline, vertex buffer, image and render pass.
        // Software GPU has no KMS or foreign queue; only this test maps pixels.
        let mut shell = crate::prisma_render::shell();
        shell.active = 6;
        shell.panel = false;
        shell.pointer = Some((640, 360));
        gpu.ui.as_mut().unwrap().update(&shell)?;
        gpu.dev.reset_fences(&[gpu.fence])?;
        gpu.dev
            .reset_command_pool(gpu.pool, vk::CommandPoolResetFlags::empty())?;
        gpu.dev
            .begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default())?;
        let acquire = [vk::ImageMemoryBarrier::default()
            .image(gpu.img)
            .subresource_range(range)
            .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
            .new_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .src_access_mask(vk::AccessFlags::TRANSFER_READ)
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)];
        gpu.dev.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &acquire,
        );
        record_pattern(&gpu, cmd, w, h, None,None,&[],false,None)?;
        gpu.dev.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &b,
        );
        gpu.dev.cmd_copy_image_to_buffer(
            cmd,
            gpu.img,
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            readback.buffer,
            &region,
        );
        gpu.dev.end_command_buffer(cmd)?;
        gpu.dev
            .queue_submit(gpu.dev.get_device_queue(q, 0), &submit, gpu.fence)?;
        gpu.submitted = true;
        gpu.dev.wait_for_fences(&[gpu.fence], true, 5_000_000_000)?;
        gpu.submitted = false;
        let data = gpu
            .dev
            .map_memory(readback.memory, 0, bytes, vk::MemoryMapFlags::empty())?;
        let pixels = std::slice::from_raw_parts(data.cast::<u8>(), bytes as usize);
        dump_visual_test_frame("desktop.ppm",w,h,pixels)?;
        let changed = first
            .chunks_exact(4)
            .zip(pixels.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        gpu.dev.unmap_memory(readback.memory);
        assert!(changed > 100_000);
        println!("PRISMA_REUSE_PASS changed_pixels={changed} pipelines=1 scope=software_test_only");
        let before=gpu.ui.as_ref().unwrap().stats();
        shell.pointer=Some((643,363));gpu.ui.as_mut().unwrap().update(&shell)?;
        let after=gpu.ui.as_ref().unwrap().stats();
        assert_eq!(after.0,before.0);
        assert_eq!(after.1,before.1+1);
        let cursor_vertices=gpu.ui.as_ref().unwrap().cursor_vertex_count();
        assert!((1..=24_576).contains(&cursor_vertices),"bounded visible cursor mesh");
        let cursor_bytes=u64::from(cursor_vertices)*std::mem::size_of::<crate::desktop_scene::Vertex>() as u64;
        assert_eq!(after.2-before.2,cursor_bytes,"only cursor vertices may be uploaded");
        println!("GRAFITO_CURSOR_CACHE_PASS uploaded_bytes={cursor_bytes} vertices={cursor_vertices}");
        gpu.ui.as_mut().unwrap().update(&shell)?;
        assert_eq!(gpu.ui.as_ref().unwrap().stats(),after,"identical cursor/base must not re-upload");
        println!("GRAFITO_CURSOR_STABLE_PASS uploaded_bytes=0 scope=per_framebuffer");
        // Real software Vulkan mesh: mutate hidden desktop 100 times; the
        // cursor is unchanged and no hidden base upload is permitted.
        let original=shell.clone();
        let before_hidden=gpu.ui.as_ref().unwrap().stats();
        for i in 0..100{
            shell.active=(i%9) as u8;
            shell.glass=i%2==0;
            gpu.ui.as_mut().unwrap().update_for_frame(&shell,true)?;
        }
        assert_eq!(gpu.ui.as_ref().unwrap().stats(),before_hidden);
        assert_eq!(gpu.ui.as_ref().unwrap().hidden_mesh_rounds(),100);
        // Uncover after changing the desktop; stale base must rebuild.
        shell=original; shell.active=1;
        gpu.ui.as_mut().unwrap().update_for_frame(&shell,false)?;
        let restored=gpu.ui.as_ref().unwrap().stats();
        assert_eq!(restored.0,before_hidden.0+1);
        assert!(restored.2>before_hidden.2);
        println!("GRAFITO_HIDDEN_MESH_PASS rounds=100 hidden_upload_bytes=0 restored_rebuilds=1 scope=software_vulkan");
        // Real external Wayland in QEMU or another environment permitting private Unix sockets.
        // Otherwise exercise the exact texture pipeline with a bounded synthetic fixture only.
        let real_test = std::env::var_os("GRAFITO_REAL_CLIENT_TEST").is_some();
        let mut fixture = if real_test {
            Some(NativeFixture::new()?)
        } else {
            None
        };
        let mut server = if let Some(test) = fixture.as_mut() {
            let mut server = grafito_wayland_lab::native::NativeSession::new(&test.path)?;
            test.spawn("probe.py", &["23b96f", "callback.ok"])?;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
            while server.surfaces == 0 && std::time::Instant::now() < deadline {
                server.pump()?;
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(server.surfaces == 1 && server.copied > 0,"no real client buffer");
            let cached=(server.atlas_generation,server.copied);
            server.request_frame();assert!(server.pump()?);
            assert_eq!(cached,(server.atlas_generation,server.copied),"unmodified SHM atlas must be reused");
            println!("GRAFITO_SHM_CACHE_PASS generation={} copied_pixels={}",cached.0,cached.1);
            Some(server)
        } else {
            None
        };
        let mut synthetic = vec![0u8; 1280 * 720 * 4];
        if server.is_none() {
            for y in 54..214 {
                for x in 30..230 {
                    synthetic[(y * 1280 + x) * 4..(y * 1280 + x) * 4 + 4]
                        .copy_from_slice(&[0x23, 0xb9, 0x6f, 0xff]);
                }
            }
        }
        let atlas = server.as_ref().map(|s| s.atlas()).unwrap_or(&synthetic);
        assert!(
            atlas
                .chunks_exact(4)
                .filter(|p| *p == [0x23, 0xb9, 0x6f, 0xff])
                .count()
                > 20_000
        );
        let mut overlay = crate::client_overlay::Overlay::new(&gpu.dev, &mem, gpu.pass, w, h)?;
        gpu.dev.reset_fences(&[gpu.fence])?;
        gpu.dev
            .reset_command_pool(gpu.pool, vk::CommandPoolResetFlags::empty())?;
        gpu.dev
            .begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default())?;
        gpu.dev.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &acquire,
        );
        overlay.upload(cmd, atlas, server.as_ref().map_or(1, |s| s.atlas_generation))?;
        let mut wallpaper=crate::wallpaper::Wallpaper::fixture(&gpu.dev,&mem,gpu.pass,w,h)?;
        wallpaper.upload(cmd)?;
        record_pattern(&gpu, cmd, w, h, Some(&wallpaper),Some((&overlay,true)),&[],false,None)?;
        gpu.dev.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &b,
        );
        gpu.dev.cmd_copy_image_to_buffer(
            cmd,
            gpu.img,
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            readback.buffer,
            &region,
        );
        gpu.dev.end_command_buffer(cmd)?;
        gpu.dev
            .queue_submit(gpu.dev.get_device_queue(q, 0), &submit, gpu.fence)?;
        gpu.submitted = true;
        gpu.dev.wait_for_fences(&[gpu.fence], true, 5_000_000_000)?;
        gpu.submitted = false;
        let data = gpu
            .dev
            .map_memory(readback.memory, 0, bytes, vk::MemoryMapFlags::empty())?;
        let pixels = std::slice::from_raw_parts(data.cast::<u8>(), bytes as usize);
        let real = pixels
            .chunks_exact(4)
            .filter(|p| *p == [0x6f, 0xb9, 0x23, 255])
            .count();
        let expected_at = (100 * 1920 + 80) * 4;
        let sample = pixels[expected_at..expected_at + 4].to_vec();
        let wallpaper_at=(500*1920+1500)*4;let backdrop=pixels[wallpaper_at..wallpaper_at+4].to_vec();
        let chrome=pixels[(10*1920+5)*4..(10*1920+5)*4+4].to_vec();
        gpu.dev.unmap_memory(readback.memory);
        assert_eq!(chrome,[29,21,16,255],"wallpaper must not cover panel");
        wallpaper.finish_upload();
        assert_eq!(backdrop,[101,61,31,255],"wallpaper below actual window");
        assert!(real > 40_000, "actual client pixels missing: {real}");
        assert_eq!(sample, [0x6f, 0xb9, 0x23, 255], "actual client position");
        let base_generation=server.as_ref().map_or(1,|s|s.atlas_generation);
        let damage=ultra_compositor_core::Rect::new(48,74,17,13).unwrap();
        let mut changed=atlas.to_vec();
        for y in 74..87{for x in 48..65{changed[(y*1280+x)*4..(y*1280+x)*4+4].copy_from_slice(&[0xe1,0x34,0x43,0xff]);}}
        let before=overlay.upload_stats();let mut partial_pixels=None;
        for partial in [true,false]{
            gpu.dev.reset_fences(&[gpu.fence])?;
            gpu.dev.reset_command_pool(gpu.pool,vk::CommandPoolResetFlags::empty())?;
            gpu.dev.begin_command_buffer(cmd,&vk::CommandBufferBeginInfo::default())?;
            gpu.dev.cmd_pipeline_barrier(cmd,vk::PipelineStageFlags::TRANSFER,vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,vk::DependencyFlags::empty(),&[],&[],&acquire);
            if partial{overlay.upload_damage(cmd,&changed,base_generation+1,Some((base_generation,damage)))?;}
            else{overlay.upload(cmd,&changed,base_generation+2)?;}
            record_pattern(&gpu,cmd,w,h,Some(&wallpaper),Some((&overlay,true)),&[],false,None)?;
            gpu.dev.cmd_pipeline_barrier(cmd,vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,vk::PipelineStageFlags::TRANSFER,vk::DependencyFlags::empty(),&[],&[],&b);
            gpu.dev.cmd_copy_image_to_buffer(cmd,gpu.img,vk::ImageLayout::TRANSFER_SRC_OPTIMAL,readback.buffer,&region);
            gpu.dev.end_command_buffer(cmd)?;
            gpu.dev.queue_submit(gpu.dev.get_device_queue(q,0),&submit,gpu.fence)?;
            gpu.submitted=true;gpu.dev.wait_for_fences(&[gpu.fence],true,5_000_000_000)?;gpu.submitted=false;
            let data=gpu.dev.map_memory(readback.memory,0,bytes,vk::MemoryMapFlags::empty())?;
            let pixels=std::slice::from_raw_parts(data.cast::<u8>(),bytes as usize).to_vec();gpu.dev.unmap_memory(readback.memory);
            if partial{let at=(120*1920+84)*4;assert_eq!(&pixels[at..at+4],&[0x43,0x34,0xe1,255],"partial damage visible");let stats=overlay.upload_stats();assert_eq!(stats.bytes-before.bytes,17*13*4);assert_eq!(stats.partial-before.partial,1);partial_pixels=Some(pixels);}
            else{assert_eq!(partial_pixels.as_ref(),Some(&pixels),"partial atlas output differs from full upload");}
        }
        println!("GRAFITO_SHM_DAMAGE_PASS partial_bytes={} full_bytes={} exact_pixels=true scope=software_test_only",17*13*4,atlas.len());
        let crop_rect=ultra_compositor_core::Rect::new(72,111,21,15).unwrap();
        let mut crop=crate::capture::Capture::new_region(&gpu.dev,&mem,w,h,format,crop_rect)?;
        gpu.dev.reset_fences(&[gpu.fence])?;
        gpu.dev.reset_command_pool(gpu.pool,vk::CommandPoolResetFlags::empty())?;
        gpu.dev.begin_command_buffer(cmd,&vk::CommandBufferBeginInfo::default())?;
        gpu.dev.cmd_pipeline_barrier(cmd,vk::PipelineStageFlags::TRANSFER,vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,vk::DependencyFlags::empty(),&[],&[],&acquire);
        record_pattern(&gpu,cmd,w,h,Some(&wallpaper),Some((&overlay,true)),&[],false,None)?;
        crop.record(cmd,gpu.img,b[0].subresource_range);
        gpu.dev.end_command_buffer(cmd)?;
        gpu.dev.queue_submit(gpu.dev.get_device_queue(q,0),&submit,gpu.fence)?;
        gpu.submitted=true;crop.in_flight=true;gpu.dev.wait_for_fences(&[gpu.fence],true,5_000_000_000)?;gpu.submitted=false;crop.in_flight=false;
        let full_pixels=partial_pixels.as_ref().ok_or("no reference image")?;
        let crop_pixels=crop.test_pixels()?;
        assert_eq!(crop_pixels.len(),21*15*4);
        for y in 0..15usize{let start=((111+y)*w as usize+72)*4;assert_eq!(&crop_pixels[y*84..(y+1)*84],&full_pixels[start..start+84]);}
        println!("GRAFITO_CAPTURE_WINDOW_PASS width=21 height=15 bytes={} exact=true scope=software_test_only",crop_pixels.len());
        gpu.dev.reset_fences(&[gpu.fence])?;
        gpu.dev.reset_command_pool(gpu.pool,vk::CommandPoolResetFlags::empty())?;
        gpu.dev.begin_command_buffer(cmd,&vk::CommandBufferBeginInfo::default())?;
        gpu.dev.cmd_pipeline_barrier(cmd,vk::PipelineStageFlags::TRANSFER,vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,vk::DependencyFlags::empty(),&[],&[],&acquire);
        overlay.upload(cmd,atlas,base_generation+3)?;
        let client=crate::dma_client::DrawClient::fixture(overlay.fixture_set());
        wallpaper.upload(cmd)?;
        record_pattern(&gpu,cmd,w,h,Some(&wallpaper),Some((&overlay,false)),&[client],false,None)?;
        gpu.dev.cmd_pipeline_barrier(cmd,vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,vk::PipelineStageFlags::TRANSFER,vk::DependencyFlags::empty(),&[],&[],&b);
        gpu.dev.cmd_copy_image_to_buffer(cmd,gpu.img,vk::ImageLayout::TRANSFER_SRC_OPTIMAL,readback.buffer,&region);
        gpu.dev.end_command_buffer(cmd)?;
        gpu.dev.queue_submit(gpu.dev.get_device_queue(q,0),&submit,gpu.fence)?;
        gpu.submitted=true;gpu.dev.wait_for_fences(&[gpu.fence],true,5_000_000_000)?;gpu.submitted=false;
        let data=gpu.dev.map_memory(readback.memory,0,bytes,vk::MemoryMapFlags::empty())?;
        let pixels=std::slice::from_raw_parts(data.cast::<u8>(),bytes as usize);
        let at=(50*1920+1000)*4;let sample=pixels[at..at+4].to_vec();
        assert_ne!(&pixels[expected_at..expected_at+4],&[0x6f,0xb9,0x23,255],"SHM layer must be omitted in DMA-only frame");
        let backdrop=pixels[wallpaper_at..wallpaper_at+4].to_vec();gpu.dev.unmap_memory(readback.memory);
        assert_eq!(backdrop,[101,61,31,255],"wallpaper remains after second draw");
        println!("GRAFITO_WALLPAPER_COMPOSITION_PASS background=true clients=true reuse=true");
        assert_eq!(sample,[0x6f,0xb9,0x23,255],"client viewport");
        println!("GRAFITO_CLIENT_VIEWPORT_PASS scope=software_descriptor_fixture");
        // Test the exact same pixels with and without the hidden backdrop. A
        // full-output opaque descriptor fixture is deliberately used instead
        // of falsely claiming physical DMA or scanout measurement in software.
        let opaque=[0x11,0x72,0xb4,0xff].repeat((1280*720) as usize);
        let mut normal=None;
        for skip in [false,true] {
            gpu.dev.reset_fences(&[gpu.fence])?;
            gpu.dev.reset_command_pool(gpu.pool,vk::CommandPoolResetFlags::empty())?;
            gpu.dev.begin_command_buffer(cmd,&vk::CommandBufferBeginInfo::default())?;
            gpu.dev.cmd_pipeline_barrier(cmd,vk::PipelineStageFlags::TRANSFER,vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,vk::DependencyFlags::empty(),&[],&[],&acquire);
            if !skip{overlay.upload(cmd,&opaque,u64::MAX)?;}
            let client=crate::dma_client::DrawClient::fixture_full(overlay.fixture_set(),1280,720);
            record_pattern(&gpu,cmd,w,h,if skip{None}else{Some(&wallpaper)},Some((&overlay,false)),&[client],skip,None)?;
            gpu.dev.cmd_pipeline_barrier(cmd,vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,vk::PipelineStageFlags::TRANSFER,vk::DependencyFlags::empty(),&[],&[],&b);
            gpu.dev.cmd_copy_image_to_buffer(cmd,gpu.img,vk::ImageLayout::TRANSFER_SRC_OPTIMAL,readback.buffer,&region);
            gpu.dev.end_command_buffer(cmd)?;
            gpu.dev.queue_submit(gpu.dev.get_device_queue(q,0),&submit,gpu.fence)?;
            gpu.submitted=true;gpu.dev.wait_for_fences(&[gpu.fence],true,5_000_000_000)?;gpu.submitted=false;
            let data=gpu.dev.map_memory(readback.memory,0,bytes,vk::MemoryMapFlags::empty())?;
            let pixels=std::slice::from_raw_parts(data.cast::<u8>(),bytes as usize).to_vec();
            gpu.dev.unmap_memory(readback.memory);
            assert_eq!(&pixels[wallpaper_at..wallpaper_at+4],&[0xb4,0x72,0x11,255]);
            if skip{assert_eq!(normal.as_ref(),Some(&pixels),"opaque fullscreen output changed");}
            else{normal=Some(pixels);}
        }
        println!("GRAFITO_OPAQUE_COVER_PASS pixels={} scope=software_descriptor_fixture",w*h);
        if let (Some(s), Some(test)) = (server.as_mut(), fixture.as_ref()) {
            s.presented()?;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            while !test.path.join("callback.ok").exists() && std::time::Instant::now() < deadline {
                s.pump()?;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(test.path.join("callback.ok").exists());
            println!("GRAFITO_WAYLAND_VULKAN_PASS real_pixels={real} callback=true scope=software_test_only");
        } else {
            println!(
                "GRAFITO_OVERLAY_SOFTWARE_PASS fixture_pixels={real} scope=synthetic_texture_only"
            );
        }
    }
    Ok(())
}
#[cfg(test)]
struct NativeFixture {
    path: std::path::PathBuf,
    child: Option<std::process::Child>,
}
#[cfg(test)]
impl NativeFixture {
    fn new() -> Res<Self> {
        use std::os::unix::fs::DirBuilderExt;
        let path = std::env::temp_dir().join(format!(
            "grafito-native-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self { path, child: None })
    }
    fn spawn(&mut self, name: &str, args: &[&str]) -> Res<()> {
        let dir = std::env::var_os("GRAFITO_TEST_CLIENT_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../wayland-lab")
            });
        let script = dir.join(name);
        let log = std::fs::File::create(self.path.join("client.log"))?;
        self.child = Some(
            std::process::Command::new("/usr/bin/python3")
                .arg(script)
                .args(args)
                .current_dir(&self.path)
                .env("XDG_RUNTIME_DIR", &self.path)
                .env("WAYLAND_DISPLAY", "grafito-live")
                .env("GDK_BACKEND", "wayland")
                .env("GRAFITO_TEST_INPUT", "1")
                .env("GRAFITO_ACTUAL_MODE","1920x1080@75")
                .env("GRAFITO_AVAILABLE_MODES","1920x1080@60,1920x1080@75,1280x720@60")
                .env_remove("DISPLAY")
                .stdout(log.try_clone()?)
                .stderr(log)
                .spawn()?,
        );
        Ok(())
    }
}
#[cfg(test)]
impl Drop for NativeFixture {
    fn drop(&mut self) {
        if let Some(c) = self.child.as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
#[cfg(test)]
#[test]
#[ignore="requires actual Mako, notify-send and D-Bus in an isolated guest"]
fn native_mako_real_notification()->Res<()>{
    use std::{process::{Child,Command,Stdio},time::{Duration,Instant}};
    struct Owned(Child);impl Drop for Owned{fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
    let fixture=NativeFixture::new()?;
    let mut server=grafito_wayland_lab::native::NativeSession::new(&fixture.path)?;
    let socket=fixture.path.join("bus");let address=format!("unix:path={}",socket.display());
    let _bus=Owned(Command::new("/usr/bin/dbus-daemon").args(["--session","--nofork","--address",&address]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?);
    let deadline=Instant::now()+Duration::from_secs(3);
    while !socket.exists()&&Instant::now()<deadline{std::thread::sleep(Duration::from_millis(10));}
    assert!(socket.exists());
    let cfg=fixture.path.join("mako.conf");
    std::fs::write(&cfg,"anchor=top-right\nwidth=350\nheight=160\nmargin=20\nbackground-color=#112233d0\nborder-color=#57e5f4ff\nborder-size=2\nborder-radius=10\nmarkup=0\ndefault-timeout=5000\n")?;
    let setup=|bin:&str|{let mut c=Command::new(bin);c.env("XDG_RUNTIME_DIR",&fixture.path).env("WAYLAND_DISPLAY","grafito-live").env("DBUS_SESSION_BUS_ADDRESS",&address).env_remove("DISPLAY").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());c};
    let mut mako=Owned(setup("/usr/bin/mako").arg("--config").arg(&cfg).spawn()?);
    let until=Instant::now()+Duration::from_millis(1000);
    while Instant::now()<until{if server.pump()?{server.presented()?;}assert!(mako.0.try_wait()?.is_none());std::thread::sleep(Duration::from_millis(10));}
    assert!(server.top_layer_atlas().is_none());
    let mut notify=Owned(setup("/usr/bin/notify-send").args(["--expire-time=5000","Grafito fixture","Synthetic notification only"]).spawn()?);
    let deadline=Instant::now()+Duration::from_secs(4);
    while server.top_layer_atlas().is_none()&&Instant::now()<deadline{if server.pump()?{server.presented()?;}std::thread::sleep(Duration::from_millis(10));}
    let (pixels,_,rect)=server.top_layer_atlas().ok_or("Mako layer never composed")?;
    assert!(rect.x()>640&&rect.y()<200&&rect.width()<=400&&rect.height()<=200);
    assert_eq!(pixels.len(),rect.width() as usize*rect.height() as usize*4);
    assert!(pixels.chunks_exact(4).any(|p|p[3]>0));
    assert!(pixels.chunks_exact(4).any(|p|p[3]>0&&p[3]<255));
    assert!(server.atlas().iter().all(|&v|v==0));assert!(!server.has_shm_clients());
    let deadline=Instant::now()+Duration::from_secs(2);
    loop{if let Some(status)=notify.0.try_wait()?{assert!(status.success());break;}assert!(Instant::now()<deadline);if server.pump()?{server.presented()?;}std::thread::sleep(Duration::from_millis(10));}
    let mut dismiss=Owned(setup("/usr/bin/makoctl").args(["dismiss","-a"]).spawn()?);
    let deadline=Instant::now()+Duration::from_secs(3);
    while server.top_layer_atlas().is_some()&&Instant::now()<deadline{if server.pump()?{server.presented()?;}std::thread::sleep(Duration::from_millis(10));}
    assert!(server.top_layer_atlas().is_none());
    let deadline=Instant::now()+Duration::from_secs(2);
    loop{if let Some(status)=dismiss.0.try_wait()?{assert!(status.success());break;}assert!(Instant::now()<deadline);if server.pump()?{server.presented()?;}std::thread::sleep(Duration::from_millis(10));}
    println!("GRAFITO_REAL_NOTIFICATION_PASS dbus=true layer=true alpha=true crop=true dismissed=true");
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "requires GTK3 and actual Wayland client process"]
fn native_gtk_editor_input() -> Res<()> {
    use ultra_compositor_core::input::InputEvent as I;
    let mut test = NativeFixture::new()?;
    let mut server = grafito_wayland_lab::native::NativeSession::new_with_mode(&test.path,1920,1080,75000)?;
    test.spawn("native-editor.py", &[])?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while server.surfaces == 0 && std::time::Instant::now() < deadline {
        if server.pump()? {
            server.presented()?;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(
        server.surfaces,
        1,
        "GTK did not map: {}",
        std::fs::read_to_string(test.path.join("client.log")).unwrap_or_default()
    );
    assert_eq!(server.atlas().len(),1920*1080*4);
    println!("GRAFITO_NATIVE_1080P_PASS atlas_bytes={} refresh=75000",server.atlas().len());
    assert!(server.route(I::Move { x: 450, y: 420 }));
    assert!(server.route(I::Button {
        code: 272,
        pressed: true
    }));
    assert!(server.route(I::Button {
        code: 272,
        pressed: false
    }));
    // Allow GTK to receive the pointer and focus before the keyboard event.
    for _ in 0..20 {
        if server.pump()? {
            server.presented()?;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(server.route(I::Key {
        code: 30,
        pressed: true
    }));
    assert!(server.route(I::Key {
        code: 30,
        pressed: false
    }));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
    loop {
        if server.pump()? {
            server.presented()?;
        }
        let log = std::fs::read_to_string(test.path.join("client.log")).unwrap_or_default();
        if log.contains("GRAFITO_EDITOR_INPUT_PASS") {
            println!(
                "GRAFITO_GTK_WAYLAND_INPUT_PASS surfaces={} copied_pixels={}",
                server.surfaces, server.copied
            );
            break;
        }
        if std::time::Instant::now() > deadline {
            return Err(format!("GTK input missing: {log}").into());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    // Real GTK gesture and close lifecycle, not just preview geometry.
    let before=server.focused_rect().ok_or("GTK focus missing")?;
    assert!(server.route(I::Key{code:125,pressed:true}));
    assert!(server.route(I::Move{x:1350,y:720}));
    assert!(server.route(I::Button{code:273,pressed:true}));
    assert!(server.route(I::Move{x:1125,y:570}));
    assert!(server.route(I::Button{code:273,pressed:false}));
    let resized=server.focused_rect().ok_or("resize lost window")?;
    assert!(resized.width()<before.width()&&resized.height()<before.height(),"real resize {before:?} -> {resized:?}");
    assert!(server.route(I::Move{x:450,y:300}));
    assert!(server.route(I::Button{code:272,pressed:true}));
    assert!(server.route(I::Move{x:525,y:345}));
    assert!(server.route(I::Button{code:272,pressed:false}));
    let moved=server.focused_rect().ok_or("move lost window")?;
    assert!(moved.x()>resized.x()&&moved.y()>resized.y(),"real move {resized:?} -> {moved:?}");
    assert!(server.route(I::Key{code:16,pressed:true}));assert!(server.route(I::Key{code:16,pressed:false}));
    assert!(server.route(I::Key{code:125,pressed:false}));
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(5);
    while server.windows>0&&std::time::Instant::now()<deadline{if server.pump()?{server.presented()?;}std::thread::sleep(std::time::Duration::from_millis(10));}
    assert_eq!(server.windows,0,"Super+Q should close real GTK client");
    println!("GRAFITO_REAL_GESTURES_PASS resize={}x{} move={},{} close=true",resized.width(),resized.height(),moved.x(),moved.y());
    // A separate real protocol client negotiates server decoration, not a mock UI.
    let mut deco_test=NativeFixture::new()?;
    let mut s=grafito_wayland_lab::native::NativeSession::new_with_mode(&deco_test.path,1920,1080,75000)?;
    deco_test.spawn("probe.py",&["23b96f","callback.ok","decorate"])?;
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(5);
    while (s.decorations().is_empty()||s.surfaces==0)&&std::time::Instant::now()<deadline{if s.pump()?{s.presented()?;}std::thread::sleep(std::time::Duration::from_millis(10));}
    assert_eq!(s.decorations().len(),1,"actual negotiated server decoration: {}",std::fs::read_to_string(deco_test.path.join("client.log")).unwrap_or_default());
    let click=|s:&mut grafito_wayland_lab::native::NativeSession,idx:usize|{
        let r=s.decorations()[0].frame.buttons[idx];
        assert!(s.route(I::Move{x:(r.x()+r.width()/2) as i32,y:(r.y()+r.height()/2) as i32}));
        assert!(s.route(I::Button{code:272,pressed:true}));
        assert!(s.route(I::Button{code:272,pressed:false}));
    };
    click(&mut s,1);assert!(s.maximized());assert!(!s.fullscreen());
    s.pump()?;s.presented()?;
    click(&mut s,1);assert!(!s.maximized());
    s.pump()?;s.presented()?;
    click(&mut s,0);s.pump()?;s.presented()?;assert!(s.decorations().is_empty());
    for (code,pressed) in [(56,true),(15,true),(15,false),(56,false)]{assert!(s.route(I::Key{code,pressed}));}
    s.pump()?;s.presented()?;assert_eq!(s.decorations().len(),1);
    click(&mut s,2);
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(4);
    while !deco_test.path.join("closed.ok").exists()&&std::time::Instant::now()<deadline{if s.pump()?{s.presented()?;}std::thread::sleep(std::time::Duration::from_millis(10));}
    assert!(deco_test.path.join("closed.ok").exists(),"actual xdg close event");
    println!("GRAFITO_REAL_DECORATION_PASS maximize_restore=true minimize_restore=true close=true protocol=zxdg_decoration_v1");
    // Actual installed command-line helpers: no clipboard bytes from the user's session.
    use std::io::Write;
    use std::process::{Command,Stdio};
    let mut copy=Command::new("/usr/bin/wl-copy").args(["--foreground","--type","text/plain;charset=utf-8"])
        .env("XDG_RUNTIME_DIR",&deco_test.path).env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY")
        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    struct OwnChild(std::process::Child);
    impl Drop for OwnChild{fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
    let payload=b"Grafito clipboard 044";
    copy.stdin.take().ok_or("wl-copy stdin")?.write_all(payload)?;
    let mut copy=OwnChild(copy);
    for _ in 0..30{if s.pump()?{s.presented()?;}std::thread::sleep(std::time::Duration::from_millis(10));}
    assert!(copy.0.try_wait()?.is_none(),"wl-copy should serve selection");
    let mut paste=OwnChild(Command::new("/usr/bin/wl-paste").args(["--no-newline","--type","text/plain;charset=utf-8"])
        .env("XDG_RUNTIME_DIR",&deco_test.path).env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY")
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?);
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(4);
    while paste.0.try_wait()?.is_none()&&std::time::Instant::now()<deadline{if s.pump()?{s.presented()?;}std::thread::sleep(std::time::Duration::from_millis(10));}
    assert!(paste.0.try_wait()?.is_some_and(|e|e.success()),"wl-paste failed");
    use std::io::Read;
    let mut read=Vec::new();
    paste.0.stdout.take().ok_or("wl-paste stdout")?.take(256).read_to_end(&mut read)?;
    assert_eq!(read,payload,"clipboard round-trip exact");
    println!("GRAFITO_REAL_CLIPBOARD_PASS bytes={} scope=synthetic_text",payload.len());
    let mut settings=NativeFixture::new()?;
    let mut server=grafito_wayland_lab::native::NativeSession::new_with_mode(&settings.path,1920,1080,75000)?;
    settings.spawn("native-editor.py",&["settings"])?;
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(5);
    while server.surfaces==0&&std::time::Instant::now()<deadline{if server.pump()?{server.presented()?;}std::thread::sleep(std::time::Duration::from_millis(10));}
    assert_eq!(server.surfaces,1,"settings GTK failed: {}",std::fs::read_to_string(settings.path.join("client.log")).unwrap_or_default());
    let r=server.focused_rect().ok_or("settings placement missing")?;
    assert!(r.width()<=1030&&r.height()<=760&&r.x()>0&&r.y()>0,"settings must start centered, {r:?}");
    assert_eq!(server.dock_status()[6].count,1);
    if let Some(path)=std::env::var_os("GRAFITO_TEST_SETTINGS_PNG") {
        // Capture only the actual GTK client atlas in this private synthetic fixture.
        for _ in 0..15 {if server.pump()?{server.presented()?;}std::thread::sleep(std::time::Duration::from_millis(15));}
        let rect=server.focused_rect().ok_or("settings capture rectangle")?;
        let (x,y,w,h)=(rect.x() as usize,rect.y() as usize,rect.width() as usize,rect.height() as usize);
        assert!(x+w<=1920&&y+h<=1080&&w>0&&h>0);
        let mut pixels=Vec::with_capacity(w*h*4);
        for row in y..y+h {let start=(row*1920+x)*4;pixels.extend_from_slice(&server.atlas()[start..start+w*4]);}
        let mut out=std::fs::OpenOptions::new().create_new(true).write(true).open(path)?;
        crate::capture::png(&mut out,&pixels,w as u32,h as u32,false)?;
        out.sync_all()?;
        println!("GRAFITO_SETTINGS_ATLAS_PASS width={w} height={h} source=real_gtk_shm");
    }
    server.switch(1);assert!(server.activate_dock_app(6));assert_eq!(server.dock_status()[6].count,1);
    println!("GRAFITO_REAL_SETTINGS_PASS centered={}x{} at={},{} singleton_focus=true",r.width(),r.height(),r.x(),r.y());
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modifier_identity_and_export_features() {
        let m = vk::DrmFormatModifierPropertiesEXT {
            drm_format_modifier: 7,
            drm_format_modifier_plane_count: 1,
            drm_format_modifier_tiling_features: vk::FormatFeatureFlags::COLOR_ATTACHMENT
                | vk::FormatFeatureFlags::TRANSFER_DST,
        };
        let p = vk::ImageFormatProperties {
            max_extent: vk::Extent3D {
                width: 1920,
                height: 1080,
                depth: 1,
            },
            max_mip_levels: 1,
            max_array_layers: 1,
            sample_counts: vk::SampleCountFlags::TYPE_1,
            max_resource_size: 8294400,
        };
        let e = vk::ExternalMemoryProperties {
            external_memory_features: vk::ExternalMemoryFeatureFlags::EXPORTABLE,
            compatible_handle_types: DMA,
            export_from_imported_handle_types: DMA,
        };
        assert!(eligible((modifier_blob::XR24, 7), m, p, e, 1920, 1080));
        assert!(!eligible((modifier_blob::XR24, 8), m, p, e, 1920, 1080));
        assert!(!eligible((modifier_blob::XR24, 7), m, p, e, 3840, 2160));
        assert!(!eligible(
            (modifier_blob::XR24, 7),
            vk::DrmFormatModifierPropertiesEXT {
                drm_format_modifier_plane_count: 2,
                ..m
            },
            p,
            e,
            1920,
            1080
        ));
        assert!(!eligible(
            (modifier_blob::XR24, 7),
            m,
            p,
            vk::ExternalMemoryProperties::default(),
            1920,
            1080
        ));
    }
    #[test]
    fn layout_bounds() {
        assert_eq!(
            checked_layout(1920, 1080, 7680, 0, 8294400, 8294400).unwrap(),
            (7680, 0)
        );
        assert!(checked_layout(1920, 1080, 100, 0, 8294400, 8294400).is_err());
        assert!(checked_layout(1920, 1080, 7680, u64::MAX, 1, u64::MAX).is_err());
        assert!(checked_layout(1920, 1080, 7680, 0, 8294400, 1000).is_err());
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires actual GTK3 Wayland process"]
fn native_dock_real_task_lifecycle()->Res<()>{
    let mut test=NativeFixture::new()?;
    let mut s=grafito_wayland_lab::native::NativeSession::new(&test.path)?;
    assert!(!s.activate_dock_app(4));
    s.switch(0); // Explicit initial workspace; the live session defaults to workspace 3.
    test.spawn("dock_probe.py",&[])?;
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(6);
    while (s.surfaces==0||s.dock_status()[4].count==0)&&std::time::Instant::now()<deadline{
        if s.pump()?{s.presented()?;}std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(s.dock_status()[4].count,1,"actual GTK app identity");
    s.switch(2);assert_eq!(s.workspace(),2);assert!(!s.dock_status()[4].focused);
    assert!(s.activate_dock_app(4));assert_eq!(s.workspace(),0);assert!(s.dock_status()[4].focused);
    std::fs::write(test.path.join("minimize.ok"),b"")?;
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(5);
    while s.dock_status()[4].minimized==0&&std::time::Instant::now()<deadline{
        if s.pump()?{s.presented()?;}std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(s.dock_status()[4].minimized,1,"real xdg_toplevel minimize");
    assert!(s.activate_dock_app(4));assert_eq!(s.dock_status()[4].minimized,0);
    assert!(s.dock_status()[4].focused);assert_eq!(s.dock_status()[4].count,1);
    println!("GRAFITO_REAL_DOCK_PASS workspace=true minimize_restore=true duplicate=false");
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "requires actual GTK3 Wayland process"]
fn native_fullscreen_transient()->Res<()>{
    native_transient_case(false)?;
    native_transient_case(true)?;
    println!("GRAFITO_REAL_TRANSIENT_PASS fullscreen=true maximized=true child_centered=true unrelated_hidden=true restored=true");
    Ok(())
}
#[cfg(test)]
fn native_transient_case(maximized:bool)->Res<()>{
    let mut test=NativeFixture::new()?;
    let mut s=grafito_wayland_lab::native::NativeSession::new_with_mode(&test.path,1920,1080,75000)?;
    test.spawn("transient_probe.py",&[if maximized{"maximize"}else{"fullscreen"}])?;
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(6);
    let active=|s:&grafito_wayland_lab::native::NativeSession| if maximized{s.maximized()}else{s.fullscreen()};
    while (!active(&s)||s.surfaces!=1)&&std::time::Instant::now()<deadline{
        if s.pump()?{s.presented()?;}std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(active(&s));assert_eq!(s.surfaces,1);
    let parent=s.focused_rect().expect("parent placement");
    std::fs::write(test.path.join("open.ok"),b"")?;
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(6);
    while (s.surfaces!=2||s.workspace_status().1!=3)&&std::time::Instant::now()<deadline{
        if s.pump()?{s.presented()?;}std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(active(&s));assert_eq!(s.workspace_status().1,3);assert_eq!(s.surfaces,2);
    let child=s.focused_rect().expect("child placement");
    assert!(parent.contains(child)&&parent!=child);
    std::fs::write(test.path.join("close.ok"),b"")?;
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(6);
    while (s.workspace_status().1!=2||s.surfaces!=1)&&std::time::Instant::now()<deadline{
        if s.pump()?{s.presented()?;}std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(active(&s));assert_eq!(s.workspace_status().1,2);assert_eq!(s.surfaces,1);
    assert_eq!(s.focused_rect(),Some(parent));
    Ok(())
}

#[cfg(all(test,feature="xwayland"))]
#[test]
#[ignore = "requires actual rootless XWayland and Xlib client in isolated guest"]
fn native_xwayland_demand()->Res<()>{
    let mut fixture=NativeFixture::new()?;
    let mut server=grafito_wayland_lab::native::NativeSession::new_with_mode(&fixture.path,1280,720,75000)?;
    assert!(!server.xwayland_running());
    let wrapper=std::path::PathBuf::from(std::env::var_os("GRAFITO_X11_WRAPPER").ok_or("verified KMS wrapper missing")?);
    assert!(server.start_xwayland(Some(&wrapper))?);
    assert!(!server.start_xwayland(Some(&wrapper))?);
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(8);
    let (display,auth)=loop{
        if server.pump()?{server.presented()?;}
        if let Some(connection)=server.xwayland_connection(){break connection;}
        assert!(server.xwayland_running()&&std::time::Instant::now()<deadline,"XWM not ready");
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&auth)?.permissions().mode()&0o777,0o600);
    let old_cookie=std::fs::read(&auth)?;
    let root=std::path::PathBuf::from(std::env::var_os("GRAFITO_TEST_CLIENT_DIR").ok_or("fixture dir missing")?);
    let authlog=std::fs::File::create(fixture.path.join("xauth.log"))?;
    fixture.child=Some(std::process::Command::new("/usr/bin/python3")
        .arg(root.join("xauth_probe.py")).arg(&display).current_dir(&fixture.path)
        .env("XDG_RUNTIME_DIR",&fixture.path).env("XAUTHORITY",&auth)
        .env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY")
        .stdout(authlog.try_clone()?).stderr(authlog).spawn()?);
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(6);
    loop{
        if server.pump()?{server.presented()?;}
        if let Some(status)=fixture.child.as_mut().unwrap().try_wait()?{
            let evidence=std::fs::read_to_string(fixture.path.join("xauth.log"))?;
            assert!(status.success()&&evidence.contains("XAUTH_NO_COOKIE_DENIED")&&evidence.contains("XAUTH_WRONG_COOKIE_DENIED")&&evidence.contains("TCP_LISTENER_ABSENT"),"{evidence}");
            break;
        }
        assert!(std::time::Instant::now()<deadline,"Xauthority negative probe timeout");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    fixture.child=None;
    let log=std::fs::File::create(fixture.path.join("x11.log"))?;
    fixture.child=Some(std::process::Command::new("/usr/bin/python3")
        .arg(root.join("x11_probe.py")).current_dir(&fixture.path)
        .env("DISPLAY",&display).env("XAUTHORITY",&auth).env("XDG_RUNTIME_DIR",&fixture.path)
        .env_remove("WAYLAND_DISPLAY").stdout(log.try_clone()?).stderr(log).spawn()?);
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(8);
    let colored=loop{
        if server.pump()?{server.presented()?;}
        let green=server.atlas().chunks_exact(4).filter(|p|p[1]>150&&p[0]<160&&p[2]<160&&p[3]>0).count();
        if server.windows==1&&server.surfaces==1&&green>1000&&fixture.path.join("x11.ok").exists(){break green;}
        assert!(std::time::Instant::now()<deadline,"X11 render failed: windows={} surfaces={} pixels={} log={}",server.windows,server.surfaces,green,std::fs::read_to_string(fixture.path.join("x11.log")).unwrap_or_default());
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    std::fs::write(fixture.path.join("x11.close"),b"close")?;
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(5);
    loop{
        if server.pump()?{server.presented()?;}
        if let Some(status)=fixture.child.as_mut().unwrap().try_wait()?{
            assert!(status.success(),"Xlib fixture failed");
            if server.windows==0{break;}
        }
        assert!(std::time::Instant::now()<deadline,"X11 unmap failed");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    fixture.child=None;
    // Two real Xlib windows stand in for Steam and a game. A fullscreen
    // request must hide Steam even when it tries to raise itself, and the XWM
    // must acknowledge the state/geometry to the client.
    let log=std::fs::File::create(fixture.path.join("x11-fullscreen.log"))?;
    fixture.child=Some(std::process::Command::new("/usr/bin/python3")
        .arg(root.join("x11_fullscreen_probe.py")).current_dir(&fixture.path)
        .env("DISPLAY",&display).env("XAUTHORITY",&auth).env("XDG_RUNTIME_DIR",&fixture.path)
        .env_remove("WAYLAND_DISPLAY").stdout(log.try_clone()?).stderr(log).spawn()?);
    let fullscreen_dir=fixture.path.clone();
    let wait_stage=|server:&mut grafito_wayland_lab::native::NativeSession, marker:&str|->Res<()>{
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(9);
        while !fullscreen_dir.join(marker).exists(){
            if server.pump()?{server.presented()?;}
            assert!(std::time::Instant::now()<deadline,"X11 fullscreen stage {marker} timeout: {}",std::fs::read_to_string(fullscreen_dir.join("x11-fullscreen.log")).unwrap_or_default());
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        Ok(())
    };
    wait_stage(&mut server,"fullscreen-on.ok")?;
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(5);
    loop {
        if server.pump()?{server.presented()?;}
        let blue=server.atlas().chunks_exact(4).filter(|p|p[2]>150&&p[0]<120&&p[1]<120&&p[3]>0).count();
        if server.fullscreen()&&server.windows==2&&server.surfaces==1&&blue>500_000{break;}
        assert!(std::time::Instant::now()<deadline,"game not presented alone: surfaces={} windows={} blue={blue}",server.surfaces,server.windows);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    // Real installed file manager on a private synthetic directory while
    // the X11 game fixture has fullscreen/focus. No real user HOME or files.
    struct ExplorerChild(std::process::Child);
    impl Drop for ExplorerChild{fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
    let explorer_home=fixture.path.join("explorer-home");
    std::fs::create_dir(&explorer_home)?;
    std::fs::write(explorer_home.join("synthetic.txt"),b"fixture only")?;
    let elog=std::fs::File::create(fixture.path.join("explorer.log"))?;
    let mut explorer=ExplorerChild(std::process::Command::new("/usr/local/bin/ultra-archivos")
        .arg(&explorer_home).current_dir(&explorer_home).env("HOME",&explorer_home)
        .env("XDG_CONFIG_HOME",explorer_home.join(".config"))
        .env("XDG_CACHE_HOME",explorer_home.join(".cache"))
        .env("XDG_RUNTIME_DIR",&fixture.path).env("WAYLAND_DISPLAY","grafito-live")
        .env("GDK_BACKEND","wayland").env_remove("DISPLAY").env_remove("XAUTHORITY")
        .stdout(elog.try_clone()?).stderr(elog).spawn()?);
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(8);
    while server.windows<3{
        if server.pump()?{server.presented()?;}
        assert!(explorer.0.try_wait()?.is_none()&&std::time::Instant::now()<deadline,
            "Explorer failed to map with game fullscreen: {}",std::fs::read_to_string(fixture.path.join("explorer.log")).unwrap_or_default());
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(server.fullscreen()&&server.surfaces==1&&server.xwayland_running(),"opening Explorer disrupted fullscreen game");
    std::fs::write(fixture.path.join("fullscreen-off"),b"ok")?;
    wait_stage(&mut server,"fullscreen-off.ok")?;
    assert!(!server.fullscreen());
    // At 1280x720 the adaptive layout can group the third window;
    // activate the real Explorer dock target instead of requiring 3 tiles.
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(6);
    while server.dock_status()[2].count!=1{
        if server.pump()?{server.presented()?;}
        assert!(explorer.0.try_wait()?.is_none()&&std::time::Instant::now()<deadline,
            "Explorer not identified in dock: {}",std::fs::read_to_string(fixture.path.join("explorer.log")).unwrap_or_default());
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(server.activate_dock_app(2));
    while !(server.dock_status()[2].focused&&server.focused_rect().is_some()&&server.workspace_status().1==3&&server.surfaces>=2&&server.surfaces==server.workspace_status().2){
        if server.pump()?{server.presented()?;}
        assert!(explorer.0.try_wait()?.is_none()&&std::time::Instant::now()<deadline,
            "Explorer not presented after activation: windows={} surfaces={} workspace={:?} dock={:?} log={}",server.windows,server.surfaces,server.workspace_status(),server.dock_status()[2],
            std::fs::read_to_string(fixture.path.join("explorer.log")).unwrap_or_default());
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    drop(explorer);
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(5);
    while server.windows>2{
        if server.pump()?{server.presented()?;}
        assert!(std::time::Instant::now()<deadline,"Explorer did not unmap");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(server.windows,2);
    assert!(server.xwayland_running());
    println!("GRAFITO_EXPLORER_GAME_PASS fullscreen_preserved=true visible_after_release=true cleanup=true scope=isolated_real_explorer_x11_fixture");
    let home=server.workspace();
    let away=(home+1)%9;
    server.switch(away);
    std::fs::write(fixture.path.join("workspace-away"),b"ok")?;
    wait_stage(&mut server,"inactive.ok")?;
    assert_eq!(server.workspace(),away);
    assert!(!server.fullscreen());assert_eq!(server.surfaces,0);
    server.switch(home);
    assert_eq!(server.workspace(),home);
    assert!(server.focused_rect().is_some(),"return must restore the original visible workspace");
    std::fs::write(fixture.path.join("workspace-back"),b"ok")?;
    wait_stage(&mut server,"restored.ok")?;
    std::fs::write(fixture.path.join("fullscreen-probe-close"),b"ok")?;
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(8);
    loop {
        if server.pump()?{server.presented()?;}
        if let Some(status)=fixture.child.as_mut().unwrap().try_wait()? {
            assert!(status.success(),"X11 fullscreen probe failed: {}",std::fs::read_to_string(fixture.path.join("x11-fullscreen.log"))?);
            if server.windows==0{break;}
        }
        assert!(std::time::Instant::now()<deadline,"X11 fullscreen probe did not clean up");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(std::fs::read_to_string(fixture.path.join("x11-fullscreen.log"))?.contains("GRAFITO_X11_FULLSCREEN_CLIENT_PASS"));
    fixture.child=None;
    println!("GRAFITO_NATIVE_X11_FULLSCREEN_PASS game_visible=true steam_hidden=true inactive_workspace=true focus_restored=true");
    server.stop_xwayland();
    assert!(!server.xwayland_running());assert!(!auth.exists());
    assert!(!std::path::Path::new("/tmp/.X11-unix/X90").exists());
    assert!(!std::path::Path::new("/tmp/.X90-lock").exists());
    assert!(server.start_xwayland(Some(&wrapper))?);
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(8);
    let auth2=loop{
        if server.pump()?{server.presented()?;}
        if let Some((_,auth))=server.xwayland_connection(){break auth;}
        assert!(server.xwayland_running()&&std::time::Instant::now()<deadline,"second XWM not ready");
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert_ne!(old_cookie,std::fs::read(&auth2)?,"X11 authorization was reused");
    server.stop_xwayland();
    assert!(!auth2.exists()&&!std::path::Path::new("/tmp/.X11-unix/X90").exists()&&!std::path::Path::new("/tmp/.X90-lock").exists());
    fixture.spawn("native-editor.py",&[])?;
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(8);
    while server.surfaces==0&&std::time::Instant::now()<deadline{if server.pump()?{server.presented()?;}std::thread::sleep(std::time::Duration::from_millis(10));}
    assert_eq!(server.windows,1);assert_eq!(server.surfaces,1);
    println!("GRAFITO_NATIVE_X11_DEMAND_PASS pixels={colored} authenticated=true wrong_cookie_denied=true tcp_absent=true x_unmap=true cleanup=true restart=true wayland_survives=true scope=software");
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore="requires a real local Wayland socket and Python3 wire client"]
fn native_relative_pointer_roundtrip()->Res<()>{
    use ultra_compositor_core::input::InputEvent as I;
    for mode in ["lock","confine"] {
        let mut fixture=NativeFixture::new()?;
        let mut server=grafito_wayland_lab::native::NativeSession::new(&fixture.path)?;
        server.switch(0);
        fixture.spawn("relative_probe.py",&[mode])?;
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(5);
        while server.surfaces==0&&std::time::Instant::now()<deadline{
            if server.pump()?{server.presented()?;}std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(server.surfaces,1,"{}",std::fs::read_to_string(fixture.path.join("client.log")).unwrap_or_default());
        let r=server.focused_rect().ok_or("relative test missing focused rect")?;
        let pos=(r.x() as i32+40,r.y() as i32+40);
        assert!(server.route(I::Move{x:pos.0,y:pos.1}));
        assert!(server.route(I::Button{code:272,pressed:true}));
        assert!(server.route(I::Button{code:272,pressed:false}));
        let wait=|s:&mut grafito_wayland_lab::native::NativeSession,name:&str|->Res<()>{
            let deadline=std::time::Instant::now()+std::time::Duration::from_secs(5);
            while !fixture.path.join(name).is_file()&&std::time::Instant::now()<deadline{
                if s.pump()?{s.presented()?;}std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(fixture.path.join(name).is_file(),"{}: {}",name,std::fs::read_to_string(fixture.path.join("client.log")).unwrap_or_default());Ok(())
        };
        wait(&mut server,"capture.ok")?;
        assert!(server.pointer_constrained());
        if mode=="lock"{assert!(matches!(server.cursor_frame(),grafito_wayland_lab::native::CursorFrame::Hidden));}
        assert!(server.route_relative((4096,-7),(6144,-10),150));
        assert_eq!(server.pointer_position(),pos,"absolute cursor must be frozen");
        wait(&mut server,"relative.ok")?;
        server.switch(1);
        wait(&mut server,"released.ok")?;
        assert!(!server.pointer_constrained(),"workspace focus loss must release");
        server.switch(0);
        assert!(server.route_relative((12,0),(18,0),150));
        assert_eq!(server.pointer_position(),(pos.0+18,pos.1));
        wait(&mut server,"absolute.ok")?;
        println!("GRAFITO_RELATIVE_POINTER_PASS mode={mode} raw_before_clamp=true focus_release=true");
    }
    Ok(())
}

#[cfg(all(test,feature="xwayland"))]
#[test]
#[ignore="requires actual rootless XWayland, Xlib and installed wl-clipboard on private guest socket"]
fn native_xwayland_clipboard_roundtrip()->Res<()>{
    use std::io::{Read,Write};
    use std::process::{Child,Command,Stdio};
    use std::time::{Duration,Instant};
    use ultra_compositor_core::input::InputEvent as I;
    struct Owned(Child);
    impl Drop for Owned{fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
    let mut fixture=NativeFixture::new()?;
    let dir=fixture.path.clone();
    let mut server=grafito_wayland_lab::native::NativeSession::new_with_mode(&dir,1280,720,75000)?;
    server.switch(0);
    let cycle=|s:&mut grafito_wayland_lab::native::NativeSession|->Res<()>{
        if s.pump()?{s.presented()?;}std::thread::sleep(Duration::from_millis(10));Ok(())
    };
    let wait_marker=|s:&mut grafito_wayland_lab::native::NativeSession,name:&str|->Res<()>{
        let deadline=Instant::now()+Duration::from_secs(6);
        while !dir.join(name).exists(){
            cycle(s)?;assert!(Instant::now()<deadline,"clipboard marker {name}: {}",std::fs::read_to_string(dir.join("xclip.log")).unwrap_or_default());
        } Ok(())
    };
    let copy=|s:&mut grafito_wayland_lab::native::NativeSession,payload:&[u8]|->Res<Owned>{
        let mut child=Owned(Command::new("/usr/bin/wl-copy").args(["--foreground","--type","text/plain;charset=utf-8"])
            .env("XDG_RUNTIME_DIR",&dir).env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY")
            .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?);
        child.0.stdin.take().ok_or("copy stdin")?.write_all(payload)?;
        for _ in 0..30{cycle(s)?;}
        assert!(child.0.try_wait()?.is_none(),"clipboard owner exited before transfer");
        Ok(child)
    };
    let paste=|s:&mut grafito_wayland_lab::native::NativeSession,expected:Option<&[u8]>|->Res<()>{
        let mut child=Owned(Command::new("/usr/bin/wl-paste").args(["--no-newline","--type","text/plain;charset=utf-8"])
            .env("XDG_RUNTIME_DIR",&dir).env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY")
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?);
        let deadline=Instant::now()+Duration::from_secs(6);
        let status=loop{cycle(s)?;if let Some(code)=child.0.try_wait()?{break code;}assert!(Instant::now()<deadline,"clipboard paste timeout");};
        let mut bytes=Vec::new();child.0.stdout.take().ok_or("paste stdout")?.take(4096).read_to_end(&mut bytes)?;
        if let Some(expected)=expected{assert!(status.success(),"paste failed");assert_eq!(bytes,expected,"synthetic clipboard mismatch");}
        else{assert!(!status.success()&&bytes.is_empty(),"stale X selection survived its owner");}
        Ok(())
    };
    let first="Grafito Wayland caf\u{e9} \u{1f642}\n".as_bytes();
    let xtext="Grafito X11 pi\u{f1}a \u{1f31f}\n".as_bytes();
    let last=b"Grafito native selection survives XWayland teardown";
    let _native=copy(&mut server,first)?;
    paste(&mut server,Some(first))?;
    let wrapper=std::path::PathBuf::from(std::env::var_os("GRAFITO_X11_WRAPPER").ok_or("private X11 wrapper missing")?);
    assert!(server.start_xwayland(Some(&wrapper))?);
    let deadline=Instant::now()+Duration::from_secs(8);
    let (display,auth)=loop{cycle(&mut server)?;if let Some(connection)=server.xwayland_connection(){break connection;}assert!(Instant::now()<deadline,"X clipboard XWM timeout");};
    let root=std::path::PathBuf::from(std::env::var_os("GRAFITO_TEST_CLIENT_DIR").ok_or("fixture dir missing")?);
    let log=std::fs::File::create(dir.join("xclip.log"))?;
    fixture.child=Some(Command::new("/usr/bin/python3").arg(root.join("x11_clipboard_probe.py")).current_dir(&dir)
        .env("DISPLAY",display).env("XAUTHORITY",auth).env("XDG_RUNTIME_DIR",&dir).env_remove("WAYLAND_DISPLAY")
        .stdout(log.try_clone()?).stderr(log).spawn()?);
    wait_marker(&mut server,"xclip-started.ok")?;
    let deadline=Instant::now()+Duration::from_secs(6);
    while server.surfaces!=1||server.focused_rect().is_none(){cycle(&mut server)?;assert!(Instant::now()<deadline,"X clipboard surface not mapped");}
    let focus=|s:&mut grafito_wayland_lab::native::NativeSession|->Res<()>{
        let r=s.focused_rect().ok_or("no visible X clipboard surface")?;
        assert!(s.route(I::Move{x:(r.x()+r.width()/2) as i32,y:(r.y()+r.height()/2) as i32}));
        assert!(s.route(I::Button{code:272,pressed:true}));assert!(s.route(I::Button{code:272,pressed:false}));
        for _ in 0..10{cycle(s)?;}Ok(())
    };
    focus(&mut server)?;
    std::fs::write(dir.join("xclip-read"),b"")?;wait_marker(&mut server,"xclip-read.ok")?;
    server.switch(1);for _ in 0..10{cycle(&mut server)?;}assert_eq!(server.surfaces,0);
    std::fs::write(dir.join("xclip-deny"),b"")?;wait_marker(&mut server,"xclip-deny.ok")?;
    paste(&mut server,Some(first))?;
    server.switch(0);for _ in 0..10{cycle(&mut server)?;}focus(&mut server)?;
    std::fs::write(dir.join("xclip-read2"),b"")?;wait_marker(&mut server,"xclip-read2.ok")?;
    std::fs::write(dir.join("xclip-own"),b"")?;wait_marker(&mut server,"xclip-own.ok")?;
    // Give XFixes + TARGETS reply a complete dispatch cycle before leaving focus.
    for _ in 0..40{cycle(&mut server)?;}
    server.switch(1);for _ in 0..10{cycle(&mut server)?;}
    paste(&mut server,Some(xtext))?;paste(&mut server,Some(xtext))?;
    std::fs::write(dir.join("xclip-exit"),b"")?;
    let deadline=Instant::now()+Duration::from_secs(6);
    loop{cycle(&mut server)?;if let Some(status)=fixture.child.as_mut().unwrap().try_wait()?{assert!(status.success());break;}assert!(Instant::now()<deadline,"X clipboard client exit timeout");}
    fixture.child=None;
    for _ in 0..30{cycle(&mut server)?;}
    paste(&mut server,None)?;
    let _survivor=copy(&mut server,last)?;
    paste(&mut server,Some(last))?;
    server.stop_xwayland();paste(&mut server,Some(last))?;
    assert!(server.start_xwayland(Some(&wrapper))?);
    let deadline=Instant::now()+Duration::from_secs(8);
    while server.xwayland_connection().is_none(){cycle(&mut server)?;assert!(Instant::now()<deadline,"X clipboard restart timeout");}
    paste(&mut server,Some(last))?;server.stop_xwayland();paste(&mut server,Some(last))?;
    println!("GRAFITO_X11_CLIPBOARD_PASS two_way_utf8=true background_denied=true owner_clear=true native_survives_restart=true scope=synthetic");
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore="requires private native Wayland socket and installed real wl-clipboard tools"]
fn native_screenshot_clipboard_replaces_previous_image()->Res<()>{
    use std::io::{Read,Write};
    use std::process::{Child,Command,Stdio};
    use std::time::{Duration,Instant};
    use std::os::unix::fs::OpenOptionsExt;
    struct Owned(Child);
    impl Drop for Owned{fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
    let fixture=NativeFixture::new()?;let dir=fixture.path.clone();
    let mut server=grafito_wayland_lab::native::NativeSession::new_with_mode(&dir,1280,720,75000)?;
    let cycle=|s:&mut grafito_wayland_lab::native::NativeSession|->Res<()>{if s.pump()?{s.presented()?;}std::thread::sleep(Duration::from_millis(5));Ok(())};
    let paste=|s:&mut grafito_wayland_lab::native::NativeSession,mime:&str,expected:&[u8]|->Res<()>{
        let mut child=Owned(Command::new("/usr/bin/wl-paste").args(["--no-newline","--type",mime])
            .env("XDG_RUNTIME_DIR",&dir).env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY")
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?);
        let deadline=Instant::now()+Duration::from_secs(6);
        let status=loop{cycle(s)?;if let Some(code)=child.0.try_wait()?{break code;}assert!(Instant::now()<deadline,"screenshot paste timeout");};
        let mut actual=Vec::new();child.0.stdout.take().ok_or("paste stdout")?.take(1024*1024).read_to_end(&mut actual)?;
        assert!(status.success());assert_eq!(actual,expected,"clipboard returned an old image or wrong MIME");Ok(())
    };
    let image=|seed:u8|->Res<Vec<u8>>{
        let mut bytes=Vec::new();crate::capture::png(&mut bytes,&[seed,100,200,255,seed,2,3,255],2,1,false)?;Ok(bytes)
    };
    let old=image(1)?;let first=image(20)?;let second=image(220)?;
    assert!(old!=first&&first!=second&&old!=second);
    let copy=|s:&mut grafito_wayland_lab::native::NativeSession,mime:&str,bytes:&[u8]|->Res<Owned>{
        let mut child=Owned(Command::new("/usr/bin/wl-copy").args(["--foreground","--type",mime])
            .env("XDG_RUNTIME_DIR",&dir).env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY")
            .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?);
        child.0.stdin.take().ok_or("copy stdin")?.write_all(bytes)?;
        for _ in 0..40{cycle(s)?;}assert!(child.0.try_wait()?.is_none());Ok(child)
    };
    let _previous=copy(&mut server,"image/png",&old)?;
    paste(&mut server,"image/png",&old)?;
    for (name,bytes) in [("first.png",first.as_slice()),("second.png",second.as_slice())]{
        // Use the exact same screenshot file-handle handoff as Capture::save.
        let path=dir.join(name);let mut file=std::fs::OpenOptions::new().mode(0o600).create_new(true).read(true).write(true).open(&path)?;
        file.write_all(bytes)?;file.flush()?;server.screenshot_to_clipboard(file)?;
        // No race waiting on another wl-copy owner: the new offer is already current.
        paste(&mut server,"image/png",bytes)?;paste(&mut server,"image/png",bytes)?;
        // File deletion must not silently select the previous image or break a retained offer.
        std::fs::remove_file(path)?;paste(&mut server,"image/png",bytes)?;
    }
    let normal=b"Grafito application clipboard still works";
    let _text=copy(&mut server,"text/plain;charset=utf-8",normal)?;
    paste(&mut server,"text/plain;charset=utf-8",normal)?;
    println!("GRAFITO_SCREENSHOT_CLIPBOARD_PASS replaced_two_images=true exact_png=true repeated_paste=true file_unlinked=true app_copy_restored=true scope=private_wayland");
    Ok(())
}

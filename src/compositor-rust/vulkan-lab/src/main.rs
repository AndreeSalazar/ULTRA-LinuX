// SPDX-License-Identifier: GPL-2.0-only
//! Vulkan composition laboratory: explicit memory, queue and synchronization.
//! Diagnostic readback only; no window system, no DRM master, no KMS changes.
use ash::{vk, Entry};
use std::{ffi::CStr, io::Write, time::Instant};
mod desktop_scene;
mod vertex_map;
mod host_window;
mod interop;
mod motion;
mod options;
mod presentation;
mod shell_state;
mod stream;
type Res<T> = Result<T, Box<dyn std::error::Error>>;
const W: u32 = 1280;
const H: u32 = 720;
const BYTES: u64 = W as u64 * H as u64 * 4;
struct Instance {
    _entry: Entry,
    instance: ash::Instance,
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe { self.instance.destroy_instance(None) }
    }
}
struct Lab {
    dev: ash::Device,
    image: vk::Image,
    image_mem: vk::DeviceMemory,
    view: vk::ImageView,
    buffer: vk::Buffer,
    buffer_mem: vk::DeviceMemory,
    pass: vk::RenderPass,
    fb: vk::Framebuffer,
    pool: vk::CommandPool,
    fence: vk::Fence,
    vertices: vk::Buffer,
    vertices_mem: vk::DeviceMemory,
    upload: Option<vertex_map::VertexMap>,
    pipeline: vk::Pipeline,
    pipeline_layout: vk::PipelineLayout,
}
impl Lab {
    fn new(dev: ash::Device) -> Self {
        Self {
            dev,
            image: vk::Image::null(),
            image_mem: vk::DeviceMemory::null(),
            view: vk::ImageView::null(),
            buffer: vk::Buffer::null(),
            buffer_mem: vk::DeviceMemory::null(),
            pass: vk::RenderPass::null(),
            fb: vk::Framebuffer::null(),
            pool: vk::CommandPool::null(),
            fence: vk::Fence::null(),
            vertices: vk::Buffer::null(),
            vertices_mem: vk::DeviceMemory::null(),
            upload: None,
            pipeline: vk::Pipeline::null(),
            pipeline_layout: vk::PipelineLayout::null(),
        }
    }
}
impl Drop for Lab {
    fn drop(&mut self) {
        // One dedicated queue, no concurrent callers; release in dependency order.
        unsafe {
            let _ = self.dev.device_wait_idle();
            self.dev.destroy_fence(self.fence, None);
            self.dev.destroy_command_pool(self.pool, None);
            self.dev.destroy_pipeline(self.pipeline, None);
            self.dev.destroy_pipeline_layout(self.pipeline_layout, None);
            if let Some(map) = self.upload.take() { map.close(&self.dev); }
            self.dev.destroy_buffer(self.vertices, None);
            self.dev.free_memory(self.vertices_mem, None);
            self.dev.destroy_framebuffer(self.fb, None);
            self.dev.destroy_render_pass(self.pass, None);
            self.dev.destroy_image_view(self.view, None);
            self.dev.destroy_image(self.image, None);
            self.dev.free_memory(self.image_mem, None);
            self.dev.destroy_buffer(self.buffer, None);
            self.dev.free_memory(self.buffer_mem, None);
            self.dev.destroy_device(None);
        }
    }
}
fn mem_type(
    p: &vk::PhysicalDeviceMemoryProperties,
    bits: u32,
    flags: vk::MemoryPropertyFlags,
) -> Res<u32> {
    (0..p.memory_type_count)
        .find(|i| {
            bits & (1 << i) != 0 && p.memory_types[*i as usize].property_flags.contains(flags)
        })
        .ok_or("no matching memory type".into())
}
const MAX_VERTICES: usize = 300_000;
// Caller waits for the previous fence before reading/writing this allocation.
// Capacity grows geometrically and is never recreated for a smaller frame.
unsafe fn upload_vertices(
    l: &mut Lab,
    memory: &vk::PhysicalDeviceMemoryProperties,
    scene: &desktop_scene::Scene,
    capacity: &mut usize,
) -> Res<bool> {
    let n = scene.vertices.len();
    if n == 0 || n > MAX_VERTICES {
        return Err("scene exceeds vertex budget".into());
    }
    let stride = std::mem::size_of::<desktop_scene::Vertex>() as u64;
    let grew = n > *capacity;
    if grew {
        if let Some(map) = l.upload.take() { map.close(&l.dev); }
        l.dev.destroy_buffer(l.vertices, None);
        l.vertices = vk::Buffer::null();
        l.dev.free_memory(l.vertices_mem, None);
        l.vertices_mem = vk::DeviceMemory::null();
        *capacity = n.next_power_of_two().min(MAX_VERTICES);
        l.vertices = l.dev.create_buffer(
            &vk::BufferCreateInfo::default()
                .size(*capacity as u64 * stride)
                .usage(vk::BufferUsageFlags::VERTEX_BUFFER)
                .sharing_mode(vk::SharingMode::EXCLUSIVE),
            None,
        )?;
        let req = l.dev.get_buffer_memory_requirements(l.vertices);
        l.vertices_mem = l.dev.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(mem_type(
                    memory,
                    req.memory_type_bits,
                    vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                )?),
            None,
        )?;
        l.dev.bind_buffer_memory(l.vertices, l.vertices_mem, 0)?;
        l.upload = Some(vertex_map::VertexMap::open(&l.dev, l.vertices_mem, *capacity)?);
    }
    l.upload.as_mut().ok_or("missing vertex mapping")?.write(&l.dev, &scene.vertices, 0)?;
    Ok(grew)
}
fn pixel_counts(p: &[u8]) -> Res<[usize; 3]> {
    if p.len() != BYTES as usize {
        return Err("invalid readback length".into());
    }
    let mut n = [0; 3];
    for y in 0..H {
        for x in 0..W {
            let expected = if x >= 60 && x < 260 && y >= 60 && y < 220 {
                n[0] += 1;
                [0x33, 0xcc, 0xff, 0xff]
            } else if x >= 700 && x < 900 && y >= 60 && y < 220 {
                n[1] += 1;
                [0xc7, 0x7d, 0xff, 0xff]
            } else {
                n[2] += 1;
                [0x16, 0x1b, 0x21, 0xff]
            };
            let i = ((y * W + x) * 4) as usize;
            if p[i..i + 4] != expected {
                return Err(format!(
                    "pixel mismatch x={x} y={y} got={:?} expected={expected:?}",
                    &p[i..i + 4]
                )
                .into());
            }
        }
    }
    Ok(n)
}
fn color(r: u8, g: u8, b: u8) -> vk::ClearValue {
    vk::ClearValue {
        color: vk::ClearColorValue {
            float32: [r as f32 / 255., g as f32 / 255., b as f32 / 255., 1.],
        },
    }
}
fn rect(x: i32, y: i32, w: u32, h: u32) -> vk::Rect2D {
    vk::Rect2D {
        offset: vk::Offset2D { x, y },
        extent: vk::Extent2D {
            width: w,
            height: h,
        },
    }
}
fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = options::parse(&args)?;
    if opts.mode == options::Mode::Help {
        println!("{}", options::HELP);
        return Ok(());
    }
    if opts.mode == options::Mode::Version {
        println!("Grafito Vulkan lab 0.32");
        return Ok(());
    }
    let mut previous_shell = None;
    let mut shell = if let options::Mode::Shell(theme) = opts.mode {
        let mut state = shell_state::Shell::default();
        state.glass = theme != options::Theme::Mate;
        state.prisma = theme == options::Theme::Prisma;
        for &event in &opts.events {
            let previous = state.clone();
            if state.dispatch(event) && !matches!(event, shell_state::Event::Move(..)) {
                previous_shell = Some(previous);
            }
        }
        println!("GRAFITO_SHELL_STATE workspace={} window={:?} panel={} volume={} muted={} brightness={} gaming={} reduced={} glass={} accent={} list={} section={} changes={} scope=LAB",state.active+1,state.window(),state.panel,state.volume,state.muted,state.brightness,state.gaming,state.reduced,state.effective_glass(),state.accent,state.list,state.section,state.changes);
        println!(
            "GRAFITO_CAPACITY open={} stacked={}",
            state.shown_count(),
            state.stacked_count()
        );
        println!(
            "GRAFITO_OVERVIEW open={} entries={:?}",
            state.window_menu,
            state.window_entries()
        );
        for (win, rect) in state.layout_view() {
            println!("GRAFITO_WINDOW {:?} rect={:?}", win.app, rect);
        }
        Some(state)
    } else {
        None
    };
    let mut track = motion::Track::default();
    let mut frame = opts.motion_ms.and_then(|ms| {
        let reduced = opts.reduced_motion || shell.as_ref().is_some_and(|s| s.reduced || s.gaming);
        track.start(reduced);
        track.tick(ms)
    });
    let glass = shell.as_ref().map_or(
        matches!(opts.mode, options::Mode::Desktop(options::Theme::Cristal)),
        |s| s.effective_glass(),
    );
    let desktop = matches!(
        opts.mode,
        options::Mode::Desktop(_) | options::Mode::Shell(_)
    );
    let smoke = desktop || opts.mode == options::Mode::Smoke;
    let require = opts.require_gpu;
    let mut window = if opts.present_frames.is_some() {
        Some(host_window::Window::open()?)
    } else {
        None
    };
    // SAFETY: dynamically load Vulkan loader, owned instance/device and
    // resources, one queue, bounded sizes, no untrusted SPIR-V or input code.
    unsafe {
        let entry = Entry::load()?;
        let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_1);
        let instance_extensions = if window.is_some() {
            vec![
                ash::khr::surface::NAME.as_ptr(),
                ash::khr::wayland_surface::NAME.as_ptr(),
            ]
        } else {
            Vec::new()
        };
        let instance = entry.create_instance(
            &vk::InstanceCreateInfo::default()
                .application_info(&app)
                .enabled_extension_names(&instance_extensions),
            None,
        )?;
        let owner = Instance {
            _entry: entry,
            instance,
        };
        let inst = &owner.instance;
        let surface = window
            .as_ref()
            .map(|w| presentation::Surface::new(&owner._entry, inst, w))
            .transpose()?;
        let mut choices = Vec::new();
        for p in inst.enumerate_physical_devices()? {
            let prop = inst.get_physical_device_properties(p);
            let name = CStr::from_ptr(prop.device_name.as_ptr())
                .to_string_lossy()
                .into_owned();
            let ext = inst.enumerate_device_extension_properties(p)?;
            let has = |s: &CStr| {
                ext.iter()
                    .any(|e| CStr::from_ptr(e.extension_name.as_ptr()) == s)
            };
            let hardware = matches!(
                prop.device_type,
                vk::PhysicalDeviceType::DISCRETE_GPU | vk::PhysicalDeviceType::INTEGRATED_GPU
            );
            println!(
                "VULKAN_DEVICE {name} type={:?} vendor=0x{:04x} device=0x{:04x} api={}.{}.{}",
                prop.device_type,
                prop.vendor_id,
                prop.device_id,
                vk::api_version_major(prop.api_version),
                vk::api_version_minor(prop.api_version),
                vk::api_version_patch(prop.api_version)
            );
            println!("VULKAN_INTEROP dma_buf={} drm_modifier={} memory_fd={} semaphore_fd={} drm_id={} pci_bus={}",
                has(ash::ext::external_memory_dma_buf::NAME),has(ash::ext::image_drm_format_modifier::NAME),has(ash::khr::external_memory_fd::NAME),
                has(ash::khr::external_semaphore_fd::NAME),has(ash::ext::physical_device_drm::NAME),has(ash::ext::pci_bus_info::NAME));
            if has(ash::ext::physical_device_drm::NAME) {
                let mut drm = vk::PhysicalDeviceDrmPropertiesEXT::default();
                let mut p2 = vk::PhysicalDeviceProperties2::default().push_next(&mut drm);
                inst.get_physical_device_properties2(p, &mut p2);
                println!(
                    "VULKAN_DRM render={} {}:{} primary={} {}:{}",
                    drm.has_render,
                    drm.render_major,
                    drm.render_minor,
                    drm.has_primary,
                    drm.primary_major,
                    drm.primary_minor
                );
            }
            if has(ash::ext::pci_bus_info::NAME) {
                let mut pci = vk::PhysicalDevicePCIBusInfoPropertiesEXT::default();
                let mut p2 = vk::PhysicalDeviceProperties2::default().push_next(&mut pci);
                inst.get_physical_device_properties2(p, &mut p2);
                println!(
                    "VULKAN_PCI {:04x}:{:02x}:{:02x}.{}",
                    pci.pci_domain, pci.pci_bus, pci.pci_device, pci.pci_function
                );
            }
            if (!require || hardware) && (surface.is_none() || has(ash::khr::swapchain::NAME)) {
                for (i, q) in inst
                    .get_physical_device_queue_family_properties(p)
                    .iter()
                    .enumerate()
                {
                    if q.queue_count == 0 || !q.queue_flags.contains(vk::QueueFlags::GRAPHICS) {
                        continue;
                    }
                    if let Some(s) = surface.as_ref() {
                        if !s.supports(p, i as u32)? {
                            continue;
                        }
                    }
                    choices.push((p, i as u32, name, hardware));
                    break;
                }
            }
        }
        if choices.len() != 1 {
            return Err(format!(
                "require one matching graphics device, found {}",
                choices.len()
            )
            .into());
        }
        let (physical, family, name, hardware) = choices.remove(0);
        if opts.mode == options::Mode::InteropProbe {
            return interop::probe(inst, physical, 1920, 1080);
        }
        if !smoke {
            println!("VULKAN_PROBE_PASS device={name} hardware={hardware}");
            return Ok(());
        }
        let t = Instant::now();
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.0])];
        let device_extensions = if surface.is_some() {
            vec![ash::khr::swapchain::NAME.as_ptr()]
        } else {
            Vec::new()
        };
        let dev = inst.create_device(
            physical,
            &vk::DeviceCreateInfo::default()
                .queue_create_infos(&queues)
                .enabled_extension_names(&device_extensions),
            None,
        )?;
        let mut l = Lab::new(dev);
        let queue = l.dev.get_device_queue(family, 0);
        let presenter = surface
            .as_ref()
            .map(|s| {
                presentation::Swapchain::new(
                    inst,
                    physical,
                    &l.dev,
                    s,
                    window.as_ref().unwrap().size(),
                )
            })
            .transpose()?;
        let format = vk::Format::R8G8B8A8_UNORM;
        let properties = inst.get_physical_device_format_properties(physical, format);
        if !properties.optimal_tiling_features.contains(
            vk::FormatFeatureFlags::COLOR_ATTACHMENT | vk::FormatFeatureFlags::TRANSFER_SRC,
        ) {
            return Err("required pixel format unsupported".into());
        }
        let memory = inst.get_physical_device_memory_properties(physical);
        let extent = vk::Extent3D {
            width: W,
            height: H,
            depth: 1,
        };
        l.image = l.dev.create_image(
            &vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(format)
                .extent(extent)
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC)
                .sharing_mode(vk::SharingMode::EXCLUSIVE)
                .initial_layout(vk::ImageLayout::UNDEFINED),
            None,
        )?;
        let req = l.dev.get_image_memory_requirements(l.image);
        l.image_mem = l.dev.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(mem_type(
                    &memory,
                    req.memory_type_bits,
                    vk::MemoryPropertyFlags::DEVICE_LOCAL,
                )?),
            None,
        )?;
        l.dev.bind_image_memory(l.image, l.image_mem, 0)?;
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        l.view = l.dev.create_image_view(
            &vk::ImageViewCreateInfo::default()
                .image(l.image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(format)
                .subresource_range(range),
            None,
        )?;
        if presenter.is_none() {
            l.buffer = l.dev.create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(BYTES)
                    .usage(vk::BufferUsageFlags::TRANSFER_DST)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE),
                None,
            )?;
            let req = l.dev.get_buffer_memory_requirements(l.buffer);
            let required =
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            let readback_type = mem_type(
                &memory,
                req.memory_type_bits,
                required | vk::MemoryPropertyFlags::HOST_CACHED,
            )
            .or_else(|_| mem_type(&memory, req.memory_type_bits, required))?;
            println!(
                "GRAFITO_READBACK_MEMORY index={readback_type} cached={}",
                memory.memory_types[readback_type as usize]
                    .property_flags
                    .contains(vk::MemoryPropertyFlags::HOST_CACHED)
            );
            l.buffer_mem = l.dev.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(req.size)
                    .memory_type_index(readback_type),
                None,
            )?;
            l.dev.bind_buffer_memory(l.buffer, l.buffer_mem, 0)?;
        }
        let attach = [vk::AttachmentDescription::default()
            .format(format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)];
        let refs = [vk::AttachmentReference::default()
            .attachment(0)
            .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
        let sub = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&refs)];
        let deps = [
            vk::SubpassDependency::default()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(vk::PipelineStageFlags::TOP_OF_PIPE)
                .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
                .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE),
            vk::SubpassDependency::default()
                .src_subpass(0)
                .dst_subpass(vk::SUBPASS_EXTERNAL)
                .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
                .dst_stage_mask(vk::PipelineStageFlags::TRANSFER)
                .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ),
        ];
        l.pass = l.dev.create_render_pass(
            &vk::RenderPassCreateInfo::default()
                .attachments(&attach)
                .subpasses(&sub)
                .dependencies(&deps),
            None,
        )?;
        l.fb = l.dev.create_framebuffer(
            &vk::FramebufferCreateInfo::default()
                .render_pass(l.pass)
                .attachments(&[l.view])
                .width(W)
                .height(H)
                .layers(1),
            None,
        )?;
        l.pool = l.dev.create_command_pool(
            &vk::CommandPoolCreateInfo::default().queue_family_index(family),
            None,
        )?;
        if desktop {
            // One vertex batch, no per-pixel CPU framebuffer. Shaders generated
            // from the checked-in WGSL by Naga at build time.
            let vs = ash::util::read_spv(&mut std::io::Cursor::new(include_bytes!(concat!(
                env!("OUT_DIR"),
                "/vs_main.spv"
            ))))?;
            let fs = ash::util::read_spv(&mut std::io::Cursor::new(include_bytes!(concat!(
                env!("OUT_DIR"),
                "/fs_main.spv"
            ))))?;
            let v = l
                .dev
                .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&vs), None)?;
            let f = match l
                .dev
                .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&fs), None)
            {
                Ok(f) => f,
                Err(e) => {
                    l.dev.destroy_shader_module(v, None);
                    return Err(e.into());
                }
            };
            let stages = [
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::VERTEX)
                    .module(v)
                    .name(c"vs_main"),
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::FRAGMENT)
                    .module(f)
                    .name(c"fs_main"),
            ];
            let bindings = [vk::VertexInputBindingDescription {
                binding: 0,
                stride: 28,
                input_rate: vk::VertexInputRate::VERTEX,
            }];
            let attributes = [
                vk::VertexInputAttributeDescription {
                    location: 0,
                    binding: 0,
                    format: vk::Format::R32G32_SFLOAT,
                    offset: 0,
                },
                vk::VertexInputAttributeDescription {
                    location: 1,
                    binding: 0,
                    format: vk::Format::R32G32B32A32_SFLOAT,
                    offset: 8,
                },
                vk::VertexInputAttributeDescription {
                    location: 2,
                    binding: 0,
                    format: vk::Format::R16G16_UNORM,
                    offset: 24,
                },
            ];
            let vertex = vk::PipelineVertexInputStateCreateInfo::default()
                .vertex_binding_descriptions(&bindings)
                .vertex_attribute_descriptions(&attributes);
            let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
                .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
            let viewports = [vk::Viewport {
                x: 0.,
                y: 0.,
                width: W as f32,
                height: H as f32,
                min_depth: 0.,
                max_depth: 1.,
            }];
            let scissors = [rect(0, 0, W, H)];
            let viewport = vk::PipelineViewportStateCreateInfo::default()
                .viewports(&viewports)
                .scissors(&scissors);
            let raster = vk::PipelineRasterizationStateCreateInfo::default()
                .polygon_mode(vk::PolygonMode::FILL)
                .line_width(1.)
                .cull_mode(vk::CullModeFlags::NONE);
            let ms = vk::PipelineMultisampleStateCreateInfo::default()
                .rasterization_samples(vk::SampleCountFlags::TYPE_1);
            let blend_attachments = [vk::PipelineColorBlendAttachmentState::default()
                .blend_enable(true)
                .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
                .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .color_blend_op(vk::BlendOp::ADD)
                .src_alpha_blend_factor(vk::BlendFactor::ONE)
                .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .alpha_blend_op(vk::BlendOp::ADD)
                .color_write_mask(vk::ColorComponentFlags::RGBA)];
            let blend =
                vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_attachments);
            let push = [vk::PushConstantRange::default()
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)
                .offset(0)
                .size(4)];
            l.pipeline_layout = l.dev.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&push),
                None,
            )?;
            let info = vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&vertex)
                .input_assembly_state(&assembly)
                .viewport_state(&viewport)
                .rasterization_state(&raster)
                .multisample_state(&ms)
                .color_blend_state(&blend)
                .layout(l.pipeline_layout)
                .render_pass(l.pass);
            let result = l
                .dev
                .create_graphics_pipelines(vk::PipelineCache::null(), &[info], None);
            l.dev.destroy_shader_module(v, None);
            l.dev.destroy_shader_module(f, None);
            l.pipeline = match result {
                Ok(p) => p[0],
                Err((p, e)) => {
                    for x in p {
                        l.dev.destroy_pipeline(x, None);
                    }
                    return Err(e.into());
                }
            };
        }
        let cmd = l.dev.allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::default()
                .command_pool(l.pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1),
        )?[0];
        l.fence = l.dev.create_fence(&vk::FenceCreateInfo::default(), None)?;
        let mut capacity = 0usize;
        let mut retained: Option<desktop_scene::Scene> = None;
        let mut ppm_rgb = Vec::with_capacity(if presenter.is_none() {
            W as usize * H as usize * 3
        } else {
            0
        });
        let mut readback = vec![
            0u8;
            if presenter.is_none() {
                BYTES as usize
            } else {
                0
            }
        ];
        let mut frame_id = 0usize;
        let mut reallocations = 0usize;
        let mut skipped = 0usize;
        let mut requests = 0usize;
        let mut live_track = motion::LiveTrack::default();
        let mut input = std::io::stdin().lock();
        let setup_ms = t.elapsed().as_secs_f64() * 1000.;
        if opts.stream {
            println!("GRAFITO_STREAM_READY setup_ms={setup_ms:.3}");
            std::io::stdout().flush()?;
        }
        loop {
            let frame_start = Instant::now();
            if frame_id > 0 {
                l.dev.reset_fences(&[l.fence])?;
                l.dev
                    .reset_command_pool(l.pool, vk::CommandPoolResetFlags::empty())?;
            }
            let vertex_count = if desktop {
                let clock = opts.clock.as_deref().unwrap_or("--:--");
                let scene = if let Some(state) = shell.as_ref() {
                    match retained.as_mut() {
                        Some(scene) => desktop_scene::render_shell_into(
                            scene,
                            state,
                            previous_shell.as_ref(),
                            frame,
                            clock,
                        ),
                        None => {
                            retained = Some(desktop_scene::build_shell_transition(
                                state,
                                previous_shell.as_ref(),
                                frame,
                                clock,
                            ))
                        }
                    }
                    retained.as_ref().unwrap()
                } else {
                    retained = Some(desktop_scene::build_frame(glass, frame));
                    retained.as_ref().unwrap()
                };
                println!("GRAFITO_GLYPHS {:?}", scene.glyph_stats);
                let n = scene.vertices.len() as u32;
                let bytes = n as usize * std::mem::size_of::<desktop_scene::Vertex>();
                if upload_vertices(&mut l, &memory, scene, &mut capacity)? {
                    reallocations += 1;
                }
                println!(
                    "VULKAN_DESKTOP_MESH vertices={n} bytes={bytes} glass={}",
                    shell.as_ref().map_or(glass, |s| s.effective_glass())
                );
                n
            } else {
                0
            };
            let scene_ms = frame_start.elapsed().as_secs_f64() * 1000.;
            let gpu_start = Instant::now();
            let filename = if opts.stream_pipe {
                "pipe".to_string()
            } else if opts.stream {
                format!("grafito-frame-{frame_id:04}.ppm")
            } else {
                "grafito-desktop.ppm".to_string()
            };
            let image_index = if let Some(p) = presenter.as_ref() {
                window
                    .as_mut()
                    .ok_or("missing Wayland window")?
                    .request_frame()?;
                Some(p.acquire()?)
            } else {
                None
            };
            l.dev.begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            let clear = [color(0x16, 0x1b, 0x21)];
            let begin = vk::RenderPassBeginInfo::default()
                .render_pass(l.pass)
                .framebuffer(l.fb)
                .render_area(rect(0, 0, W, H))
                .clear_values(&clear);
            l.dev
                .cmd_begin_render_pass(cmd, &begin, vk::SubpassContents::INLINE);
            if desktop {
                l.dev
                    .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, l.pipeline);
                l.dev.cmd_bind_vertex_buffers(cmd, 0, &[l.vertices], &[0]);
                let sheen = if shell.is_some() {
                    0.
                } else {
                    frame.map_or(0., |f| f.sheen)
                };
                l.dev.cmd_push_constants(
                    cmd,
                    l.pipeline_layout,
                    vk::ShaderStageFlags::FRAGMENT,
                    0,
                    &sheen.to_le_bytes(),
                );
                l.dev.cmd_draw(cmd, vertex_count, 1, 0, 0);
            } else {
                for (x, c) in [
                    (60, color(0x33, 0xcc, 0xff)),
                    (700, color(0xc7, 0x7d, 0xff)),
                ] {
                    l.dev.cmd_clear_attachments(
                        cmd,
                        &[vk::ClearAttachment::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .color_attachment(0)
                            .clear_value(c)],
                        &[vk::ClearRect::default()
                            .rect(rect(x, 60, 200, 160))
                            .base_array_layer(0)
                            .layer_count(1)],
                    );
                }
            }
            l.dev.cmd_end_render_pass(cmd);
            if let Some(p) = presenter.as_ref() {
                p.record(cmd, l.image, image_index.ok_or("missing swapchain image")?);
            } else {
                let copy = vk::BufferImageCopy::default()
                    .image_subresource(
                        vk::ImageSubresourceLayers::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .layer_count(1),
                    )
                    .image_extent(extent);
                l.dev.cmd_copy_image_to_buffer(
                    cmd,
                    l.image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    l.buffer,
                    &[copy],
                );
                let barrier = vk::BufferMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::HOST_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(l.buffer)
                    .size(BYTES);
                l.dev.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::HOST,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[barrier],
                    &[],
                );
            }
            l.dev.end_command_buffer(cmd)?;
            if let Some(p) = presenter.as_ref() {
                p.submit_present(
                    queue,
                    cmd,
                    l.fence,
                    image_index.ok_or("missing swapchain image")?,
                )?;
            } else {
                l.dev.queue_submit(
                    queue,
                    &[vk::SubmitInfo::default().command_buffers(&[cmd])],
                    l.fence,
                )?;
            }
            l.dev.wait_for_fences(&[l.fence], true, 5_000_000_000)?;
            let gpu_ms = gpu_start.elapsed().as_secs_f64() * 1000.;
            if let Some(n) = opts.present_frames {
                let win = window.as_mut().ok_or("missing Wayland window")?;
                win.wait_frame()?;
                println!("GRAFITO_WSI_FRAME id={frame_id} callback=true gpu_submit_wait_ms={gpu_ms:.3} total_ms={:.3} cpu_readback=0",frame_start.elapsed().as_secs_f64()*1000.);
                if frame_id + 1 >= n as usize {
                    win.hold(opts.present_hold_ms)?;
                    println!("GRAFITO_WSI_PRESENT_PASS frames={n} hardware={hardware} pipeline_creations=1 cpu_readback=0 scope=nested_wayland");
                    break;
                }
                let state = shell.as_mut().ok_or("WSI requires shell")?;
                state.dispatch(shell_state::Event::Workspace((state.active + 1) % 9));
                previous_shell = None;
                frame = None;
                frame_id += 1;
                continue;
            }
            let ptr = l
                .dev
                .map_memory(l.buffer_mem, 0, BYTES, vk::MemoryMapFlags::empty())?;
            // Bulk-copy possibly uncached mapped memory once before per-pixel conversion.
            std::ptr::copy_nonoverlapping(ptr.cast::<u8>(), readback.as_mut_ptr(), BYTES as usize);
            l.dev.unmap_memory(l.buffer_mem);
            let readback_ms = gpu_start.elapsed().as_secs_f64() * 1000. - gpu_ms;
            let pixels = &readback;
            let counts = if desktop {
                (|| -> Res<[usize; 3]> {
                    ppm_rgb.clear();
                    for px in pixels.chunks_exact(4) {
                        ppm_rgb.extend_from_slice(&px[..3]);
                    }
                    if !opts.stream_pipe {
                        let mut file = std::io::BufWriter::new(
                            std::fs::OpenOptions::new()
                                .write(true)
                                .create_new(true)
                                .open(&filename)?,
                        );
                        write!(file, "P6\n{W} {H}\n255\n")?;
                        file.write_all(&ppm_rgb)?;
                        file.flush()?;
                    }
                    println!(
                        "VULKAN_DESKTOP_CAPTURE {filename} pixels={} draw_calls=1",
                        W * H
                    );
                    Ok([0; 3])
                })()
            } else {
                pixel_counts(pixels)
            };
            let counts = counts?;
            if desktop {
                println!("VULKAN_DESKTOP_PASS device={name} hardware={hardware} pixels={} elapsed_ms={:.3} (setup+render+diagnostic readback, not FPS)",W*H,t.elapsed().as_secs_f64()*1000.)
            } else {
                println!("VULKAN_SMOKE_PASS device={name} hardware={hardware} pixels={counts:?} elapsed_ms={:.3} (setup+render+diagnostic readback, not FPS)",t.elapsed().as_secs_f64()*1000.)
            };
            if !opts.stream {
                break;
            }
            let animating = live_track.active();
            let motion_ms = live_track.elapsed();
            if opts.stream_pipe {
                let mut out = std::io::stdout().lock();
                writeln!(out,"GRAFITO_FRAME id={frame_id} path=pipe bytes={} render_ms={:.3} scene_ms={scene_ms:.3} gpu_ms={gpu_ms:.3} readback_ms={readback_ms:.3} capacity={capacity} reallocations={reallocations} animating={animating} motion_ms={motion_ms}",ppm_rgb.len(),frame_start.elapsed().as_secs_f64()*1000.)?;
                out.write_all(&ppm_rgb)?;
                out.flush()?;
            } else {
                println!("GRAFITO_FRAME id={frame_id} path={filename} render_ms={:.3} scene_ms={scene_ms:.3} gpu_ms={gpu_ms:.3} readback_ms={readback_ms:.3} capacity={capacity} reallocations={reallocations} animating={animating} motion_ms={motion_ms}",frame_start.elapsed().as_secs_f64()*1000.);
                std::io::stdout().flush()?;
            }
            let state = shell.as_mut().ok_or("stream requires shell")?;
            let mut changed = false;
            while requests < stream::MAX_EVENTS {
                requests += 1;
                match stream::read_request(&mut input)? {
                    stream::Request::Quit => break,
                    stream::Request::Invalid => println!("GRAFITO_STREAM_INVALID"),
                    req @ (stream::Request::Event(_) | stream::Request::Animate(_)) => {
                        let (ev, animate) = match req {
                            stream::Request::Animate(ev) => (ev, true),
                            stream::Request::Event(ev) => (ev, false),
                            _ => unreachable!(),
                        };
                        let old = state.clone();
                        if state.dispatch(ev) {
                            frame = if animate && !matches!(ev, shell_state::Event::Move(..)) {
                                live_track.start(&old, state)
                            } else {
                                live_track.cancel();
                                None
                            };
                            previous_shell = Some(old);
                            changed = true;
                            break;
                        }
                        skipped += 1;
                        println!("GRAFITO_STREAM_IDLE");
                    }
                    stream::Request::Tick(ms) => {
                        if let Some(next) = live_track.tick(ms) {
                            frame = next;
                            changed = true;
                            break;
                        }
                        skipped += 1;
                        println!("GRAFITO_STREAM_IDLE");
                    }
                }
                std::io::stdout().flush()?;
            }
            if !changed {
                println!("GRAFITO_STREAM_DONE frames={} skipped={skipped} pipeline_creations=1 reallocations={reallocations}",frame_id+1);
                break;
            }
            frame_id += 1;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pixel_mismatch_rejected() {
        assert!(pixel_counts(&[0; 4]).is_err());
        let a = vec![0; BYTES as usize];
        assert!(pixel_counts(&a).is_err());
    }
}

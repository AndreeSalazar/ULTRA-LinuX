// SPDX-License-Identifier: GPL-2.0-only
// Test-only namespace intentionally retained: QEMU uses exact test names.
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
        // Pointer lock hides the cursor. Changes of raw position must not
        // truncate, rebuild or map geometry on each subsequent game frame.
        {
            use grafito_wayland_lab::native::CursorFrame;
            let ui=gpu.ui.as_mut().unwrap();
            ui.set_cursor(CursorFrame::Hidden,(0,0));
            ui.update_for_frame(&shell,true)?;
            assert_eq!(ui.cursor_vertex_count(),0);
            let locked=ui.stats();
            for i in 1..=100 {
                shell.pointer=Some((i,i));
                ui.set_cursor(CursorFrame::Hidden,(i.into(),i.into()));
                ui.update_for_frame(&shell,true)?;
            }
            assert_eq!(ui.stats(),locked);
            ui.set_cursor(CursorFrame::default(),(643,363));
            ui.update_for_frame(&shell,true)?;
            assert!(ui.cursor_vertex_count()>0);
            println!("GRAFITO_LOCKED_CURSOR_PASS moves=100 updates=0 upload_bytes=0 restored=true");
        }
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
        let chrome_at=(10*1920+5)*4;
        assert_eq!(chrome,&first[chrome_at..chrome_at+4],"wallpaper must not cover the opaque panel");
        assert_eq!(chrome[3],255,"panel remains opaque");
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
fn native_games_recovers_on_its_workspace()->Res<()> {
    use ultra_compositor_core::dock::GAMES;
    let mut test=NativeFixture::new()?;
    let mut s=grafito_wayland_lab::native::NativeSession::new(&test.path)?;
    s.switch(0);
    test.spawn("native-editor.py",&["games"])?;
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(8);
    while s.dock_status()[GAMES].count==0 && std::time::Instant::now()<deadline {
        if s.pump()? { s.presented()?; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(s.dock_status()[GAMES].count,1);
    s.switch(2);
    assert!(s.activate_dock_app(GAMES));
    assert_eq!(s.workspace(),0);
    assert!(s.dock_status()[GAMES].focused);
    assert!(s.activate_dock_app(GAMES));
    assert_eq!(s.dock_status()[GAMES].count,1);
    println!("GRAFITO_GAMES_FOCUS_PASS workspace=0 count=1");
    Ok(())
}
#[test]
#[ignore="requires actual GTK3 Wayland process"]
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
        // The exact input path used by production pending fence/flip service.
        use std::{io::Write,os::fd::OwnedFd,fs::File};
        use ultra_compositor_core::frame_transaction::Output;
        if server.pump()?{server.presented()?;}
        let mut output=Output::new();let id=output.begin(1).map_err(|_|"input fixture begin")?;
        server.admit_frame(id)?;
        assert!(server.pending_input_allowed(),"fixture scene must be clean");
        let(mut writer,reader)=std::os::unix::net::UnixStream::pair()?;
        reader.set_nonblocking(true)?;
        let files=[File::from(OwnedFd::from(reader))];
        let mut live=crate::native_input::Live::new();live.persistent();live.capture_events();live.set_sensitivity(150);
        let mut write_packet=|x:i32,y:i32|->Res<()>{
            let mut raw:[libc::input_event;3]=unsafe{std::mem::zeroed()};
            raw[0].type_=2;raw[0].code=0;raw[0].value=x;
            raw[1].type_=2;raw[1].code=1;raw[1].value=y;
            writer.write_all(unsafe{std::slice::from_raw_parts(raw.as_ptr().cast::<u8>(),std::mem::size_of_val(&raw))})?;
            Ok(())
        };
        write_packet(4096,-7)?;
        live.poll_pending(&files,&mut server)?;
        assert_eq!(server.pointer_position(),pos,"absolute cursor must be frozen");
        // Relative client event MUST arrive before simulated confirmation. No
        // pump/presented calls in this wait; only pending input flush did work.
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(5);
        while !fixture.path.join("relative.ok").exists(){
            assert!(std::time::Instant::now()<deadline,"pending relative: {}",std::fs::read_to_string(fixture.path.join("client.log")).unwrap_or_default());
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        server.request_frame();
        assert!(!server.pending_input_allowed());
        write_packet(12,0)?;
        live.poll_pending(&files,&mut server)?;
        assert_eq!(server.pointer_position(),pos);
        output.gpu_ready(id).map_err(|_|"ready")?;output.queue(id).map_err(|_|"queue")?;
        output.presented(id,1).map_err(|_|"flip")?;server.complete_frame(id)?;
        server.switch(1);
        wait(&mut server,"released.ok")?;
        assert!(!server.pointer_constrained(),"workspace focus loss must release");
        server.switch(0);
        if server.pump()?{server.presented()?;}
        live.synchronize_wayland(&server);
        live.poll(&files,|input|{input.route_to_wayland(&mut server);Ok(true)})?;
        server.flush_input_events()?;
        assert_eq!(server.pointer_position(),(pos.0+18,pos.1));
        wait(&mut server,"absolute.ok")?;
        live.report_input();
        println!("GRAFITO_PENDING_INPUT_WIRE_PASS mode={mode} delivery_before_confirm=true dirty_scene_deferred=true relative_lock_preserved=true");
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

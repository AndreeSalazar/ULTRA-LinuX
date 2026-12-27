// SPDX-License-Identifier: GPL-2.0-only
//! Orquestador de sesion, salida y flujo de cuadros.
use super::{candidates,make_frame,record_submit,finish_frame,test_client_scanout,Instance,DeviceOwner,Import};
use crate::{Card,Props,Res,modifier_blob};
use ash::vk;
use drm::{control::{self,Device as _},Device as _,DriverCapability};
use std::{collections::BTreeSet,ffi::CStr,fs,path::Path};

// Never scan titles, lock XDG state, or sample /proc for an obscured dock.
// This helper has no role in deciding buffer readiness or client ownership.
fn refresh_desktop(
    input: &mut crate::native_input::Live,
    server: &grafito_wayland_lab::native::NativeSession,
    telemetry: &mut crate::telemetry::Sampler,
) -> bool {
    telemetry.poll();
    input.set_sensitivity(telemetry.sensitivity);
    let mut changed = false;
    if let Some((glass, accent)) = telemetry.appearance {
        changed = (input.shell.glass, input.shell.accent) != (glass, accent);
        input.shell.glass = glass;
        input.shell.accent = accent;
    }
    let (occupied, total, visible, minimized) = server.workspace_status();
    let real = crate::shell_state::RealStatus {
        occupied, windows: total as u8, visible: visible as u8, minimized: minimized as u8,
        cpu: telemetry.cpu_percent, ram_mib: telemetry.used_mib, dock: server.dock_status(),
    };
    changed |= input.shell.real_status != Some(real);
    input.shell.real_status = Some(real);
    changed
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
    live: Option<crate::seat::SeatInputs<'_>>,
    native_wayland: bool,
    persistent:bool,
) -> Res<()> {
    if persistent { println!("GRAFITO_SESSION version=0.57 renderer=vulkan"); }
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
    if let Some(seat_inputs) = live {
        let inputs=seat_inputs.files;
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
        input.set_monotonic_mask(seat_inputs.monotonic_mask);
        let mut dock_pending=[None::<std::time::Instant>;ultra_compositor_core::dock::SLOTS];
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
        // Only explicit diagnostic opt-in adds two timestamp commands per frame.
        let timer=if persistent&&super::frame_render::GpuTimer::requested(){
            match super::frame_render::GpuTimer::new(&owner.0,queues[q as usize].timestamp_valid_bits,props.limits.timestamp_period){
                Ok(t)=>{println!("GRAFITO_VULKAN_GPU_TIMESTAMPS enabled=true scope=compositor_only");Some(t)}
                Err(e)=>{eprintln!("GRAFITO_VULKAN_GPU_TIMESTAMPS_UNAVAILABLE {e}");None}
            }
        }else{None};
        let own_handles=[first.imported.handle,second.imported.handle];
        let mut preflight_attempts=0u32;let mut preflight_pass=0u32;
        let mut probed_fullscreen=false;
        let mut no_shm_frames=0u64;let mut atlas_uploads=0u64;let mut atlas_bytes=0u64;
        let mut fullscreen_frames=0u64;let mut dma_frames=0u64;
        let mut hidden_base_skips=0u64;
        let mut candidate_without_transaction=0u64;
        let mut redraw_wall=crate::direct_present::Timing::default();
        let mut fence_wall=crate::direct_present::Timing::default();
        let mut gpu_wall=crate::direct_present::Timing::default();let mut gpu_unavailable=0u64;
        let(mut fence_timeouts,mut fence_seat_services,mut fence_early_timeouts)=(0u64,0u64,0u64);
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
        let(mut gpu_pending_dispatches,mut kms_pending_dispatches)=(0u64,0u64);
        let mut gpu_pending_service=crate::direct_present::Timing::default();
        let mut kms_pending_service=crate::direct_present::Timing::default();
        let mut sound_started=false;
        let mut workspace_sound_pending=false;
        let mut pending_surface = false;
        let mut pending_dma=0usize; let mut dma_presented=0u64;let mut dma_deferred=0u64;
        let mut native_generations = 0u64;
        let mut saw_surface = false;
        // Reuse host-side draw storage only. No readiness survives an attempt.
        let mut clients=Vec::with_capacity(crate::dma_client::MAX_IMAGES);
        let mut desktop_hidden=false;
        let mut deferred_desktop_rounds=0u64;
        let mut transfers=crate::dma_client::Transfers::new();
        let mut scene_dirty = true;
        let mut screenshot_pending:Option<ultra_compositor_core::Rect>=None;
        let mut writer=crate::capture::Writer::default();
        let mut confirmed_capture:Option<crate::capture::Capture>=None;
        let mut capture_epoch=None;
        let mut capture_busy=0u64;
        let mut capture_copy_time=crate::direct_present::Timing::default();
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
            if persistent{crate::direct_present::PresentMode::persistent_preference()}else{crate::direct_present::PresentMode::Blocking},
            pump,
            &mut |phase,ownership| {
                use crate::direct_present::{Step,FramePhase};
                let front=match phase{
                    FramePhase::Prepare{front}=>front,
                    FramePhase::WaitingForFlip=>{
                        if let Some(s)=server.as_mut(){
                            workspace_sound_pending|=input.poll_pending(inputs,s)?;
                            let started=std::time::Instant::now();
                            if s.dispatch_pending_frame()?{kms_pending_dispatches=kms_pending_dispatches.saturating_add(1);kms_pending_service.record(started.elapsed());}
                        }
                        return Ok(Step::Observed);
                    }
                    FramePhase::Confirmed{tx}=>{
                        if let Some(s)=server.as_mut(){
                            s.complete_frame(tx)?;
                            if persistent&&!sound_started{
                                sound_started=true;
                                if let Some(a)=apps.as_mut(){a.sound(crate::native_app::DesktopSound::Ready);}
                            }
                            saw_surface|=pending_surface;
                            if pending_dma>0{
                                if dma_presented==0{println!("GRAFITO_CLIENT_DMA_PRESENT_PASS surfaces={pending_dma} readback=0");}
                                dma_presented+=pending_dma as u64;pending_dma=0;
                            }
                        }
                        // Only confirmed frames can reach the disk. The GPU fence has
                        // already retired, and Wayland callbacks have been completed.
                        if let Some(cap)=confirmed_capture.take() {
                            let started=std::time::Instant::now();
                            let saved=cap.snapshot().and_then(|pixels| Ok(writer.start(pixels)?));
                            capture_copy_time.record(started.elapsed());
                            if let Err(e)=saved { eprintln!("GRAFITO_SCREENSHOT_COPY_FAILED {e}"); }
                        }
                        return Ok(Step::Observed);
                    }
                };
                let dispatch_begin=std::time::Instant::now();
                if let Some(s) = server.as_mut() {
                    if s.pump()? {
                        scene_dirty = true;
                        native_generations += 1;
                    }
                }
                // Pump clients first: a newer copy takes priority over a late PNG.
                if let Some(result)=writer.poll() {
                    match result {
                        Ok(file)=>{
                            screenshot_files+=1;
                            println!("GRAFITO_SCREENSHOT_SAVED async=true");
                            if persistent { if let Some(a)=apps.as_mut(){a.sound(crate::native_app::DesktopSound::Captured);} }
                            if let Some(s)=server.as_mut() {
                                if capture_epoch==Some(s.clipboard_epoch()) {
                                    if let Err(e)=s.screenshot_to_clipboard(file){eprintln!("GRAFITO_SCREENSHOT_CLIPBOARD_FAILED {e}");}
                                } else { eprintln!("GRAFITO_SCREENSHOT_CLIPBOARD_SKIPPED newer_selection=true"); }
                            }
                        }
                        Err(e)=>eprintln!("GRAFITO_SCREENSHOT_SAVE_FAILED {e}"),
                    }
                }
                // The previous frame completed its GPU fence; do not retire imported textures
                // while either frame has unresolved GPU work; this also runs on the idle path.
                if let Some(d)=importer.as_ref(){d.borrow_mut().prune_completed(!first.gpu.submitted && !second.gpu.submitted);}
                let dispatch_elapsed=dispatch_begin.elapsed();
                let control_begin=std::time::Instant::now();
                if let Some(s)=server.as_ref(){input.synchronize_wayland(s);}
                let mut normal_routed=false;
                if !input.poll(inputs,|input|{
                    if let Some(s)=server.as_mut(){workspace_sound_pending|=input.route_to_wayland(s);normal_routed=true;}
                    Ok(true)
                })?{return Ok(Step::Stop);}
                let (flags,workspace)=apps.as_ref().map(|a|a.requests()).unwrap_or_default();
                let mut extras=input.take_extra()|apps.as_ref().map_or(0,|a|a.take_extra());
                if let Some(s) = server.as_mut() {
                    if normal_routed{s.flush_input_events()?;}
                    input.sync_leds(inputs,s.leds());
                    if workspace_sound_pending{
                        workspace_sound_pending=false;
                        if persistent&&!s.fullscreen(){if let Some(a)=apps.as_mut(){a.sound(crate::native_app::DesktopSound::Workspace);}}
                    }
                    if persistent {
                        let now=std::time::Instant::now();
                        // Dock, Super+J and launcher IPC share focus and launch admission.
                        let mut clicks=std::mem::take(&mut input.dock_clicked);
                        let games=crate::native_input::shortcut_map::extra_bit(0x65);
                        if extras & games != 0 {
                            clicks |= 1 << ultra_compositor_core::dock::GAMES;
                            extras &= !games;
                        }
                        for i in 0..ultra_compositor_core::dock::SLOTS{
                            if clicks&(1<<i)==0{continue;}
                            if s.activate_dock_app(i){
                                dock_pending[i]=None;input.shell.active=s.workspace();scene_dirty=true;
                            }else if dock_pending[i].is_none_or(|t|now.duration_since(t).as_secs()>=2){
                                dock_pending[i]=Some(now);
                                if i==ultra_compositor_core::dock::GAMES { extras |= games; }
                                else { input.launches|=ultra_compositor_core::dock::launch_flag(i); }
                            }
                        }
                    }
                    if s.surfaces > 0 {input.shell.panel = false;}
                    if persistent && !desktop_hidden {
                        scene_dirty |= refresh_desktop(&mut input,s,&mut telemetry);
                    }
                }
                if let Some(apps)=apps.as_mut(){
                    if let Some(n)=workspace{input.shell.active=n;if let Some(s)=server.as_mut(){
                        let changed=s.workspace()!=n;s.switch(n);
                        if persistent&&changed&&!s.fullscreen(){apps.sound(crate::native_app::DesktopSound::Workspace);}
                    }scene_dirty=true;}
                    let mut flags=std::mem::take(&mut input.launches)|flags;
                    if persistent&&flags&8!=0{
                        if let Some(s)=server.as_mut(){if s.activate_dock_app(6){
                            input.shell.active=s.workspace();scene_dirty=true;flags&=!8;
                        }}
                    }
                    if persistent&&flags&32768!=0{
                        if let Some(s)=server.as_mut(){if s.activate_quick_control(){
                            input.shell.active=s.workspace();scene_dirty=true;flags&=!32768;
                        }}
                    }
                    apps.update(flags);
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
                    if writer.busy() || screenshot_pending.is_some() {
                        capture_busy+=1;
                        eprintln!("GRAFITO_SCREENSHOT_UNAVAILABLE reason=busy");
                    }else if c.capture{
                        let full=ultra_compositor_core::Rect::new(0,0,w,h).ok();
                        let chosen=if capture_window{server.as_ref().and_then(|s|s.focused_rect()).and_then(|r|full.and_then(|f|ultra_compositor_core::shm_blit::intersect(r,f)))}else{full};
                        if let Some(rect)=chosen{
                            capture_epoch=server.as_ref().map(|s|s.clipboard_epoch());
                            screenshot_pending=Some(rect);
                            scene_dirty=true;
                        }
                        else{eprintln!("GRAFITO_SCREENSHOT_UNAVAILABLE reason=no_focused_window");}
                    }else{eprintln!("GRAFITO_SCREENSHOT_UNAVAILABLE reason=transfer_src");}
                }
                scene_dirty |= input.take_dirty();
                let control_elapsed=control_begin.elapsed();
                if !scene_dirty {
                    if persistent{
                        if let Some(s)=server.as_ref(){
                            let wait_begin=std::time::Instant::now();
                            // Wake on launcher actions even when the desktop is still.
                            // The next Prepare consumes at most eight datagrams.
                            let action = apps.as_ref().and_then(|a| a.action_fd());
                            s.wait_for_dma_activity(inputs, action.into_iter())?;
                            event_wait_wall.record(wait_begin.elapsed());
                            return Ok(Step::AlreadyWaited);
                        }
                    }
                    return Ok(Step::Idle);
                }
                let prepare_begin=std::time::Instant::now();
                let show_shm=server.as_ref().is_some_and(|s|s.has_shm_clients());
                use crate::dma_client::Blocked;
                let (ready_dma,blocked)=if let (Some(d),Some(s))=(importer.as_ref(),server.as_ref()){
                    d.borrow_mut().prepare(s.dma_windows(),s.generation,&mut clients)
                }else{clients.clear();(0,server.as_ref().and_then(|s|s.dma_windows().iter().find(|w|!w.visible.is_empty())).map(|w|Blocked::Invalid(w.id)))};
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
                                let action = apps.as_ref().and_then(|a| a.action_fd());
                                s.wait_for_dma_activity(inputs,d.pending_fds().chain(action))?;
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
                let tx=ownership.begin(1-front).map_err(|e|format!("frame begin: {e:?}"))?;
                if let Some(s)=server.as_mut(){s.admit_frame(tx)?;}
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
                // The prior decision suppresses only desktop bookkeeping. The
                // CURRENT scene always decides composition. Restore the model
                // before the first visible mesh, including an edge reveal.
                if persistent && desktop_hidden {
                    if opaque_cover { deferred_desktop_rounds+=1; }
                    else if let Some(s)=server.as_ref() { refresh_desktop(&mut input,s,&mut telemetry); }
                }
                desktop_hidden=opaque_cover;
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
                crate::guardian::mark(crate::guardian::Stage::Vulkan);
                let use_wallpaper=!input.shell.gaming&&!opaque_cover;
                record_submit(back,q,w,h,&input.shell,if use_wallpaper{wallpaper.as_mut()}else{None},
                    texture,&clients,&mut transfers,opaque_cover,top_texture,capture.as_mut(),timer.as_ref())?;
                // Import callbacks may allocate new textures now, but the cache
                // must not release any texture until the submitted GPU fence.
                if let Some(d)=importer.as_ref(){d.borrow_mut().set_gpu_pending(true);}
                let result=finish_frame(back,if use_wallpaper{wallpaper.as_mut()}else{None},capture.as_mut(),
                    &mut |timeout| {
                        pump(timeout)?;
                        if let Some(s)=server.as_mut(){
                            workspace_sound_pending|=input.poll_pending(inputs,s)?;
                            let started=std::time::Instant::now();
                            if s.dispatch_pending_frame()?{gpu_pending_dispatches=gpu_pending_dispatches.saturating_add(1);gpu_pending_service.record(started.elapsed());}
                        }
                        Ok(())
                    },timer.as_ref());
                if let Some(d)=importer.as_ref(){d.borrow_mut().set_gpu_pending(false);}
                let fence=result?;
                let fence_wait=fence.elapsed;
                fence_timeouts=fence_timeouts.saturating_add(fence.timeouts);
                fence_seat_services=fence_seat_services.saturating_add(fence.seat_services);
                fence_early_timeouts=fence_early_timeouts.saturating_add(fence.early_timeouts);
                // finish_frame returns only after this GPU fence succeeded.
                ownership.gpu_ready(tx).map_err(|e|format!("frame GPU ready: {e:?}"))?;
                if opaque_cover{hidden_base_skips+=1;}
                if capture.is_none(){
                    if let Some(elapsed)=fence.gpu_elapsed{gpu_wall.record(elapsed);}
                    else if timer.is_some(){gpu_unavailable=gpu_unavailable.saturating_add(1);}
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
                    println!("GRAFITO_VULKAN_GPU_WINDOW enabled={} samples={} unavailable={gpu_unavailable} mean_us={} p95_ms={:?} scope=compositor_gpu_commands_excluding_capture",timer.is_some(),gpu_wall.count,gpu_wall.mean_us(),gpu_wall.percentile_ms(95));
                    println!("GRAFITO_VULKAN_WAIT_WINDOW driver_wait_timeouts={fence_timeouts} seat_services={fence_seat_services} early_timeouts={fence_early_timeouts} scope=cumulative");
                    println!("GRAFITO_SCANOUT_ROUTE mode=composite reason={} candidate_without_transaction={candidate_without_transaction} active=false scope=current_frame",blocker.label());
                    last_report=std::time::Instant::now();
                }
                if let Some(cap)=capture {
                    screenshot_copies+=1;
                    screenshot_bytes=screenshot_bytes.saturating_add(cap.bytes_readback());
                    confirmed_capture=Some(cap);
                }
                scene_dirty = false;
                frames += 1;
                pending_surface = server.as_ref().is_some_and(|s| s.surfaces>s.dma_windows().len())||!clients.is_empty();
                pending_dma=ready_dma;
                Ok(Step::Flip(tx))
            },
        )?;
        if let Some(result)=writer.finish() {
            match result {
                Ok(_)=>screenshot_files+=1,
                Err(e)=>eprintln!("GRAFITO_SCREENSHOT_EXIT_PENDING_OR_FAILED {e}"),
            }
        }
        if let Some(o)=overlay.as_ref(){let s=o.upload_stats();println!("GRAFITO_SHM_TRANSFER_STATS full={} partial={} bytes={} scope=main_atlas",s.full,s.partial,s.bytes);}
        println!("GRAFITO_RENDER_STATS hidden_base_skips={hidden_base_skips} fullscreen_frames={fullscreen_frames} dma_frames={dma_frames} no_shm_frames={no_shm_frames} atlas_uploads={atlas_uploads} atlas_upload_bytes={atlas_bytes} redraw_wall_mean_us={} redraw_wall_p95_ms={:?} fence_wait_mean_us={} fence_wait_p95_ms={:?} client_scanout_tests={preflight_attempts} client_scanout_test_pass={preflight_pass} client_scanout_active=false scope=composite_host_timing_excluding_screenshot",redraw_wall.mean_us(),redraw_wall.percentile_ms(95),fence_wall.mean_us(),fence_wall.percentile_ms(95));
        println!("GRAFITO_RENDER_PHASES draws={} dispatch_mean_us={} dispatch_p95_ms={:?} input_control_mean_us={} input_control_p95_ms={:?} dma_prepare_mean_us={} dma_prepare_p95_ms={:?} setup_mean_us={} setup_p95_ms={:?} command_host_mean_us={} command_host_p95_ms={:?} event_wait_count={} event_wait_mean_us={} dma_retry_count={} dma_retry_prepare_mean_us={} scope=host_cumulative_non_screenshot_draws",
            dispatch_wall.count,dispatch_wall.mean_us(),dispatch_wall.percentile_ms(95),
            input_control_wall.mean_us(),input_control_wall.percentile_ms(95),dma_prepare_wall.mean_us(),dma_prepare_wall.percentile_ms(95),
            scene_setup_wall.mean_us(),scene_setup_wall.percentile_ms(95),command_wall.mean_us(),command_wall.percentile_ms(95),
            event_wait_wall.count,event_wait_wall.mean_us(),dma_retry_wall.count,dma_retry_wall.mean_us());
        println!("GRAFITO_VULKAN_GPU_STATS enabled={} samples={} unavailable={gpu_unavailable} mean_us={} p95_ms={:?} scope=compositor_gpu_commands_excluding_capture",timer.is_some(),gpu_wall.count,gpu_wall.mean_us(),gpu_wall.percentile_ms(95));
        println!("GRAFITO_VULKAN_WAIT_STATS driver_wait_timeouts={fence_timeouts} seat_services={fence_seat_services} early_timeouts={fence_early_timeouts} quantum_ms=4 deadline_ms=2000 busy_spin=false independent_wayland_dispatch=readiness_only");
        println!("GRAFITO_SCREENSHOT_STATS copies={screenshot_copies} files={screenshot_files} bytes={} continuous_readback=0 busy={capture_busy} post_flip_copy_max_us={} async_png=true",screenshot_bytes,capture_copy_time.max_us);
        input.report_input();
        println!("GRAFITO_PENDING_PROTOCOL_STATS gpu_dispatches={gpu_pending_dispatches} gpu_dispatch_mean_us={} gpu_dispatch_max_us={} kms_dispatches={kms_pending_dispatches} kms_dispatch_mean_us={} kms_dispatch_max_us={} scope=host_protocol_dispatch",gpu_pending_service.mean_us(),gpu_pending_service.max_us,kms_pending_service.mean_us(),kms_pending_service.max_us);
        if let Some(s) = server.as_ref() {
            let lease=s.frame_lease_stats();
            println!("GRAFITO_WAYLAND_FRAME_LEASE admitted={} retired={} callbacks={} dma_leases={} pending_dispatches={} gpu_dispatches={gpu_pending_dispatches} kms_dispatches={kms_pending_dispatches} scope=frame_callbacks_not_presentation_feedback",lease.admitted,lease.retired,lease.callbacks,lease.dma_leases,lease.dispatched_pending);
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
        if persistent {
            telemetry.poll();
            println!("GRAFITO_DESKTOP_WORK skipped_hidden_rounds={deferred_desktop_rounds}");
        }
        if persistent{println!("GRAFITO_TELEMETRY compositor_pss_kib={:?} system_used_mib={:?} cpu_percent={:?}",crate::telemetry::snapshot_pss(),telemetry.used_mib,telemetry.cpu_percent);}
        println!("GRAFITO_MESH_STATS rebuilds={} cursor_updates={} upload_bytes={}",a.0+b.0,a.1+b.1,a.2+b.2);
        let hidden_rounds=first.gpu.ui.as_ref().map_or(0,|x|x.hidden_mesh_rounds())+second.gpu.ui.as_ref().map_or(0,|x|x.hidden_mesh_rounds());
        println!("GRAFITO_HIDDEN_MESH_STATS rounds={hidden_rounds} candidate_without_transaction={candidate_without_transaction} bypass_active=false");
        if let Some(d)=importer.as_ref(){let d=d.borrow();let c=d.cache_stats();println!("GRAFITO_CLIENT_DMA_STATS imports={} draws={} readback=0 live={} referenced_bytes={} peak_live={} peak_referenced_bytes={} pruned={} pruned_bytes={} fence_exports={} fence_reuses={} fence_queries={} same_attempt_reuses={} quarantines={}",d.imports,d.draws,c.live,c.referenced_bytes,c.peak_live,c.peak_referenced_bytes,c.pruned,c.pruned_bytes,d.fence_exports,d.fence_reuses,d.fence_queries,d.attempt_reuses,d.quarantines);}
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

// SPDX-License-Identifier: GPL-2.0-only
//! Runtime de pruebas Wayland headless.
use super::*;

pub fn run() -> Result<()> {
    #[cfg(feature = "xwayland")]
    if let Some(result) = maybe_xwayland_launcher() { return result; }
    if std::env::args().nth(1).as_deref() == Some("--egl-smoke") {
        #[cfg(feature = "egl")]
        return egl_backend::smoke();
        #[cfg(not(feature = "egl"))]
        return Err("EGL feature not compiled".into());
    }
    let capture = std::env::args_os().nth(1).ok_or(
        "usage: grafito-wayland-lab OUTPUT.ppm [seconds] [--probe-input] [--capture-on-request]",
    )?;
    let seconds = std::env::args()
        .nth(2)
        .map(|s| s.parse::<u64>())
        .transpose()?
        .unwrap_or(20);
    let mut probe_input = false;
    let mut on_request = false;
    let mut latency = false;
    let mut window_probe = false;
    let mut audio_control = false;
    let mut shell_status = false;
    let mut use_egl = false;
    let mut use_x11 = false;
    let mut x11_input_probe = false;
    for flag in std::env::args().skip(3) {
        match flag.as_str() {
            "--probe-input" if !probe_input => probe_input = true,
            "--capture-on-request" if !on_request => on_request = true,
            "--latency-probe" if !latency => latency = true,
            "--window-probe" if !window_probe => window_probe = true,
            "--audio-control" if !audio_control => audio_control = true,
            "--shell-status" if !shell_status => shell_status = true,
            "--egl" if !use_egl => use_egl = true,
            "--xwayland" if !use_x11 => use_x11 = true,
            "--x11-input-probe" if !x11_input_probe => x11_input_probe = true,
            _ => return Err("unknown or duplicate mode".into()),
        }
    }
    if x11_input_probe && (!use_x11 || !on_request || probe_input || window_probe || latency) {
        return Err("X11 input probe requires isolated XWayland and on-demand capture".into());
    }
    if window_probe && (probe_input || latency) {
        return Err("choose one probe mode".into());
    };
    if latency && !(probe_input && on_request) {
        return Err("latency mode requires explicit input probe and on-demand capture".into());
    };
    if !(1..=120).contains(&seconds) {
        return Err("duration must be 1..120 seconds".into());
    }
    let capture = std::path::PathBuf::from(capture);
    if capture.extension().and_then(|s| s.to_str()) != Some("ppm")
        || capture.exists()
        || capture.with_extension("part").exists()
    {
        return Err("choose new .ppm capture path in a private directory".into());
    }
    #[cfg(not(feature = "xwayland"))]
    if use_x11 {
        return Err("XWayland feature not compiled".into());
    }
    #[cfg(feature = "xwayland")]
    if use_x11 {
        x11::check_lab(&capture)?;
    }
    let mut display = Display::<State>::new()?;
    let dh = display.handle();
    let mut seats = SeatState::<State>::new();
    let mut seat = seats.new_wl_seat(&dh, "grafito-lab");
    seat.add_keyboard(Default::default(), 200, 25)?;
    seat.add_pointer();
    let audio = if audio_control {
        let (tx, rx) = std::sync::mpsc::sync_channel::<AudioAction>(16);
        let test_sink = if window_probe {
            std::env::var("GRAFITO_TEST_SINK_ID")
                .ok()
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|id| *id > 0)
        } else {
            None
        };
        std::thread::spawn(move || {
            while let Ok(action) = rx.recv() {
                let command = match action {
                    AudioAction::Raise => "raise",
                    AudioAction::Lower => "lower",
                    AudioAction::ToggleMute => "mute",
                    AudioAction::Normal => "normal",
                    AudioAction::Boost(_) => continue,
                };
                let mut cmd = std::process::Command::new("/usr/local/bin/grafito-audio");
                if let Some(id) = test_sink {
                    cmd.args(["--test-sink", &id.to_string()]);
                }
                match cmd.arg(command).output() {
                    Ok(out) if out.status.success() => eprintln!(
                        "GRAFITO_AUDIO_OK {command} {}",
                        String::from_utf8_lossy(&out.stdout).trim()
                    ),
                    _ => eprintln!("GRAFITO_AUDIO_FAILED {command}"),
                }
            }
        });
        Some(tx)
    } else {
        None
    };
    let primary=PrimarySelectionState::new::<State>(&dh);
    let data_control=DataControlState::new::<State,_>(&dh,Some(&primary),clipboard_helper);
    let mut state = State {
        seats,
        seat,
        cursor_image:CursorImageStatus::default_named(),
        _pointer_constraints:smithay::wayland::pointer_constraints::PointerConstraintsState::new::<State>(&dh),
        clipboard_epoch: 0,
        _relative_pointer:smithay::wayland::relative_pointer::RelativePointerManagerState::new::<State>(&dh),
        data_device: DataDeviceState::new::<State>(&dh),
        primary,data_control,client_drag:false,
        display_handle: dh.clone(),
        input: InputRouter::default(),
        layout: LayoutBuffer::default(),
        shortcuts: Shortcuts::default(),
        drag:None,shm_epoch:0,suppressed_buttons:0,decoration_press:None,_decoration:None,output_size:(W,H),
        audio,
        compositor: CompositorState::new::<State>(&dh),
        shm: ShmState::new::<State>(&dh, vec![]),
        dmabuf: smithay::wayland::dmabuf::DmabufState::new(), dma_import:None,
        shell: XdgShellState::new::<State>(&dh),
        _output_manager: OutputManagerState::new_with_xdg_output::<State>(&dh),
        layer_shell: WlrLayerShellState::new::<State>(&dh),
        native_chrome: false,
        status_path: shell_status.then(|| capture.with_file_name("grafito-status.json")),
        #[cfg(feature = "xwayland")]
        x11: x11::X11State::new(&dh, use_x11),
        #[cfg(feature="xwayland")]
        clipboard_bridge:x11::ClipboardBridge::default(),
        policy: Desktop::default(),
        windows: vec![],
        next_id: 1,
        space: Space::default(),
        commits: 0,
        frames: 0,
    };
    let output = Output::new(
        "GRAFITO-HEADLESS".into(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "ULTRA".into(),
            model: "Grafito Lab".into(),
        },
    );
    let _global = output.create_global::<State>(&dh);
    let mode = Mode {
        size: (W, H).into(),
        refresh: 60_000,
    };
    output.change_current_state(
        Some(mode),
        Some(Transform::Normal),
        None,
        Some((0, 0).into()),
    );
    output.set_preferred(mode);
    state.space.map_output(&output, (0, 0));
    state.export_status();
    let shell_socket = if shell_status {
        use std::os::unix::fs::PermissionsExt;
        let runtime = std::path::PathBuf::from(
            std::env::var_os("XDG_RUNTIME_DIR").ok_or("private runtime required")?,
        );
        let parent = capture.parent().ok_or("capture parent required")?;
        if parent.canonicalize()? != runtime.canonicalize()?
            || std::fs::metadata(&runtime)?.permissions().mode() & 0o077 != 0
        {
            return Err("shell requires private runtime directory".into());
        }
        let path = runtime.join("grafito-control.sock");
        let socket = std::os::unix::net::UnixDatagram::bind(path)?;
        socket.set_nonblocking(true)?;
        Some(socket)
    } else {
        None
    };
    let mut renderer: Box<dyn RenderBackend> = if use_egl {
        #[cfg(feature = "egl")]
        {
            Box::new(egl_backend::EglBackend::new(&output)?)
        }
        #[cfg(not(feature = "egl"))]
        return Err("EGL feature not compiled".into());
    } else {
        eprintln!("GRAFITO_BACKEND pixman");
        Box::new(CpuPixman::new(&output)?)
    };
    let listener = ListeningSocket::bind("grafito-lab")?;
    #[cfg(feature = "xwayland")]
    let mut xloop = if use_x11 {
        Some(x11::start(&dh, &mut state.x11)?)
    } else {
        None
    };
    let started = Instant::now();
    eprintln!("GRAFITO_READY WAYLAND_DISPLAY=grafito-lab");
    #[cfg(feature = "xwayland")]
    let mut x11_probe = x11::InputProbe::default();
    let mut probe_start: Option<Instant> = None;
    let mut probe_stage = 0;
    let mut window_start: Option<Instant> = None;
    let mut window_stage = 0usize;
    const CHORDS: [&[u16]; 8] = [
        &[125, 42, 3],
        &[125, 3],
        &[125, 87],
        &[125, 87],
        &[125, 42, 2],
        &[125, 2],
        &[56, 15],
        &[56, 62],
    ];
    let mut media_stage = 0usize;
    let mut latency_seq = 0u32;
    let mut latency_pending: Option<(u32, u128, u64)> = None;
    let mut latency_completed = 0u32;
    let mut latency_next = Instant::now();
    let mut draws = 0u64;
    let mut damage_pixels = 0u64;
    let mut captures = 0u64;
    let request = capture.with_extension("request");
    if on_request && request.exists() {
        return Err("capture request must not predate the session".into());
    };
    while started.elapsed() < Duration::from_secs(seconds) {
        {
            use rustix::event::{poll, PollFd, PollFlags};
            let timeout = rustix::event::Timespec {
                tv_sec: 0,
                tv_nsec: 50_000_000,
            };
            #[cfg(feature = "xwayland")]
            let x_ready = if let Some(loop_) = xloop.as_ref() {
                let mut fds = [
                    PollFd::new(&listener, PollFlags::IN),
                    PollFd::new(&display, PollFlags::IN),
                    PollFd::new(loop_, PollFlags::IN),
                ];
                // X11 lab polls at most 10 ms; shell commands are read below.
                poll(
                    &mut fds,
                    Some(&rustix::event::Timespec {
                        tv_sec: 0,
                        tv_nsec: 10_000_000,
                    }),
                )?;
                true
            } else {
                false
            };
            #[cfg(not(feature = "xwayland"))]
            let x_ready = false;
            if x_ready { /* polled with the X11 event source */
            } else if let Some(control) = shell_socket.as_ref() {
                let mut fds = [
                    PollFd::new(&listener, PollFlags::IN),
                    PollFd::new(&display, PollFlags::IN),
                    PollFd::new(control, PollFlags::IN),
                ];
                poll(&mut fds, Some(&timeout))?;
            } else {
                let mut fds = [
                    PollFd::new(&listener, PollFlags::IN),
                    PollFd::new(&display, PollFlags::IN),
                ];
                poll(&mut fds, Some(&timeout))?;
            }
        }
        while let Some(stream) = listener.accept()? {
            let data = Arc::new(ClientState::from_stream(&stream));
            let _ = display.handle().insert_client(stream, data)?;
        }
        display.dispatch_clients(&mut state)?;
        #[cfg(feature = "xwayland")]
        if let Some(loop_) = &mut xloop {
            loop_.dispatch(Duration::ZERO, &mut state)?;
            if let Some(error) = state.x11.start_error.take() {
                return Err(error.into());
            }
            state.x11.poll_close();
        }
        #[cfg(feature = "xwayland")]
        if state.x11.disconnected {
            // Release the XWayland source (including its socket/lock) only
            // after dispatch completes. Keep the native event loop alive.
            if let Some(mut loop_)=xloop.take(){loop_.shutdown(&mut state,&mut display);}
            state.x11.finish_disconnect(&dh);
        }
        if let Some(control) = shell_socket.as_ref() {
            for _ in 0..16 {
                let mut buf = [0u8; 32];
                match control.recv(&mut buf) {
                    Ok(n)
                        if n == 11
                            && &buf[..10] == b"workspace:"
                            && (b'1'..=b'9').contains(&buf[10]) =>
                    {
                        if let Ok(ws) = ultra_compositor_core::Workspace::new(buf[10] - b'0') {
                            state.action(
                                DesktopAction::Window(
                                    ultra_compositor_core::controls::WindowAction::Switch(ws),
                                ),
                                SERIAL_COUNTER.next_serial(),
                            );
                            eprintln!("GRAFITO_SHELL_SWITCH {}", ws.number());
                        }
                    }
                    Ok(_) => eprintln!("GRAFITO_SHELL_REJECT"),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(e) => return Err(e.into()),
                }
            }
        }
        #[cfg(feature = "xwayland")]
        if x11_input_probe {
            x11_probe.step(&mut state, &capture, started.elapsed())?;
        }
        // Explicit test source: fixed synthetic input goes only to this private
        // lab socket, never to the host desktop or normal Wayland session.
        if probe_input
            && state.windows.len() == 1
            && state.windows[0].window.geometry().size.w > 100
        {
            let since = probe_start.get_or_insert_with(Instant::now).elapsed();
            let time = started.elapsed().as_millis() as u32;
            if probe_stage == 0 && since >= Duration::from_millis(700) {
                if !state.route_input(InputEvent::Move { x: 140, y: 140 }, time) {
                    return Err("probe motion failed".into());
                }
                probe_stage = 1;
            } else if probe_stage == 1 && since >= Duration::from_millis(950) {
                for pressed in [true, false] {
                    if !state.route_input(
                        InputEvent::Button {
                            code: 0x110,
                            pressed,
                        },
                        time,
                    ) {
                        return Err("probe button failed".into());
                    }
                }
                probe_stage = 2;
            } else if !latency && probe_stage == 2 && since >= Duration::from_millis(1200) {
                for pressed in [true, false] {
                    if !state.route_input(InputEvent::Key { code: 30, pressed }, time) {
                        return Err("probe key failed".into());
                    }
                }
                probe_stage = 3;
                eprintln!("GRAFITO_INPUT_SENT mouse+key");
            } else if latency
                && probe_stage == 2
                && since >= Duration::from_millis(1500)
                && latency_pending.is_none()
                && latency_seq < LATENCY_SAMPLES
                && Instant::now() >= latency_next
            {
                latency_seq += 1;
                let start = mono_ns();
                latency_pending = Some((latency_seq, start, state.commits));
                for pressed in [true, false] {
                    if !state.route_input(InputEvent::Key { code: 30, pressed }, time) {
                        return Err("latency key failed".into());
                    }
                }
                eprintln!("GRAFITO_INPUT_SENT sample={latency_seq} ns={start}");
            }
        }
        if latency_pending.is_some_and(|(_, t, _)| mono_ns().saturating_sub(t) > 2_000_000_000) {
            return Err("latency sample timed out".into());
        }
        if window_probe
            && state.windows.len() == 2
            && state.windows.iter().all(|w| w.window.geometry().size.w > 0)
        {
            let elapsed = window_start.get_or_insert_with(Instant::now).elapsed();
            let time = started.elapsed().as_millis() as u32;
            if window_stage < CHORDS.len()
                && elapsed >= Duration::from_millis(350 + window_stage as u64 * 120)
            {
                let chord = CHORDS[window_stage];
                for &code in chord {
                    if !state.route_input(
                        InputEvent::Key {
                            code,
                            pressed: true,
                        },
                        time,
                    ) {
                        return Err("window shortcut press failed".into());
                    }
                }
                for &code in chord.iter().rev() {
                    if !state.route_input(
                        InputEvent::Key {
                            code,
                            pressed: false,
                        },
                        time,
                    ) {
                        return Err("window shortcut release failed".into());
                    }
                }
                window_stage += 1;
                if window_stage == CHORDS.len() {
                    eprintln!("GRAFITO_WINDOW_PROBE_DONE stages={window_stage}");
                }
            } else if audio_control
                && window_stage == CHORDS.len()
                && media_stage < 3
                && elapsed >= Duration::from_millis(1500 + media_stage as u64 * 150)
            {
                let code = [115, 114, 113][media_stage];
                for pressed in [true, false] {
                    if !state.route_input(InputEvent::Key { code, pressed }, time) {
                        return Err("media shortcut failed".into());
                    }
                }
                media_stage += 1;
            }
        }
        if state.policy.take_frame().is_some() {
            state.frames += 1;
            if let Some(pixels) = renderer.render(&output, &state.space)? {
                draws += 1;
                damage_pixels = damage_pixels.saturating_add(pixels);
                if !on_request {
                    renderer.capture(&capture)?;
                    captures += 1;
                }
                eprintln!("GRAFITO_DRAW pixels={pixels}");
                if let Some((seq, t0, prev)) = latency_pending {
                    if pixels > 0 && state.commits > prev {
                        let end = mono_ns();
                        eprintln!(
                            "GRAFITO_LATENCY seq={seq} inject_ns={t0} render_ns={end} commits={}",
                            state.commits - prev
                        );
                        latency_pending = None;
                        latency_completed += 1;
                        latency_next = Instant::now() + Duration::from_millis(90);
                    }
                }
            }
            for w in state.space.elements() {
                w.send_frame(&output, started.elapsed(), Some(Duration::ZERO), |_, _| {
                    Some(output.clone())
                });
            }
            for l in layer_map_for_output(&output).layers() {
                l.send_frame(&output, started.elapsed(), Some(Duration::ZERO), |_, _| {
                    Some(output.clone())
                });
            }
            state.space.refresh();
            eprintln!(
                "GRAFITO_FRAME count={} windows={} commits={}",
                state.frames,
                state.windows.len(),
                state.commits
            );
        }
        if on_request && captures == 0 && draws > 0 && request.is_file() {
            renderer.capture(&capture)?;
            captures += 1;
            eprintln!("GRAFITO_CAPTURE one requested framebuffer");
        }
        display.flush_clients()?;
    }
    #[cfg(feature = "xwayland")]
    if x11_input_probe && !x11_probe.done() {
        return Err("X11 input/close probe incomplete".into());
    }
    if window_probe && window_stage != CHORDS.len() {
        return Err("window shortcut probe incomplete".into());
    };
    if latency {
        eprintln!("GRAFITO_LATENCY_DONE samples={latency_completed}");
        if latency_completed != LATENCY_SAMPLES {
            return Err("incomplete latency probe".into());
        }
    }
    eprintln!("GRAFITO_RENDER_STATS draws={draws} damage_pixels={damage_pixels} captures={captures} buffers=1");
    eprintln!(
        "GRAFITO_DONE frames={} commits={}",
        state.frames, state.commits
    );
    Ok(())
}

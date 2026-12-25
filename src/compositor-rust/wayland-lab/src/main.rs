// SPDX-License-Identifier: GPL-2.0-only
//! Bounded headless Wayland laboratory. Not a login session or hardware backend.
#![forbid(unsafe_code)]
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            damage::OutputDamageTracker, element::surface::WaylandSurfaceRenderElement,
            pixman::PixmanRenderer, utils::on_commit_buffer_handler, Bind, ExportMem, Offscreen,
        },
    },
    delegate_compositor, delegate_output, delegate_shm, delegate_xdg_shell,
    desktop::{Space, Window},
    input::{SeatHandler, SeatState},
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::wayland_server::{
        backend::{ClientData, ClientId, DisconnectReason},
        protocol::{wl_buffer, wl_seat, wl_surface::WlSurface},
        Client, Display, ListeningSocket,
    },
    utils::{Rectangle, Serial, Transform},
    wayland::{
        buffer::BufferHandler,
        compositor::{
            get_parent, is_sync_subsurface, with_states, CompositorClientState, CompositorHandler,
            CompositorState,
        },
        output::{OutputHandler, OutputManagerState},
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
            XdgToplevelSurfaceData,
        },
        shm::{ShmHandler, ShmState},
    },
};
use std::{
    error::Error,
    io::Write,
    sync::Arc,
    time::{Duration, Instant},
};
use ultra_compositor_core::{Desktop, Rect, MAX_WINDOWS};
const W: i32 = 1280;
const H: i32 = 720;
type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Default)]
struct ClientState {
    compositor: CompositorClientState,
}
impl ClientData for ClientState {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}
struct Surface {
    id: u64,
    window: Window,
}
struct State {
    seats: SeatState<State>,
    compositor: CompositorState,
    shm: ShmState,
    shell: XdgShellState,
    _output_manager: OutputManagerState,
    policy: Desktop,
    windows: Vec<Surface>,
    next_id: u64,
    space: Space<Window>,
    commits: u64,
    frames: u64,
}
impl State {
    fn reflow(&mut self) {
        let Ok(rect) = Rect::new(0, 0, W as u32, H as u32) else {
            return;
        };
        let Ok(placements) = self.policy.placements(rect) else {
            return;
        };
        for p in placements {
            let Some(w) = self.windows.iter().find(|w| w.id == p.id) else {
                continue;
            };
            let r = p.rect;
            self.space
                .map_element(w.window.clone(), (r.x() as i32, r.y() as i32), p.focused);
            if let Some(top) = w.window.toplevel() {
                top.with_pending_state(|s| {
                    s.size = Some((r.width() as i32, r.height() as i32).into())
                });
                if initial(top.wl_surface()) {
                    top.send_pending_configure();
                }
            }
        }
    }
}
fn initial(surface: &WlSurface) -> bool {
    with_states(surface, |states| {
        states
            .data_map
            .get::<XdgToplevelSurfaceData>()
            .and_then(|d| d.lock().ok().map(|s| s.initial_configure_sent))
            .unwrap_or(false)
    })
}
impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor
    }
    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client
            .get_data::<ClientState>()
            .expect("only lab clients admitted")
            .compositor
    }
    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        self.commits = self.commits.saturating_add(1);
        if is_sync_subsurface(surface) {
            return;
        }
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        if let Some(w) = self
            .windows
            .iter()
            .find(|w| w.window.toplevel().is_some_and(|t| t.wl_surface() == &root))
        {
            w.window.on_commit();
            if let Some(top) = w.window.toplevel() {
                if !initial(&root) {
                    top.send_configure();
                }
            }
            self.policy.invalidate_output();
        }
    }
}
impl BufferHandler for State {
    fn buffer_destroyed(&mut self, _: &wl_buffer::WlBuffer) {}
}
impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }
}
impl OutputHandler for State {}
impl SeatHandler for State {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;
    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seats
    }
}
smithay::delegate_seat!(State);
impl XdgShellHandler for State {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.shell
    }
    fn new_toplevel(&mut self, top: ToplevelSurface) {
        // Capacity is a lab limit, not a production client policy.
        if self.windows.len() >= 12 || self.windows.len() >= MAX_WINDOWS {
            top.send_close();
            return;
        }
        let id = self.next_id;
        let Some(next) = id.checked_add(1) else {
            top.send_close();
            return;
        };
        self.next_id = next;
        if self.policy.map(id, self.policy.active()).is_err() {
            top.send_close();
            return;
        }
        self.windows.push(Surface {
            id,
            window: Window::new_wayland_window(top),
        });
        self.reflow();
        eprintln!("GRAFITO_MAP id={id}");
    }
    fn toplevel_destroyed(&mut self, top: ToplevelSurface) {
        if let Some(i) = self.windows.iter().position(|w| {
            w.window
                .toplevel()
                .is_some_and(|t| t.wl_surface() == top.wl_surface())
        }) {
            let w = self.windows.remove(i);
            self.space.unmap_elem(&w.window);
            let _ = self.policy.unmap(w.id);
            self.reflow();
            eprintln!("GRAFITO_UNMAP id={}", w.id);
        }
    }
    fn new_popup(&mut self, popup: PopupSurface, _: PositionerState) {
        popup.send_popup_done();
    }
    fn grab(&mut self, _: PopupSurface, _: wl_seat::WlSeat, _: Serial) {}
    fn reposition_request(&mut self, popup: PopupSurface, _: PositionerState, _: u32) {
        popup.send_popup_done();
    }
}
delegate_compositor!(State);
delegate_shm!(State);
delegate_output!(State);
delegate_xdg_shell!(State);

trait RenderBackend {
    fn frame(
        &mut self,
        output: &Output,
        space: &Space<Window>,
        capture: &std::path::Path,
    ) -> Result<()>;
}
struct CpuPixman {
    renderer: PixmanRenderer,
    damage: OutputDamageTracker,
}
impl RenderBackend for CpuPixman {
    fn frame(
        &mut self,
        output: &Output,
        space: &Space<Window>,
        capture: &std::path::Path,
    ) -> Result<()> {
        let size = (W, H);
        let mut offscreen = self.renderer.create_buffer(Fourcc::Abgr8888, size.into())?;
        let mut fb = self.renderer.bind(&mut offscreen)?;
        let result = smithay::desktop::space::render_output::<
            _,
            WaylandSurfaceRenderElement<PixmanRenderer>,
            _,
            _,
        >(
            output,
            &mut self.renderer,
            &mut fb,
            1.0,
            0,
            [space],
            &[],
            &mut self.damage,
            [0.055, 0.065, 0.075, 1.0],
        )?;
        result.sync.wait()?;
        let mapped = self.renderer.copy_framebuffer(
            &fb,
            Rectangle::from_size(size.into()),
            Fourcc::Abgr8888,
        )?;
        let bytes = self.renderer.map_texture(&mapped)?;
        let tmp = capture.with_extension("part");
        let mut file = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        write!(file, "P6\n{W} {H}\n255\n")?;
        for px in bytes.chunks_exact(4) {
            file.write_all(&px[..3])?;
        }
        file.flush()?;
        std::fs::rename(tmp, capture)?;
        Ok(())
    }
}
fn main() -> Result<()> {
    let capture = std::env::args_os()
        .nth(1)
        .ok_or("usage: grafito-wayland-lab OUTPUT.ppm [seconds]")?;
    let seconds = std::env::args()
        .nth(2)
        .map(|s| s.parse::<u64>())
        .transpose()?
        .unwrap_or(20);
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
    let mut display = Display::<State>::new()?;
    let dh = display.handle();
    let mut state = State {
        seats: SeatState::new(),
        compositor: CompositorState::new::<State>(&dh),
        shm: ShmState::new::<State>(&dh, vec![]),
        shell: XdgShellState::new::<State>(&dh),
        _output_manager: OutputManagerState::new_with_xdg_output::<State>(&dh),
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
    let mut renderer: Box<dyn RenderBackend> = Box::new(CpuPixman {
        renderer: PixmanRenderer::new()?,
        damage: OutputDamageTracker::from_output(&output),
    });
    let listener = ListeningSocket::bind("grafito-lab")?;
    let started = Instant::now();
    eprintln!("GRAFITO_READY WAYLAND_DISPLAY=grafito-lab");
    while started.elapsed() < Duration::from_secs(seconds) {
        {
            use rustix::event::{poll, PollFd, PollFlags};
            let mut fds = [
                PollFd::new(&listener, PollFlags::IN),
                PollFd::new(&display, PollFlags::IN),
            ];
            poll(
                &mut fds,
                Some(&rustix::event::Timespec {
                    tv_sec: 0,
                    tv_nsec: 50_000_000,
                }),
            )?;
        }
        while let Some(stream) = listener.accept()? {
            let _ = display
                .handle()
                .insert_client(stream, Arc::new(ClientState::default()))?;
        }
        display.dispatch_clients(&mut state)?;
        if state.policy.take_frame().is_some() {
            state.frames += 1;
            renderer.frame(&output, &state.space, &capture)?;
            for w in state.space.elements() {
                w.send_frame(&output, started.elapsed(), Some(Duration::ZERO), |_, _| {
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
        display.flush_clients()?;
    }
    eprintln!(
        "GRAFITO_DONE frames={} commits={}",
        state.frames, state.commits
    );
    Ok(())
}

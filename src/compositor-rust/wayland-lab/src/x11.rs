// SPDX-License-Identifier: GPL-2.0-only
//! Optional, isolated XWayland laboratory. No host DISPLAY changes,
//! no abstract X11 socket, clipboard bridge or production login.
use super::close_worker::{CloseQueue, Outcome, Report, SocketIdentity, Submit};
use super::xauth::{AuthSession, DISPLAY};
use super::{Result, State, Surface, MAX_WINDOWS};
use smithay::{
    desktop::Window,
    reexports::{
        calloop::{EventLoop, RegistrationToken},
        wayland_server::{protocol::wl_surface::WlSurface, DisplayHandle},
    },
    utils::{Logical, Rectangle},
    wayland::xwayland_shell::{XWaylandShellHandler, XWaylandShellState},
    xwayland::{
        xwm::{Reorder, ResizeEdge, XwmId},
        X11Surface, X11Wm, XWayland, XWaylandEvent, XwmHandler,
    },
};
use std::{os::unix::fs::PermissionsExt, path::Path, process::Stdio};

pub struct X11State {
    shell: Option<XWaylandShellState>,
    wm: Option<X11Wm>,
    // A duplicate of our private XWM Unix endpoint, solely for shutdown.
    wm_socket: Option<std::os::unix::net::UnixStream>,
    pub start_error: Option<String>,
    close: Option<CloseQueue>,
    last_close: Option<Report>,
    auth: Option<AuthSession>,
    pub disconnected: bool,
}
impl X11State {
    pub fn new(dh: &DisplayHandle, enabled: bool) -> Self {
        Self {
            shell: enabled.then(|| XWaylandShellState::new::<State>(dh)),
            wm: None,
            wm_socket:None,
            start_error: None,
            close: None,
            last_close: None,
            auth: None,
            disconnected: false,
        }
    }
}
pub fn check_lab(capture: &Path) -> Result<()> {
    if std::env::var("GRAFITO_XWAYLAND_LAB").as_deref() != Ok("1") {
        return Err("XWayland is restricted to the isolated laboratory".into());
    }
    let runtime = std::path::PathBuf::from(
        std::env::var_os("XDG_RUNTIME_DIR").ok_or("private runtime required")?,
    );
    if capture
        .parent()
        .ok_or("capture parent required")?
        .canonicalize()?
        != runtime.canonicalize()?
        || std::fs::metadata(runtime)?.permissions().mode() & 0o077 != 0
    {
        return Err("XWayland requires private runtime and capture directory".into());
    }
    Ok(())
}
/// Keep the source token: callbacks hold LoopHandle clones, so dropping only
/// EventLoop can retain the registered XWayland instance and its X11 lock.
pub(super) struct X11Loop {
    loop_: EventLoop<'static, State>,
    server: Option<RegistrationToken>,
}
impl std::os::fd::AsFd for X11Loop {
    fn as_fd(&self)->std::os::fd::BorrowedFd<'_>{std::os::fd::AsFd::as_fd(&self.loop_)}
}
impl X11Loop {
    pub fn dispatch(&mut self,timeout:std::time::Duration,state:&mut State)->smithay::reexports::calloop::Result<()>{
        self.loop_.dispatch(timeout,state)
    }
    fn remove_server(&mut self){
        if let Some(token)=self.server.take(){self.loop_.handle().remove(token);}
    }
    pub fn shutdown(&mut self,state:&mut State,display:&mut smithay::reexports::wayland_server::Display<State>){
        // The XWM thread owns an Arc<RustConnection> and waits for X events.
        // Shutdown our duplicate endpoint, waking that thread even if the
        // X server has not yet observed its Wayland disconnect.
        if let Some(socket)=state.x11.wm_socket.take(){
            let _=socket.shutdown(std::net::Shutdown::Both);
        }
        self.remove_server();
        // kill_client marks the private Wayland connection closed; the
        // display backend needs a dispatch/flush to release its transport.
        let _=display.dispatch_clients(state);
        let _=display.flush_clients();
        // The XWM channel removes itself on Closed. Drain it for at most
        // 150ms after disconnecting our own Wayland client, never poll forever.
        if state.x11.wm.is_some()&&!state.x11.disconnected{
            let deadline=std::time::Instant::now()+std::time::Duration::from_millis(150);
            while !state.x11.disconnected&&std::time::Instant::now()<deadline{
                if self.dispatch(std::time::Duration::from_millis(5),state).is_err(){break;}
                let _=display.dispatch_clients(state);
                let _=display.flush_clients();
            }
            if !state.x11.disconnected{eprintln!("GRAFITO_X11_CHANNEL_DRAIN_TIMEOUT");}
        }
    }
}
impl Drop for X11Loop {fn drop(&mut self){self.remove_server();}}
pub(super) fn start(dh: &DisplayHandle, state: &mut X11State) -> Result<X11Loop> {
    let runtime = std::path::PathBuf::from(
        std::env::var_os("XDG_RUNTIME_DIR").ok_or("private runtime required")?,
    );
    start_at(dh, state, &runtime, None)
}
/// Use the same authenticated rootless transport in a private native runtime.
pub(super) fn start_at(dh: &DisplayHandle, state: &mut X11State, runtime: &Path, launcher: Option<&Path>) -> Result<X11Loop> {
    let auth = AuthSession::prepare(runtime, launcher)?;
    let path = auth.path_env()?;
    let cookie = auth.cookie();
    let loop_ = EventLoop::<State>::try_new()?;
    let handle = loop_.handle();
    let (server, client) = XWayland::spawn(
        dh,
        Some(DISPLAY),
        [
            ("LIBGL_ALWAYS_SOFTWARE".into(), "1".into()),
            ("MESA_SHADER_CACHE_DISABLE".into(), "true".into()),
            ("XWAYLAND_NO_GLAMOR".into(), "1".into()),
            (
                "__EGL_VENDOR_LIBRARY_FILENAMES".into(),
                "/usr/share/glvnd/egl_vendor.d/50_mesa.json".into(),
            ),
            (std::ffi::OsString::from("PATH"), path),
            ("GRAFITO_X11_LAUNCH".into(), "1".into()),
            ("XDG_RUNTIME_DIR".into(), runtime.as_os_str().to_owned()),
        ],
        false,
        Stdio::null(),
        Stdio::inherit(),
        |_| (),
    )?;
    state.auth = Some(auth);
    let inner = handle.downgrade();
    let token=handle
        .insert_source(server, move |event, _, state| match event {
            XWaylandEvent::Ready {
                x11_socket,
                display_number,
            } => match (|| -> Result<(X11Wm,std::os::unix::net::UnixStream)> {
                let shutdown=x11_socket.try_clone()?;
                let handle=inner.upgrade().ok_or("X11 loop unavailable")?;
                let wm=X11Wm::start_wm(handle,x11_socket,client.clone())?;
                Ok((wm,shutdown))
            })() {
                Ok((wm,shutdown)) => {
                    state.x11.wm = Some(wm);
                    state.x11.wm_socket=Some(shutdown);
                    match SocketIdentity::capture(display_number)
                        .and_then(|socket| CloseQueue::spawn(socket, cookie))
                    {
                        Ok(queue) => state.x11.close = Some(queue),
                        Err(e) => {
                            state.x11.start_error = Some(format!("X11 close worker startup: {e}"));
                            return;
                        }
                    }
                    if let Err(e) = state.x11.auth.as_mut().ok_or("X11 auth missing").and_then(|a| a.publish_ready().map_err(|_| "X11 ready marker failed")) {
                        state.x11.start_error = Some(e.into());
                        return;
                    }
                    eprintln!("GRAFITO_X11_READY DISPLAY=:{display_number}");
                    eprintln!("GRAFITO_X11_AUTH_PRIVATE");
                }
                Err(e) => state.x11.start_error = Some(format!("XWM startup failed: {e}")),
            },
            XWaylandEvent::Error => state.x11.start_error = Some("XWayland startup failed".into()),
        })
        .map_err(|e| e.error)?;
    Ok(X11Loop{loop_,server:Some(token)})
}
impl State {
    pub(super) fn clear_x11_windows(&mut self) {
        let ids: Vec<_> = self.windows.iter().filter_map(|w| w.window.x11_surface().map(|x|x.window_id())).collect();
        for id in ids { self.x11_remove(id); }
    }
    fn x11_remove(&mut self, xid: u32) {
        if let Some(i) = self
            .windows
            .iter()
            .position(|w| w.window.x11_surface().is_some_and(|x| x.window_id() == xid))
        {
            if let Some(kbd) = self.seat.get_keyboard() {
                if kbd.current_focus().is_some_and(
                    |focus| matches!(focus,super::KeyboardFocus::X11(x) if x.window_id()==xid),
                ) {
                    kbd.set_focus(self, None, smithay::utils::SERIAL_COUNTER.next_serial());
                }
            }
            let w = self.windows.remove(i);
            if let Some(queue) = &self.x11.close {
                queue.cancel(w.id);
            }
            self.space.unmap_elem(&w.window);
            let _ = self.policy.unmap(w.id);
            self.reflow();
            self.policy.invalidate_output();
            eprintln!("GRAFITO_X11_UNMAP id={} xid={xid}", w.id);
        }
    }
}
impl XWaylandShellHandler for State {
    fn xwayland_shell_state(&mut self) -> &mut XWaylandShellState {
        self.x11
            .shell
            .as_mut()
            .expect("XWayland global only created when enabled")
    }
    fn surface_associated(&mut self, _: XwmId, _: WlSurface, window: X11Surface) {
        eprintln!("GRAFITO_X11_ASSOCIATED xid={}", window.window_id());
        self.policy.invalidate_output();
    }
}
smithay::delegate_xwayland_shell!(State);
impl XwmHandler for State {
    fn xwm_state(&mut self, _: XwmId) -> &mut X11Wm {
        self.x11.wm.as_mut().expect("XWM installed before dispatch")
    }
    fn new_window(&mut self, _: XwmId, _: X11Surface) {}
    fn new_override_redirect_window(&mut self, _: XwmId, _: X11Surface) {}
    fn map_window_request(&mut self, _: XwmId, window: X11Surface) {
        let xid = window.window_id();
        if self.windows.len() >= 12
            || self.windows.len() >= MAX_WINDOWS
            || self
                .windows
                .iter()
                .any(|w| w.window.x11_surface().is_some_and(|x| x.window_id() == xid))
        {
            eprintln!("GRAFITO_X11_MAP_REJECT xid={xid}");
            return;
        }
        let id = self.next_id;
        let Some(next) = id.checked_add(1) else {
            return;
        };
        if self.policy.map(id, self.policy.active()).is_err() {
            return;
        }
        self.next_id = next;
        self.windows.push(Surface {
            id,
            window: Window::new_x11_window(window.clone()),
            server_decoration:false,initial_window_positioned:false,
        });
        self.reflow();
        if let Err(e) = window.set_mapped(true) {
            eprintln!("GRAFITO_X11_MAP_ERROR {e}");
            self.x11_remove(xid);
            return;
        }
        self.policy.invalidate_output();
        eprintln!("GRAFITO_X11_MAP id={id} xid={xid}");
    }
    fn mapped_override_redirect_window(&mut self, _: XwmId, window: X11Surface) {
        // Menus/popups need independent stacking; not implemented in this milestone.
        eprintln!(
            "GRAFITO_X11_OVERRIDE_UNSUPPORTED xid={}",
            window.window_id()
        );
    }
    fn unmapped_window(&mut self, _: XwmId, window: X11Surface) {
        self.x11_remove(window.window_id());
    }
    fn destroyed_window(&mut self, _: XwmId, window: X11Surface) {
        self.x11_remove(window.window_id());
    }
    fn configure_request(
        &mut self,
        _: XwmId,
        window: X11Surface,
        _: Option<i32>,
        _: Option<i32>,
        _: Option<u32>,
        _: Option<u32>,
        _: Option<Reorder>,
    ) {
        // Tiled geometry belongs to Grafito; respond with current geometry.
        if !window.is_override_redirect() {
            if let Err(e) = window.configure(None) {
                eprintln!("GRAFITO_X11_CONFIGURE_ERROR {e}");
            }
        }
    }
    fn configure_notify(
        &mut self,
        _: XwmId,
        _: X11Surface,
        _: Rectangle<i32, Logical>,
        _: Option<u32>,
    ) {
    }
    fn resize_request(&mut self, _: XwmId, _: X11Surface, _: u32, _: ResizeEdge) {}
    fn move_request(&mut self, _: XwmId, _: X11Surface, _: u32) {}
    fn disconnected(&mut self, _: XwmId) {
        let ids: Vec<_> = self
            .windows
            .iter()
            .filter_map(|w| w.window.x11_surface().map(|x| x.window_id()))
            .collect();
        for id in ids {
            self.x11_remove(id);
        }
        self.x11.close = None;
        self.x11.disconnected = true;
        eprintln!("GRAFITO_X11_DISCONNECTED");
    }
}

impl X11State {
    /// Called outside the event callback after dropping the XWayland event loop.
    pub fn connection(&self) -> Option<(String, std::path::PathBuf)> {
        if self.wm.is_none() || self.close.is_none() || self.disconnected || self.start_error.is_some() {
            return None;
        }
        self.auth.as_ref().map(|a| (format!(":{DISPLAY}"), a.file()))
    }
    pub fn finish_disconnect(&mut self, dh: &DisplayHandle) {
        self.close = None;
        if let Some(socket)=self.wm_socket.take(){let _=socket.shutdown(std::net::Shutdown::Both);}
        self.wm = None;
        self.auth = None;
        if let Some(shell) = self.shell.as_ref() {
            dh.disable_global::<State>(shell.global());
        }
        self.disconnected = false;
        eprintln!("GRAFITO_X11_CLEANED_NATIVE_STILL_RUNNING");
    }
    /// Enqueue only; never wait for the X server on the compositor thread.
    pub fn request_close(&mut self, id: u64, window: &X11Surface) -> bool {
        if !window.alive() || !window.is_mapped() {
            return false;
        }
        let Some(queue) = self.close.as_mut() else {
            return false;
        };
        let xid = window.window_id();
        match queue.request(id, xid) {
            Submit::Queued => {
                self.last_close = None;
                eprintln!("GRAFITO_X11_CLOSE_QUEUED id={id} xid={xid}");
                true
            }
            Submit::Duplicate => {
                eprintln!("GRAFITO_X11_CLOSE_DUPLICATE id={id}");
                true
            }
            Submit::Full | Submit::Offline => {
                eprintln!("GRAFITO_X11_CLOSE_QUEUE_REJECT id={id}");
                false
            }
        }
    }
    pub fn poll_close(&mut self) {
        let Some(queue) = self.close.as_mut() else {
            return;
        };
        for report in queue.drain() {
            match &report.outcome {
                Outcome::Sent => eprintln!(
                    "GRAFITO_X11_CLOSE_REQUEST xid={} ms={}",
                    report.xid, report.elapsed_ms
                ),
                Outcome::Unsupported => eprintln!(
                    "GRAFITO_X11_CLOSE_UNSUPPORTED xid={} ms={}",
                    report.xid, report.elapsed_ms
                ),
                other => eprintln!(
                    "GRAFITO_X11_CLOSE_RESULT xid={} outcome={other:?} ms={}",
                    report.xid, report.elapsed_ms
                ),
            }
            self.last_close = Some(report);
        }
    }
}
#[derive(Default)]
pub struct InputProbe {
    stage: u8,
    ready: Option<std::time::Duration>,
}
impl InputProbe {
    pub fn done(&self) -> bool {
        self.stage == 6
    }
    pub fn step(
        &mut self,
        state: &mut State,
        capture: &Path,
        elapsed: std::time::Duration,
    ) -> Result<()> {
        use smithay::utils::SERIAL_COUNTER;
        use std::time::Duration;
        use ultra_compositor_core::{
            controls::{DesktopAction, WindowAction},
            input::InputEvent,
        };
        if self.stage == 3 {
            if let Some(report) = state.x11.last_close.take() {
                if report.outcome != Outcome::Unsupported {
                    return Err(
                        format!("unexpected first close outcome {:?}", report.outcome).into(),
                    );
                }
                self.stage = 4;
                eprintln!("GRAFITO_X11_CLOSE_REFUSED_SAFELY");
            }
            return Ok(());
        }
        if self.stage == 5 {
            if let Some(report) = state.x11.last_close.take() {
                if report.outcome != Outcome::Sent {
                    return Err(
                        format!("unexpected armed close outcome {:?}", report.outcome).into(),
                    );
                }
                self.stage = 6;
                eprintln!("GRAFITO_X11_INPUT_PROBE_DONE");
            }
            return Ok(());
        }
        let Some(x) = state
            .windows
            .iter()
            .find(|w| w.window.x11_surface().is_some_and(|x| x.is_mapped()))
            .and_then(|w| state.layout.iter().find(|p| p.id == w.id))
        else {
            return Ok(());
        };
        let r = x.rect;
        let (px, py) = (r.x() + r.width() / 2, r.y() + r.height() / 2);
        let since = elapsed.saturating_sub(*self.ready.get_or_insert(elapsed));
        let time = elapsed.as_millis() as u32;
        match self.stage {
            0 if since >= Duration::from_millis(350) => {
                if !state.route_input(
                    InputEvent::Move {
                        x: px as i32,
                        y: py as i32,
                    },
                    time,
                ) {
                    return Err("X11 motion failed".into());
                }
                for pressed in [true, false] {
                    if !state.route_input(
                        InputEvent::Button {
                            code: 0x110,
                            pressed,
                        },
                        time,
                    ) {
                        return Err("X11 button failed".into());
                    }
                }
                self.stage = 1;
            }
            1 if since >= Duration::from_millis(600) => {
                for pressed in [true, false] {
                    if !state.route_input(InputEvent::Key { code: 30, pressed }, time) {
                        return Err("X11 key failed".into());
                    }
                }
                self.stage = 2;
            }
            2 if capture.with_file_name("x11-input.ok").is_file() => {
                if !state.action(
                    DesktopAction::Window(WindowAction::Close),
                    SERIAL_COUNTER.next_serial(),
                ) {
                    return Err("first close did not queue".into());
                }
                self.stage = 3;
            }
            4 if capture.with_file_name("x11-armed.ok").is_file() => {
                if !state.action(
                    DesktopAction::Window(WindowAction::Close),
                    SERIAL_COUNTER.next_serial(),
                ) {
                    return Err("WM_DELETE request failed".into());
                }
                self.stage = 5;
            }
            _ => {}
        }
        Ok(())
    }
}

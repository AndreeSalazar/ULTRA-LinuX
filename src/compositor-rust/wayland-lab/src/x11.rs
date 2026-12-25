// SPDX-License-Identifier: GPL-2.0-only
//! Optional, isolated XWayland laboratory. No host DISPLAY changes,
//! no abstract X11 socket, clipboard bridge or production login.
use super::{Result, State, Surface, MAX_WINDOWS};
use smithay::{
    desktop::Window,
    reexports::{
        calloop::EventLoop,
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
    pub start_error: Option<String>,
}
impl X11State {
    pub fn new(dh: &DisplayHandle, enabled: bool) -> Self {
        Self {
            shell: enabled.then(|| XWaylandShellState::new::<State>(dh)),
            wm: None,
            start_error: None,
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
pub fn start(dh: &DisplayHandle) -> Result<EventLoop<'static, State>> {
    let loop_ = EventLoop::<State>::try_new()?;
    let handle = loop_.handle();
    let (server, client) = XWayland::spawn(
        dh,
        None,
        [
            ("LIBGL_ALWAYS_SOFTWARE", "1"),
            ("MESA_SHADER_CACHE_DISABLE", "true"),
            ("XWAYLAND_NO_GLAMOR", "1"),
            (
                "__EGL_VENDOR_LIBRARY_FILENAMES",
                "/usr/share/glvnd/egl_vendor.d/50_mesa.json",
            ),
        ],
        false,
        Stdio::null(),
        Stdio::inherit(),
        |_| (),
    )?;
    let inner = handle.clone();
    handle
        .insert_source(server, move |event, _, state| match event {
            XWaylandEvent::Ready {
                x11_socket,
                display_number,
            } => match X11Wm::start_wm(inner.clone(), x11_socket, client.clone()) {
                Ok(wm) => {
                    state.x11.wm = Some(wm);
                    eprintln!("GRAFITO_X11_READY DISPLAY=:{display_number}");
                }
                Err(e) => state.x11.start_error = Some(format!("XWM startup failed: {e}")),
            },
            XWaylandEvent::Error => state.x11.start_error = Some("XWayland startup failed".into()),
        })
        .map_err(|e| e.error)?;
    Ok(loop_)
}
impl State {
    fn x11_remove(&mut self, xid: u32) {
        if let Some(i) = self
            .windows
            .iter()
            .position(|w| w.window.x11_surface().is_some_and(|x| x.window_id() == xid))
        {
            let w = self.windows.remove(i);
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
        eprintln!("GRAFITO_X11_DISCONNECTED");
    }
}

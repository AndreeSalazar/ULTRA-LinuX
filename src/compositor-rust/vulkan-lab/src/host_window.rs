// SPDX-License-Identifier: GPL-2.0-only
//! Bounded native Wayland client window, isolated from compositor/KMS.
use crate::{Res, H, W};
use std::ffi::c_void;
#[cfg(all(target_os = "linux", feature = "wayland-present"))]
mod linux {
    use super::*;
    use std::time::{Duration, Instant};
    use wayland_client::{
        delegate_noop,
        globals::{registry_queue_init, GlobalListContents},
        protocol::{wl_callback, wl_compositor, wl_registry, wl_surface},
        Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    };
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
    #[derive(Default)]
    struct State {
        configured: bool,
        closed: bool,
        frame_done: bool,
        width: u32,
        height: u32,
    }
    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }
    delegate_noop!(State: ignore wl_compositor::WlCompositor);
    delegate_noop!(State: ignore wl_surface::WlSurface);
    impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
        fn event(
            _: &mut Self,
            wm: &xdg_wm_base::XdgWmBase,
            e: xdg_wm_base::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_wm_base::Event::Ping { serial } = e {
                wm.pong(serial);
            }
        }
    }
    impl Dispatch<xdg_surface::XdgSurface, ()> for State {
        fn event(
            st: &mut Self,
            s: &xdg_surface::XdgSurface,
            e: xdg_surface::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_surface::Event::Configure { serial } = e {
                s.ack_configure(serial);
                st.configured = true;
            }
        }
    }
    impl Dispatch<xdg_toplevel::XdgToplevel, ()> for State {
        fn event(
            st: &mut Self,
            _: &xdg_toplevel::XdgToplevel,
            e: xdg_toplevel::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match e {
                xdg_toplevel::Event::Close => st.closed = true,
                xdg_toplevel::Event::Configure { width, height, .. } => {
                    if width > 0 && height > 0 {
                        st.width = width as u32;
                        st.height = height as u32;
                    }
                }
                _ => {}
            }
        }
    }
    impl Dispatch<wl_callback::WlCallback, ()> for State {
        fn event(
            st: &mut Self,
            _: &wl_callback::WlCallback,
            e: wl_callback::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_callback::Event::Done { .. } = e {
                st.frame_done = true;
            }
        }
    }
    pub struct Window {
        conn: Connection,
        queue: EventQueue<State>,
        state: State,
        surface: wl_surface::WlSurface,
        shell: xdg_surface::XdgSurface,
        top: xdg_toplevel::XdgToplevel,
        wm: xdg_wm_base::XdgWmBase,
    }
    impl Window {
        pub fn open() -> Res<Self> {
            let conn = Connection::connect_to_env()?;
            let (globals, queue) = registry_queue_init::<State>(&conn)?;
            let qh = queue.handle();
            let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 1..=4, ())?;
            let wm: xdg_wm_base::XdgWmBase = globals.bind(&qh, 1..=3, ())?;
            let surface = compositor.create_surface(&qh, ());
            let shell = wm.get_xdg_surface(&surface, &qh, ());
            let top = shell.get_toplevel(&qh, ());
            top.set_title("Grafito Vulkan - laboratorio nativo".into());
            top.set_app_id("org.ultra.grafito.vulkan.lab".into());
            top.set_min_size(W as i32, H as i32);
            top.set_max_size(W as i32, H as i32);
            surface.commit();
            let mut win = Self {
                conn,
                queue,
                state: State {
                    width: W,
                    height: H,
                    ..State::default()
                },
                surface,
                shell,
                top,
                wm,
            };
            let deadline = Instant::now() + Duration::from_secs(5);
            while !win.state.configured && !win.state.closed && Instant::now() < deadline {
                win.pump(50)?;
            }
            if !win.state.configured || win.state.closed {
                return Err("xdg configure timeout or window closed".into());
            }
            println!(
                "GRAFITO_WSI_XDG_CONFIGURE size={}x{}",
                win.state.width, win.state.height
            );
            Ok(win)
        }
        pub fn handles(&self) -> Res<(*mut c_void, *mut c_void)> {
            let display: *mut c_void = self.conn.backend().display_ptr().cast();
            let surface: *mut c_void = self.surface.id().as_ptr().cast();
            if display.is_null() || surface.is_null() {
                return Err("missing native Wayland pointer".into());
            }
            Ok((display, surface))
        }
        pub fn size(&self) -> (u32, u32) {
            (self.state.width, self.state.height)
        }
        pub fn request_frame(&mut self) -> Res<()> {
            if self.state.closed {
                return Err("Wayland window closed".into());
            }
            self.state.frame_done = false;
            self.surface.frame(&self.queue.handle(), ());
            self.conn.flush()?;
            Ok(())
        }
        pub fn wait_frame(&mut self) -> Res<()> {
            let deadline = Instant::now() + Duration::from_secs(4);
            while !self.state.frame_done && !self.state.closed && Instant::now() < deadline {
                self.pump(50)?;
            }
            if !self.state.frame_done {
                return Err("Wayland frame callback timeout".into());
            }
            Ok(())
        }
        pub fn hold(&mut self, ms: u32) -> Res<()> {
            let deadline = Instant::now() + Duration::from_millis(ms as u64);
            while !self.state.closed && Instant::now() < deadline {
                self.pump(25)?;
            }
            Ok(())
        }
        fn pump(&mut self, ms: i64) -> Res<()> {
            self.queue.dispatch_pending(&mut self.state)?;
            self.conn.flush()?;
            if let Some(guard) = self.queue.prepare_read() {
                let fd = guard.connection_fd();
                let mut p = [rustix::event::PollFd::new(
                    &fd,
                    rustix::event::PollFlags::IN,
                )];
                let timeout = rustix::event::Timespec {
                    tv_sec: 0,
                    tv_nsec: ms * 1_000_000,
                };
                if rustix::event::poll(&mut p, Some(&timeout))? > 0 {
                    guard.read()?;
                }
            }
            self.queue.dispatch_pending(&mut self.state)?;
            Ok(())
        }
    }
    impl Drop for Window {
        fn drop(&mut self) {
            self.top.destroy();
            self.shell.destroy();
            self.surface.destroy();
            self.wm.destroy();
            let _ = self.conn.flush();
        }
    }
}
#[cfg(all(target_os = "linux", feature = "wayland-present"))]
pub use linux::Window;
#[cfg(not(all(target_os = "linux", feature = "wayland-present")))]
pub struct Window;
#[cfg(not(all(target_os = "linux", feature = "wayland-present")))]
impl Window {
    pub fn open() -> Res<Self> {
        Err("native Wayland requires Linux build with --features wayland-present".into())
    }
    pub fn handles(&self) -> Res<(*mut c_void, *mut c_void)> {
        Err("no Wayland support".into())
    }
    pub fn size(&self) -> (u32, u32) {
        (W, H)
    }
    pub fn request_frame(&mut self) -> Res<()> {
        Err("no Wayland support".into())
    }
    pub fn wait_frame(&mut self) -> Res<()> {
        Err("no Wayland support".into())
    }
    pub fn hold(&mut self, _: u32) -> Res<()> {
        Err("no Wayland support".into())
    }
}

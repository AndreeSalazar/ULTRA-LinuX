// SPDX-License-Identifier: GPL-2.0-only
//! Optional, isolated XWayland laboratory. No host DISPLAY changes,
//! no abstract X11 socket or production login. Explicit focused text clipboard bridge.
use super::close_worker::{probe_dri3, CloseQueue, Outcome, Report, SocketIdentity, Submit};
use super::xauth::{AuthSession, DISPLAY};
use super::{Result, State, Surface, MAX_WINDOWS};
use smithay::{
    desktop::Window,
    reexports::{
        calloop::{EventLoop, RegistrationToken},
        wayland_server::{protocol::wl_surface::WlSurface, DisplayHandle},
    },
    utils::{Logical, Rectangle},
    wayland::{xwayland_shell::{XWaylandShellHandler, XWaylandShellState},
        selection::{SelectionTarget,SelectionSource,data_device::{clear_data_device_selection,
            current_data_device_selection_userdata,request_data_device_client_selection,set_data_device_selection}}},
    xwayland::{
        xwm::{Reorder, ResizeEdge, WmWindowProperty, WmWindowType, XwmId},
        X11Surface, X11Wm, XWayland, XWaylandEvent, XwmHandler,
    },
};
use std::{os::unix::fs::PermissionsExt, path::Path, process::Stdio};

/// No clipboard bytes in Grafito state; only bounded text MIME metadata and
/// generation. Native data control remains denied to XWayland itself.
#[derive(Default)]
pub(super) struct ClipboardBridge {
    generation:u64,
    imported:Option<(XwmId,u64)>,
    native_mimes:Option<Vec<String>>,
}
fn text_mimes(mimes:Vec<String>)->Vec<String>{
    ["text/plain;charset=utf-8","text/plain"].iter().filter(|mime|mimes.iter().any(|s|s==**mime)).map(|s|s.to_string()).collect()
}
impl ClipboardBridge {
    fn advance(&mut self)->Option<u64>{
        self.imported=None;
        self.generation=self.generation.checked_add(1)?;
        Some(self.generation)
    }
}

pub struct X11State {
    shell: Option<XWaylandShellState>,
    wm: Option<X11Wm>,
    clipboard_loop:Option<smithay::reexports::calloop::LoopHandle<'static,State>>,
    // A duplicate of our private XWM Unix endpoint, solely for shutdown.
    wm_socket: Option<std::os::unix::net::UnixStream>,
    pub start_error: Option<String>,
    close: Option<CloseQueue>,
    last_close: Option<Report>,
    auth: Option<AuthSession>,
    ready: bool,
    accel_probe: Option<std::sync::mpsc::Receiver<std::result::Result<bool,String>>>,
    pub disconnected: bool,
    // Restore only the compositor-selected replacement after XWayland has
    // consumed withdrawal/leave; never a repeating focus-grab loop.
    deferred_focus: Option<(u64,std::time::Instant)>,
}
impl X11State {
    pub fn new(dh: &DisplayHandle, enabled: bool) -> Self {
        Self {
            shell: enabled.then(|| XWaylandShellState::new::<State>(dh)),
            wm: None,
            clipboard_loop:None,
            wm_socket:None,
            start_error: None,
            close: None,
            last_close: None,
            auth: None,
            ready:false,
            accel_probe:None,
            disconnected: false,
            deferred_focus:None,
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
        let result=self.loop_.dispatch(timeout,state);
        if result.is_ok(){state.x11_restore_pending_focus();}
        result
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
    start_at_profile(dh,state,runtime,launcher,false)
}
/// Keep software forcing strictly in the known-safe recovery path.
fn render_env(accelerated:bool)->Vec<(std::ffi::OsString,std::ffi::OsString)>{
    if accelerated {vec![]} else {
        vec![
            ("LIBGL_ALWAYS_SOFTWARE".into(),"1".into()),
            ("MESA_SHADER_CACHE_DISABLE".into(),"true".into()),
            ("XWAYLAND_NO_GLAMOR".into(),"1".into()),
            ("__EGL_VENDOR_LIBRARY_FILENAMES".into(),"/usr/share/glvnd/egl_vendor.d/50_mesa.json".into()),
        ]
    }
}
pub(super) fn start_at_profile(dh: &DisplayHandle, state: &mut X11State, runtime: &Path, launcher: Option<&Path>, accelerated:bool) -> Result<X11Loop> {
    let auth = AuthSession::prepare(runtime, launcher)?;
    let path = auth.path_env()?;
    let cookie = auth.cookie();
    let loop_ = EventLoop::<State>::try_new()?;
    let handle = loop_.handle();
    let mut env=render_env(accelerated);
    env.extend([
        (std::ffi::OsString::from("PATH"),path),
        ("GRAFITO_X11_LAUNCH".into(),"1".into()),
        ("XDG_RUNTIME_DIR".into(),runtime.as_os_str().to_owned()),
    ]);
    eprintln!("GRAFITO_X11_ROUTE_REQUEST mode={} sync=implicit",if accelerated{"dri3_candidate"}else{"software"});
    let (server, client) = XWayland::spawn(
        dh,
        Some(DISPLAY),
        env,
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
                    state.x11.clipboard_loop=inner.upgrade();
                    state.publish_native_clipboard();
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
                    if accelerated {
                        match SocketIdentity::capture(display_number).and_then(|socket|probe_dri3(socket,cookie)) {
                            Ok(rx)=>state.x11.accel_probe=Some(rx),
                            Err(e)=>state.x11.start_error=Some(format!("DRI3 probe startup: {e}")),
                        }
                    } else { state.x11.publish_ready(false); }
                }
                Err(e) => state.x11.start_error = Some(format!("XWM startup failed: {e}")),
            },
            XWaylandEvent::Error => state.x11.start_error = Some("XWayland startup failed".into()),
        })
        .map_err(|e| e.error)?;
    Ok(X11Loop{loop_,server:Some(token)})
}
impl State {
    // Smithay 0.7 does not expose the requesting XID in the selection callback.
    // This is a server-level boundary (ordinary legacy X11 trust model), not
    // isolation between clients of the same authenticated X server.
    fn clipboard_x_focus(&self,xwm:XwmId)->bool{
        if !self.x11.ready||self.x11.disconnected||self.x11.wm.as_ref().is_none_or(|w|w.id()!=xwm){return false;}
        let Some(super::KeyboardFocus::X11(x))=self.seat.get_keyboard().and_then(|k|k.current_focus()) else{return false;};
        x.xwm_id()==Some(xwm)&&x.is_mapped()&&self.x11_id(x.window_id()).is_some_and(|id|
            self.policy.focused()==Some(id)&&self.layout.iter().any(|p|p.id==id))
    }
    fn publish_native_clipboard(&mut self){
        if let Some(wm)=self.x11.wm.as_mut(){
            if wm.new_selection(SelectionTarget::Clipboard,self.clipboard_bridge.native_mimes.clone()).is_err(){
                eprintln!("GRAFITO_X11_CLIPBOARD_PUBLISH_FAIL");
            }
        }
    }
    pub(super) fn native_clipboard_changed(&mut self,target:SelectionTarget,source:Option<SelectionSource>){
        if target!=SelectionTarget::Clipboard{return;}
        self.clipboard_bridge.advance();
        self.clipboard_bridge.native_mimes=source.map(|s|text_mimes(s.mime_types())).filter(|m|!m.is_empty());
        self.publish_native_clipboard();
    }
    pub(super) fn screenshot_x11_offer(&mut self){
        // Invalidate any previous X proxy; advertise only this PNG, not old text.
        self.drop_x11_clipboard();
        self.clipboard_bridge.native_mimes=Some(vec![super::capture_clipboard::PNG.into()]);
        self.publish_native_clipboard();
    }
    pub(super) fn drop_x11_clipboard(&mut self){
        let old=self.clipboard_bridge.imported.take();
        if let Some((_,generation))=old {
            if current_data_device_selection_userdata(&self.seat).is_some_and(|u|matches!(&*u,super::capture_clipboard::Selection::X11(g) if *g==generation)){
                clear_data_device_selection(&self.display_handle,&self.seat);
            }
        }
        self.clipboard_bridge.advance();
    }
    pub(super) fn x11_clipboard_send(&mut self,target:SelectionTarget,mime:String,fd:std::os::fd::OwnedFd,generation:u64){
        if target!=SelectionTarget::Clipboard||text_mimes(vec![mime.clone()]).is_empty(){return;}
        let Some((xwm,active_generation))=self.clipboard_bridge.imported else{return;};
        if active_generation!=generation||self.x11.disconnected||!self.x11.ready{return;}
        // This is an already-authorized X selection offered to Wayland. Its
        // origin need not retain keyboard focus when the user pastes elsewhere.
        if let (Some(wm),Some(handle))=(self.x11.wm.as_mut(),self.x11.clipboard_loop.clone()){
            if wm.id()==xwm&&wm.send_selection(target,mime,fd,handle).is_err(){eprintln!("GRAFITO_X11_CLIPBOARD_READ_FAIL");}
        }
    }
    fn x11_id(&self, xid: u32) -> Option<u64> {
        self.windows.iter().find(|w| w.window.x11_surface().is_some_and(|x|
            x.window_id()==xid || x.mapped_window_id()==Some(xid))).map(|w|w.id)
    }
    /// Only synchronize the actual selected, visible window. A late association
    /// or request from another workspace must never steal the active keyboard.
    fn x11_focus_current(&mut self, raise_xwm: bool) {
        let selected = self.policy.focused().and_then(|id| self.windows.iter()
            .find(|w| w.id==id && self.layout.iter().any(|p|p.id==id)))
            .map(|w|w.window.clone());
        if selected.as_ref().and_then(Window::x11_surface).is_some_and(|x|!x.is_mapped()) {
            // XWaylandShell surface_associated will retry after the surface exists.
            return;
        }
        let focus = selected.as_ref().and_then(super::KeyboardFocus::for_window);
        if let Some(window)=selected {
            self.space.raise_element(&window,true);
            if raise_xwm {
                if let Some(x)=window.x11_surface() {
                    if let Some(wm)=self.x11.wm.as_mut() {
                        if let Err(e)=wm.raise_window(x) {eprintln!("GRAFITO_X11_RAISE_ERROR {e}");}
                    }
                }
            }
        }
        if let Some(kbd)=self.seat.get_keyboard(){
            if kbd.current_focus()!=focus {
                kbd.set_focus(self,focus,smithay::utils::SERIAL_COUNTER.next_serial());
            }
        }
        self.policy.invalidate_output();
    }
    /// XWayland's UnmapNotify handler calls us before discarding the
    /// withdrawn wl_surface. Its subsequent keyboard leave/revert must finish
    /// before selecting the replacement X client, or the X server can reset
    /// input focus even though the Wayland seat already names that client.
    fn x11_restore_pending_focus(&mut self) {
        if self.x11.disconnected {self.x11.deferred_focus=None;return;}
        let Some((id,when))=self.x11.deferred_focus else{return;};
        if std::time::Instant::now()<when{return;}
        self.x11.deferred_focus=None;
        if self.policy.focused()!=Some(id)||!self.layout.iter().any(|p|p.id==id){return;}
        let target=self.windows.iter().find(|w|w.id==id).and_then(|w|super::KeyboardFocus::for_window(&w.window));
        let Some(target@super::KeyboardFocus::X11(_))=target else{return;};
        if let Some(kbd)=self.seat.get_keyboard(){
            let current=kbd.current_focus();
            // Do not override a different explicit keyboard target (for
            // example a layer surface). Re-enter only this same selected X11.
            if current.as_ref().is_some_and(|v|v!=&target){return;}
            if current.is_some(){kbd.set_focus(self,None,smithay::utils::SERIAL_COUNTER.next_serial());}
        }
        self.x11_focus_current(true);
        eprintln!("GRAFITO_X11_RESTORED_FOCUS id={id}");
    }
    /// Keep EWMH state aligned with the actual compositor policy (including its
    /// shortcuts); an inactive workspace keeps its own fullscreen state.
    pub(super) fn x11_sync_properties(&self) {
        for w in &self.windows {
            let Some(x)=w.window.x11_surface() else {continue};
            let Some((ws,minimized,_))=self.policy.dock_window(w.id) else {continue};
            if !x.alive() {continue;}
            let active=ws==self.policy.active();
            let focused=active && self.policy.focused()==Some(w.id) && self.layout.iter().any(|p|p.id==w.id);
            let maximized=self.policy.is_maximized(w.id);
            if active {
                let fullscreen=self.policy.fullscreen_root()==Some(w.id);
                if x.is_fullscreen()!=fullscreen {
                    if let Err(e)=x.set_fullscreen(fullscreen){eprintln!("GRAFITO_X11_FULLSCREEN_STATE_ERROR {e}");}
                }
            }
            if x.is_maximized()!=maximized {
                if let Err(e)=x.set_maximized(maximized){eprintln!("GRAFITO_X11_MAXIMIZE_STATE_ERROR {e}");}
            }
            if x.is_minimized()!=minimized {
                if let Err(e)=x.set_suspended(minimized){eprintln!("GRAFITO_X11_MINIMIZE_STATE_ERROR {e}");}
            }
            if x.is_activated()!=focused {
                if let Err(e)=x.set_activated(focused){eprintln!("GRAFITO_X11_ACTIVATION_STATE_ERROR {e}");}
            }
        }
    }
    fn x11_fullscreen(&mut self, window:&X11Surface, enabled:bool) {
        let Some(id)=self.x11_id(window.window_id()) else {return;};
        if self.policy.set_fullscreen(id,enabled).is_ok() {
            self.reflow();
            self.x11_focus_current(true);
            eprintln!("GRAFITO_X11_FULLSCREEN id={id} enabled={}",self.policy.fullscreen_root()==Some(id));
        }
    }
    pub(super) fn clear_x11_windows(&mut self) {
        let ids: Vec<_> = self.windows.iter().filter_map(|w| w.window.x11_surface().map(|x|x.window_id())).collect();
        for id in ids { self.x11_remove(id); }
        self.x11.deferred_focus=None;
    }
    fn x11_remove(&mut self, xid: u32) {
        if let Some(i) = self
            .windows
            .iter()
            .position(|w| w.window.x11_surface().is_some_and(|x| x.window_id() == xid))
        {
            let removed_id=self.windows[i].id;
            let before=self.policy.focused();
            let before_keyboard=self.seat.get_keyboard().and_then(|kbd|kbd.current_focus());
            let mut restore=before==Some(removed_id);
            if let Some(kbd) = self.seat.get_keyboard() {
                if kbd.current_focus().is_some_and(
                    |focus| matches!(focus,super::KeyboardFocus::X11(x) if x.window_id()==xid),
                ) {
                    restore=true;
                    kbd.set_focus(self, None, smithay::utils::SERIAL_COUNTER.next_serial());
                }
            }
            let w = self.windows.remove(i);
            if let Some(queue) = &self.x11.close {
                queue.cancel(w.id);
            }
            self.space.unmap_elem(&w.window);
            let unmap=self.policy.unmap(w.id);
            self.reflow();
            let after=self.policy.focused();
            let keyboard=self.seat.get_keyboard().and_then(|kbd|kbd.current_focus());
            let pending=after.filter(|id|self.layout.iter().any(|p|p.id==*id))
                .and_then(|id|self.windows.iter().find(|w|w.id==id)
                    .and_then(|w|super::KeyboardFocus::for_window(&w.window).map(|target|(id,target))));
            eprintln!("GRAFITO_X11_UNMAP_FOCUS id={removed_id} ws={} before={before:?} after={after:?} keyboard_before={before_keyboard:?} keyboard_after={keyboard:?} visible={} result={unmap:?}",
                self.policy.active().number(),self.layout.len());
            match pending {
                Some((id,target@super::KeyboardFocus::X11(_))) if keyboard.as_ref().is_none_or(|v|v==&target) && (restore||keyboard.is_none())=>{
                    self.x11.deferred_focus=Some((id,std::time::Instant::now()+std::time::Duration::from_millis(50)));
                    eprintln!("GRAFITO_X11_RESTORE_DEFERRED id={id}");
                }
                Some((_,target)) if restore && keyboard.as_ref().is_none_or(|v|v==&target)=>self.x11_focus_current(true),
                None if restore && keyboard.is_none()=>self.x11_focus_current(false),
                _=>{}
            }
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
        if self.x11_id(window.window_id()).is_some_and(|id|self.policy.focused()==Some(id)) {
            self.x11_focus_current(false);
        }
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
        let initial_parent=window.is_transient_for().and_then(|xid|self.x11_id(xid));
        let workspace=initial_parent.and_then(|p|self.policy.dock_window(p).map(|v|v.0)).unwrap_or(self.policy.active());
        let old_focus=self.policy.focused();
        let initial_fullscreen=window.is_fullscreen();
        let initial_maximized=window.is_maximized();
        if self.policy.map(id, workspace).is_err() {
            return;
        }
        self.next_id = next;
        self.windows.push(Surface {
            id,
            window: Window::new_x11_window(window.clone()),
            server_decoration:false,initial_window_positioned:false,
        });
        if initial_parent.is_some(){let _=self.policy.set_parent(id,initial_parent);}
        if initial_maximized{let _=self.policy.set_maximized(id,true);}
        // EWMH permits the fullscreen state on the initial, withdrawn window.
        if initial_fullscreen{let _=self.policy.set_fullscreen(id,true);}
        // Notifications/tooltips do not pull focus from the active app.
        if matches!(window.window_type(),Some(WmWindowType::Notification|WmWindowType::Tooltip)){
            if let Some(old)=old_focus{let _=self.policy.focus(old);}
        }
        self.reflow();
        if let Err(e) = window.set_mapped(true) {
            eprintln!("GRAFITO_X11_MAP_ERROR {e}");
            self.x11_remove(xid);
            return;
        }
        self.policy.invalidate_output();
        eprintln!("GRAFITO_X11_MAP id={id} xid={xid}");
    }
    fn map_window_notify(&mut self, _: XwmId, window:X11Surface){
        // The XWM's client list is populated here, so it is safe to mirror
        // the raised compositor window in _NET_CLIENT_LIST_STACKING.
        if self.x11_id(window.window_id()).is_some_and(|id|self.policy.focused()==Some(id)){
            self.x11_focus_current(true);
        }
    }
    fn property_notify(&mut self, _:XwmId, window:X11Surface, property:WmWindowProperty){
        if property!=WmWindowProperty::TransientFor{return;}
        let Some(id)=self.x11_id(window.window_id())else{return;};
        let parent=window.is_transient_for().and_then(|xid|self.x11_id(xid));
        // A late transient relation follows the parent's workspace without
        // switching the workspace or moving an unrelated parent family.
        if let Some(target)=parent.and_then(|p|self.policy.dock_window(p).map(|v|v.0)){
            if self.policy.dock_window(id).is_some_and(|v|v.0!=target){
                if self.policy.set_parent(id,None).is_err()||self.policy.move_window(id,target).is_err(){return;}
            }
        }
        if self.policy.set_parent(id,parent).is_ok(){self.reflow();self.x11_focus_current(false);}
    }
    fn fullscreen_request(&mut self,_:XwmId,window:X11Surface){self.x11_fullscreen(&window,true);}
    fn unfullscreen_request(&mut self,_:XwmId,window:X11Surface){self.x11_fullscreen(&window,false);}
    fn maximize_request(&mut self,_:XwmId,window:X11Surface){
        if let Some(id)=self.x11_id(window.window_id()){
            if self.policy.set_maximized(id,true).is_ok(){self.reflow();self.x11_focus_current(true);}
        }
    }
    fn unmaximize_request(&mut self,_:XwmId,window:X11Surface){
        if let Some(id)=self.x11_id(window.window_id()){
            if self.policy.set_maximized(id,false).is_ok(){self.reflow();self.x11_focus_current(false);}
        }
    }
    fn minimize_request(&mut self,_:XwmId,window:X11Surface){
        if let Some(id)=self.x11_id(window.window_id()){
            if self.policy.minimize(id).is_ok(){self.reflow();self.x11_focus_current(true);}
        }
    }
    fn unminimize_request(&mut self,_:XwmId,window:X11Surface){
        if let Some(id)=self.x11_id(window.window_id()){
            if self.policy.focus(id).is_ok(){self.reflow();self.x11_focus_current(true);}
        }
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
    fn allow_selection_access(&mut self,xwm:XwmId,target:SelectionTarget)->bool{
        target==SelectionTarget::Clipboard&&self.clipboard_bridge.native_mimes.is_some()&&self.clipboard_x_focus(xwm)
    }
    fn send_selection(&mut self,xwm:XwmId,target:SelectionTarget,mime:String,fd:std::os::fd::OwnedFd){
        if !self.allow_selection_access(xwm,target)||!self.clipboard_bridge.native_mimes.as_ref().is_some_and(|m|m.contains(&mime)){return;}
        if mime==super::capture_clipboard::PNG {
            let image=current_data_device_selection_userdata(&self.seat).and_then(|u|match &*u{
                super::capture_clipboard::Selection::Screenshot(image)=>Some(image.clone()),_=>None,
            });
            if let Some(image)=image{image.serve(fd);}
            return;
        }
        if request_data_device_client_selection(&self.seat,mime,fd).is_err(){eprintln!("GRAFITO_WL_CLIPBOARD_READ_FAIL");}
    }
    fn new_selection(&mut self,xwm:XwmId,target:SelectionTarget,mimes:Vec<String>){
        if target!=SelectionTarget::Clipboard{return;}
        // Any new X owner makes our earlier X proxy invalid. Never retain an
        // old offer pointing to a new unauthorized owner.
        self.drop_x11_clipboard();
        if !self.clipboard_x_focus(xwm){self.publish_native_clipboard();return;}
        let mimes=text_mimes(mimes);
        if mimes.is_empty(){return;}
        let Some(generation)=self.clipboard_bridge.advance()else{return;};
        self.clipboard_bridge.native_mimes=None;
        self.clipboard_epoch=self.clipboard_epoch.wrapping_add(1);
        self.clipboard_bridge.imported=Some((xwm,generation));
        set_data_device_selection(&self.display_handle,&self.seat,mimes,super::capture_clipboard::Selection::X11(generation));
        eprintln!("GRAFITO_X11_CLIPBOARD_IMPORTED");
    }
    fn cleared_selection(&mut self,xwm:XwmId,target:SelectionTarget){
        if target==SelectionTarget::Clipboard&&self.clipboard_bridge.imported.is_some_and(|(id,_)|id==xwm){
            self.drop_x11_clipboard();
        }
    }
    fn disconnected(&mut self, _: XwmId) {
        self.drop_x11_clipboard();
        self.x11.clipboard_loop=None;
        let ids: Vec<_> = self
            .windows
            .iter()
            .filter_map(|w| w.window.x11_surface().map(|x| x.window_id()))
            .collect();
        for id in ids {
            self.x11_remove(id);
        }
        self.x11.close = None;
        self.x11.deferred_focus=None;
        self.x11.disconnected = true;
        eprintln!("GRAFITO_X11_DISCONNECTED");
    }
}

impl X11State {
    /// Called outside the event callback after dropping the XWayland event loop.
    pub(super) fn ready_sent(&self)->bool{self.ready}
    pub fn connection(&self) -> Option<(String, std::path::PathBuf)> {
        if !self.ready || self.wm.is_none() || self.close.is_none() || self.disconnected || self.start_error.is_some() {
            return None;
        }
        self.auth.as_ref().map(|a| (format!(":{DISPLAY}"), a.file()))
    }
    pub fn finish_disconnect(&mut self, dh: &DisplayHandle) {
        self.clipboard_loop=None;
        self.deferred_focus=None;
        self.close = None;
        self.accel_probe=None;
        self.ready=false;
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
    fn publish_ready(&mut self, accelerated:bool) {
        if let Err(e)=self.auth.as_mut().ok_or("X11 auth missing").and_then(|a|a.publish_ready().map_err(|_|"X11 ready marker failed")){
            self.start_error=Some(e.into());return;
        }
        self.ready=true;
        eprintln!("GRAFITO_X11_READY DISPLAY=:{DISPLAY}");
        eprintln!("GRAFITO_X11_AUTH_PRIVATE");
        eprintln!("GRAFITO_X11_ROUTE_READY mode={} actual_gpu_unverified={}",if accelerated{"dri3_candidate"}else{"software"},accelerated);
    }
    fn poll_accel(&mut self){
        use std::sync::mpsc::TryRecvError;
        let Some(rx)=self.accel_probe.as_ref()else{return;};
        let r=match rx.try_recv(){
            Ok(r)=>r,
            Err(TryRecvError::Empty)=>return,
            Err(TryRecvError::Disconnected)=>Err("probe disconnected".into()),
        };
        self.accel_probe=None;
        match r {
            Ok(true)=>self.publish_ready(true),
            Ok(false)=>self.start_error=Some("X11 DRI3/Present unavailable; software recovery".into()),
            Err(e)=>self.start_error=Some(format!("X11 DRI3 probe failed: {e}")),
        }
    }
    pub fn poll_close(&mut self) {
        self.poll_accel();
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

#[cfg(test)]
mod route_tests {
    use super::render_env;
    #[test] fn acceleration_does_not_inherit_forced_software_overrides(){
        let sw=render_env(false);
        assert!(sw.iter().any(|(k,v)|k=="XWAYLAND_NO_GLAMOR" && v=="1"));
        assert!(sw.iter().any(|(k,_)|k=="__EGL_VENDOR_LIBRARY_FILENAMES"));
        assert!(render_env(true).is_empty());
    }
}

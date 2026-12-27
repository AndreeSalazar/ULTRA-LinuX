// SPDX-License-Identifier: GPL-2.0-only
//! Bounded headless Wayland laboratory. Not a login session or hardware backend.
#![deny(unsafe_code)]
#[cfg(feature = "xwayland")]
mod close_worker;
#[cfg(feature = "egl")]
#[allow(unsafe_code)]
mod egl_backend;
mod focus;
mod capture_clipboard;
mod pointer_capture;
mod surface_protocol;
mod selection_protocol;
mod shell_protocol;
mod pixman_backend;
mod lab_runtime;
use selection_protocol::clipboard_helper;
use pixman_backend::{CpuPixman,RenderBackend};
pub use lab_runtime::run;
#[allow(unsafe_code)]
pub mod native;
#[cfg(feature = "xwayland")]
mod x11;
#[cfg(feature = "xwayland")]
mod xauth;
use focus::KeyboardFocus;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode;
use smithay::wayland::shell::xdg::decoration::{XdgDecorationHandler,XdgDecorationState};
use ultra_compositor_core::decoration::{Frame as DecorationFrame,Hit as DecorationHit};
use smithay::wayland::selection::{
    primary_selection::{PrimarySelectionState,PrimarySelectionHandler,set_primary_focus},
    wlr_data_control::{DataControlState,DataControlHandler}
};
use smithay::{
    backend::{
        allocator::Fourcc,
        input::{ButtonState, KeyState, Keycode},
        renderer::{
            damage::OutputDamageTracker, element::surface::WaylandSurfaceRenderElement,
            pixman::PixmanRenderer, utils::on_commit_buffer_handler, Bind, ExportMem, Offscreen,
        },
    },
    delegate_compositor, delegate_output, delegate_shm, delegate_xdg_shell,
    desktop::{layer_map_for_output, LayerSurface, Space, Window, WindowSurfaceType},
    input::{
        keyboard::FilterResult,
        pointer::{ButtonEvent, MotionEvent, CursorImageStatus},
        Seat, SeatHandler, SeatState,
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::wayland_server::{
        backend::{ClientData, ClientId, DisconnectReason},
        protocol::{wl_buffer, wl_output, wl_seat, wl_surface::WlSurface},
        Client, Display, DisplayHandle, ListeningSocket, Resource,
    },
    utils::{Logical, Point, Rectangle, Serial, Transform, SERIAL_COUNTER},
    wayland::{
        buffer::BufferHandler,
        compositor::{
            get_parent, is_sync_subsurface, with_states, CompositorClientState, CompositorHandler,
            CompositorState,
        },
        output::{OutputHandler, OutputManagerState},
        selection::{
            data_device::{
                set_data_device_focus, ClientDndGrabHandler, DataDeviceHandler, DataDeviceState,
                ServerDndGrabHandler,
            },
            SelectionHandler,
        },
        shell::wlr_layer::{
            Layer, LayerSurface as WlrLayerSurface, LayerSurfaceData, WlrLayerShellHandler,
            WlrLayerShellState,
        },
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
use ultra_compositor_core::{
    controls::{
        apply_window, AudioAction, DesktopAction, ShortcutDecision, Shortcuts, WindowEffect,
    },
    input::{InputEvent, InputRouter},
    Desktop, LayoutBuffer, Rect, MAX_WINDOWS,
};
const W: i32 = 1280;
const H: i32 = 720;
const LATENCY_SAMPLES: u32 = 24;
fn mono_ns() -> u128 {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    t.tv_sec as u128 * 1_000_000_000 + t.tv_nsec as u128
}
type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Default)]
struct ClientState {
    compositor: CompositorClientState,
    clipboard_helper: bool,
}
impl ClientState {
    fn from_stream(stream: &std::os::unix::net::UnixStream) -> Self {
        // Registry callbacks run under the Wayland backend lock. Cache peer
        // identity before insertion; never query DisplayHandle there.
        let clipboard_helper = rustix::net::sockopt::socket_peercred(stream).ok()
            .and_then(|c| std::fs::read_link(format!("/proc/{}/exe", rustix::process::Pid::as_raw(Some(c.pid)))).ok())
            .is_some_and(|p| p == std::path::Path::new("/usr/bin/wl-copy") || p == std::path::Path::new("/usr/bin/wl-paste"));
        Self { clipboard_helper, ..Self::default() }
    }
}
impl ClientData for ClientState {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}
struct Surface {
    id: u64,
    window: Window,
    server_decoration:bool,
    initial_window_positioned:bool,
}
struct State {
    seats: SeatState<State>,
    seat: Seat<State>,
    cursor_image: CursorImageStatus,
    _pointer_constraints:smithay::wayland::pointer_constraints::PointerConstraintsState,
    #[cfg(feature="xwayland")]
    clipboard_bridge: x11::ClipboardBridge,
    clipboard_epoch: u64,
    _relative_pointer:smithay::wayland::relative_pointer::RelativePointerManagerState,
    data_device: DataDeviceState,
    primary:PrimarySelectionState,
    data_control:DataControlState,
    client_drag:bool,
    display_handle: DisplayHandle,
    input: InputRouter,
    layout: LayoutBuffer,
    shortcuts: Shortcuts,
    drag:Option<(ultra_compositor_core::input::WindowDrag,ultra_compositor_core::Workspace)>,
    shm_epoch:u64,
    output_size:(i32,i32),
    suppressed_buttons:u8,
    decoration_press:Option<(u64,DecorationHit)>,
    _decoration:Option<XdgDecorationState>,
    audio: Option<std::sync::mpsc::SyncSender<AudioAction>>,
    compositor: CompositorState,
    shm: ShmState,
    dmabuf: smithay::wayland::dmabuf::DmabufState,
    dma_import: Option<Box<dyn FnMut(&smithay::backend::allocator::dmabuf::Dmabuf)->bool>>, 
    shell: XdgShellState,
    _output_manager: OutputManagerState,
    layer_shell: WlrLayerShellState,
    status_path: Option<std::path::PathBuf>,
    native_chrome: bool,
    #[cfg(feature = "xwayland")]
    x11: x11::X11State,
    policy: Desktop,
    windows: Vec<Surface>,
    next_id: u64,
    space: Space<Window>,
    commits: u64,
    frames: u64,
}
impl State {
    fn decoration_frame(&self,id:u64)->Option<DecorationFrame>{
        let w=self.windows.iter().find(|w|w.id==id)?;
        let p=self.layout.iter().find(|p|p.id==id)?;
        if !self.native_chrome||!w.server_decoration||p.fullscreen{return None;}
        DecorationFrame::new(p.rect)
    }
    fn client_rect(&self,id:u64,r:Rect)->Rect{
        self.decoration_frame(id).map_or(r,|f|f.body)
    }
    fn decoration_at(&self,pos:(i32,i32))->Option<(u64,DecorationHit)>{
        let point=Rect::new(u32::try_from(pos.0).ok()?,u32::try_from(pos.1).ok()?,1,1).ok()?;
        for w in self.space.elements().rev(){
            let Some(s)=self.windows.iter().find(|s|&s.window==w)else{continue};
            let Some(p)=self.layout.iter().find(|p|p.id==s.id)else{continue};
            if p.rect.contains(point){return self.decoration_frame(s.id)?.hit(pos.0,pos.1).map(|hit|(s.id,hit));}
        }
        None
    }
    fn decoration_action(&mut self,id:u64,hit:DecorationHit,serial:Serial)->bool{
        let Some(w)=self.windows.iter().find(|w|w.id==id).map(|w|w.window.clone())else{return false;};
        match hit{
            DecorationHit::Close=>{if let Some(top)=w.toplevel(){top.send_close();}},
            DecorationHit::Minimize=>{let _=self.policy.minimize(id);self.reflow();},
            DecorationHit::Maximize=>{let enabled=!self.policy.is_maximized(id);let _=self.policy.set_maximized(id,enabled);self.reflow();},
            _=>{}
        }
        let focus=self.policy.focused().and_then(|id|self.windows.iter().find(|w|w.id==id)).and_then(|w|KeyboardFocus::for_window(&w.window));
        if let Some(kbd)=self.seat.get_keyboard(){kbd.set_focus(self,focus,serial);}
        self.policy.invalidate_output();
        eprintln!("GRAFITO_DECORATION_ACTION id={id} action={hit:?}");
        true
    }
    fn top_layer_under(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        if let Some(output) = self.space.outputs().next() {
            let map = layer_map_for_output(output);
            for layer in [Layer::Overlay, Layer::Top] {
                if let Some(surface) = map.layer_under(layer, pos) {
                    if let Some(geo) = map.layer_geometry(surface) {
                        if let Some((s, p)) =
                            surface.surface_under(pos - geo.loc.to_f64(), WindowSurfaceType::ALL)
                        {
                            return Some((s, (p + geo.loc).to_f64()));
                        }
                    }
                }
            }
        }
        None
    }
    fn surface_under(&self,pos:Point<f64,Logical>)->Option<(WlSurface,Point<f64,Logical>)>{
        if let Some(layer)=self.top_layer_under(pos){return Some(layer);}
        if self.decoration_at((pos.x as i32,pos.y as i32)).is_some(){return None;}
        self.space
            .element_under(pos)
            .and_then(|(window, location)| {
                let id=self.windows.iter().find(|w|&w.window==window)?.id;
                let p=self.layout.iter().find(|p|p.id==id)?;
                let r=self.client_rect(id,p.rect);
                if pos.x < r.x() as f64 || pos.y < r.y() as f64 || pos.x >= (r.x()+r.width()) as f64 || pos.y >= (r.y()+r.height()) as f64 {return None;}
                window
                    .surface_under(pos - location.to_f64(), WindowSurfaceType::ALL)
                    .map(|(s, p)| (s, (p + location).to_f64()))
            })
    }
    fn route_input(&mut self, event: InputEvent, time: u32) -> bool {
        let Ok(output) = Rect::new(0, 0, self.output_size.0 as u32, self.output_size.1 as u32) else {
            return false;
        };
        let Ok(routed) =
            self.input
                .route_cached(event, &self.layout, self.policy.focused(), output)
        else {
            return false;
        };
        let pos: Point<f64, Logical> = (routed.pointer.0 as f64, routed.pointer.1 as f64).into();
        let serial = SERIAL_COUNTER.next_serial();
        match routed.event {
            InputEvent::Move { .. } => {
                if let Some((drag,space))=self.drag{
                    if self.policy.active()==space {
                        if let Some(area)=self.area(){if let Ok(r)=drag.geometry(routed.pointer,area){
                            if !self.layout.iter().any(|p|p.id==drag.id&&p.rect==r){
                                if self.policy.set_mode(drag.id,ultra_compositor_core::Mode::Floating(r)).is_ok(){self.reflow();}
                            }
                        }}
                    }
                    return true;
                }
                let Some(pointer) = self.seat.get_pointer() else {
                    return false;
                };
                let focus = self.surface_under(pos);
                pointer.motion(
                    self,
                    focus,
                    &MotionEvent {
                        location: pos,
                        serial,
                        time,
                    },
                );
                pointer.frame(self);
            }
            InputEvent::Button { code, pressed } => {
                let Some(pointer) = self.seat.get_pointer() else {
                    return false;
                };
                if self.drag.is_some_and(|(d,_)|d.button==code)&&!pressed{
                    self.drag=None;
                    let focus=self.surface_under(pos);
                    pointer.motion(self,focus,&MotionEvent{location:pos,serial,time});pointer.frame(self);
                    return true;
                }
                let (constrained,_)=self.pointer_capture();
                if constrained {
                    pointer.button(self,&ButtonEvent{button:code as u32,state:if pressed{ButtonState::Pressed}else{ButtonState::Released},serial,time});
                    pointer.frame(self);return true;
                }
                let mask=1u8<<(code-272);
                if code==272&&!pressed{
                    if let Some((id,hit))=self.decoration_press.take(){
                        self.suppressed_buttons&=!mask;
                        if self.decoration_at(routed.pointer)==Some((id,hit)){self.decoration_action(id,hit,serial);}
                        return true;
                    }
                }
                if !pressed&&self.suppressed_buttons&mask!=0{self.suppressed_buttons&=!mask;return true;}
                if self.drag.is_some(){if pressed{self.suppressed_buttons|=mask;}return true;}
                // Top layer interaction must not raise, drag, close or focus a window beneath it.
                if pressed&&!pointer.is_grabbed(){
                    if let Some(focus)=self.top_layer_under(pos){
                        pointer.motion(self,Some(focus),&MotionEvent{location:pos,serial,time});
                        pointer.button(self,&ButtonEvent{button:code as u32,state:ButtonState::Pressed,serial,time});
                        pointer.frame(self);return true;
                    }
                }
                if pressed&&code==272&&!pointer.is_grabbed(){
                    if let Some((id,hit))=self.decoration_at(routed.pointer){
                        let _=self.policy.focus(id);
                        let window=self.windows.iter().find(|w|w.id==id).map(|w|w.window.clone());
                        if let Some(w)=window{
                            self.space.raise_element(&w,true);
                            if let Some(kbd)=self.seat.get_keyboard(){kbd.set_focus(self,KeyboardFocus::for_window(&w),serial);}
                        }
                        if hit==DecorationHit::Move{
                            if let Some(p)=self.layout.iter().find(|p|p.id==id&&!p.fullscreen).copied(){
                                if !self.policy.is_maximized(id){
                                    if let Some(drag)=ultra_compositor_core::input::WindowDrag::new(id,272,routed.pointer,p.rect){
                                        if self.policy.set_mode(id,ultra_compositor_core::Mode::Floating(p.rect)).is_ok(){
                                            self.drag=Some((drag,self.policy.active()));self.reflow();return true;
                                        }
                                    }
                                }
                            }
                        }
                        self.suppressed_buttons|=mask;
                        if matches!(hit,DecorationHit::Minimize|DecorationHit::Maximize|DecorationHit::Close){self.decoration_press=Some((id,hit));}
                        self.policy.invalidate_output();
                        return true;
                    }
                }
                if pressed&&!pointer.is_grabbed()&&self.shortcuts.super_only()&&matches!(code,272|273){
                    let actual=self.space.element_under(pos).map(|(w,_)|w.clone());
                    if let Some(w)=actual{
                        let id=self.windows.iter().find(|s|s.window==w).map(|s|s.id);
                        if let Some(id)=id.filter(|id|Some(*id)==routed.target){
                            if let Some(placement)=self.layout.iter().find(|p|p.id==id&&!p.fullscreen).copied(){
                                if let Some(drag)=ultra_compositor_core::input::WindowDrag::new(id,code,routed.pointer,placement.rect){
                                    let _=self.policy.focus(id);
                                    if self.policy.set_mode(id,ultra_compositor_core::Mode::Floating(placement.rect)).is_ok(){
                                        self.drag=Some((drag,self.policy.active()));self.reflow();
                                        if let Some(kbd)=self.seat.get_keyboard(){kbd.set_focus(self,KeyboardFocus::for_window(&w),serial);}
                                        eprintln!("GRAFITO_DRAG_START id={id} button={code}");
                                        return true;
                                    }
                                }
                            }
                        }
                    }
                }
                if pressed && !pointer.is_grabbed() {
                    let actual = self.space.element_under(pos).map(|(w, _)| w.clone());
                    if let Some(actual) = actual {
                        if let Some(id) = self
                            .windows
                            .iter()
                            .find(|s| s.window == actual)
                            .map(|s| s.id)
                        {
                            if Some(id) != routed.target {
                                return false;
                            }
                            let _ = self.policy.focus(id);
                            self.space.raise_element(&actual, true);
                            if let Some(kbd) = self.seat.get_keyboard() {
                                let focused = KeyboardFocus::for_window(&actual);
                                kbd.set_focus(self, focused, serial);
                            }
                            for w in self.space.elements() {
                                if let Some(t) = w.toplevel() {
                                    t.send_pending_configure();
                                }
                            }
                        }
                    } else if let Some(kbd) = self.seat.get_keyboard() {
                        kbd.set_focus(self, None, serial);
                    }
                }
                // A stationary click after a new window maps must refresh stale
                // pointer focus, without emitting redundant absolute motion.
                if pressed&&!pointer.is_grabbed(){
                    let focus=self.surface_under(pos);
                    if pointer.current_focus().as_ref()!=focus.as_ref().map(|(surface,_)|surface){
                        pointer.motion(self,focus,&MotionEvent{location:pos,serial,time});
                    }
                }
                pointer.button(
                    self,
                    &ButtonEvent {
                        button: code as u32,
                        state: if pressed {
                            ButtonState::Pressed
                        } else {
                            ButtonState::Released
                        },
                        serial,
                        time,
                    },
                );
                pointer.frame(self);
            }
            InputEvent::Key { code, pressed } => {
                match self.shortcuts.feed(code, pressed) {
                    ShortcutDecision::Invoke(action) => return self.action(action, serial),
                    ShortcutDecision::Consume => return true,
                    ShortcutDecision::Reject => return false,
                    ShortcutDecision::Forward => {}
                }
                let Some(kbd) = self.seat.get_keyboard() else {
                    return false;
                };
                kbd.input::<(), _>(
                    self,
                    Keycode::new(code as u32 + 8),
                    if pressed {
                        KeyState::Pressed
                    } else {
                        KeyState::Released
                    },
                    serial,
                    time,
                    |_, _, _| FilterResult::Forward,
                );
            }
        }
        true
    }
    fn action(&mut self, action: DesktopAction, serial: Serial) -> bool {
        match action {
            DesktopAction::FocusDirection(dx,dy)=>{
                let Some(current)=self.policy.focused().and_then(|id|self.layout.iter().find(|p|p.id==id))else{return false;};
                let center=|r:Rect|(i64::from(r.x())*2+i64::from(r.width()),i64::from(r.y())*2+i64::from(r.height()));
                let (x,y)=center(current.rect);
                let target=self.layout.iter().filter(|p|p.id!=current.id).filter_map(|p|{
                    let(a,b)=center(p.rect);let forward=(a-x)*i64::from(dx)+(b-y)*i64::from(dy);
                    if forward<=0{return None;}
                    let cross=((a-x)*i64::from(dy)-(b-y)*i64::from(dx)).abs();
                    Some((forward+cross*2,p.id))
                }).min().map(|(_,id)|id);
                if let Some(id)=target{if self.policy.focus(id).is_ok(){self.reflow();let focus=self.windows.iter().find(|w|w.id==id).and_then(|w|KeyboardFocus::for_window(&w.window));if let Some(kbd)=self.seat.get_keyboard(){kbd.set_focus(self,focus,serial);}}}
                true
            }
            DesktopAction::ToggleFloating=>{
                if let Some(p)=self.policy.focused().and_then(|id|self.layout.iter().find(|p|p.id==id&&!p.fullscreen)).copied(){let _=self.policy.toggle_floating(p.id,p.rect);self.reflow();}
                true
            }
            DesktopAction::Window(command) => match apply_window(&mut self.policy, command) {
                Ok(WindowEffect::Changed) => {
                    self.reflow();
                    let focus = self
                        .policy
                        .focused()
                        .and_then(|id| self.windows.iter().find(|w| w.id == id))
                        .and_then(|w| KeyboardFocus::for_window(&w.window));
                    if let Some(kbd) = self.seat.get_keyboard() {
                        kbd.set_focus(self, focus, serial);
                    }
                    let ids: Vec<_> = self.layout.iter().map(|p| p.id).collect();
                    let full = self.layout.iter().any(|p| p.fullscreen);
                    eprintln!("GRAFITO_WINDOW action={command:?} active={} visible={} fullscreen={} ids={ids:?}",self.policy.active().number(),self.layout.len(),full);
                    true
                }
                Ok(WindowEffect::NoChange) => true,
                Ok(WindowEffect::CloseClient(id)) => {
                    let Some(w) = self.windows.iter().find(|w| w.id == id) else {
                        return false;
                    };
                    if let Some(top) = w.window.toplevel() {
                        top.send_close();
                        eprintln!("GRAFITO_CLOSE_REQUEST id={id}");
                        return true;
                    }
                    #[cfg(feature = "xwayland")]
                    if let Some(x) = w.window.x11_surface() {
                        return self.x11.request_close(id, x);
                    }
                    false
                }
                Err(_) => false,
            },
            DesktopAction::Audio(a) => {
                if let Some(sender) = self.audio.as_ref() {
                    if sender.try_send(a).is_ok() {
                        eprintln!("GRAFITO_AUDIO_QUEUED {a:?}");
                        true
                    } else {
                        eprintln!("GRAFITO_AUDIO_QUEUE_FULL");
                        false
                    }
                } else {
                    eprintln!("GRAFITO_AUDIO_NO_BACKEND");
                    true
                }
            }
            DesktopAction::OpenAudioPanel => {
                eprintln!("GRAFITO_AUDIO_PANEL_REQUEST");
                true
            }
        }
    }
    fn area(&self) -> Option<Rect> {
        let full = Rect::new(0, 0, self.output_size.0 as u32, self.output_size.1 as u32).ok()?;
        if self.policy.is_fullscreen() || self.policy.maximized_root().is_some() {
            return Some(full);
        }
        if self.native_chrome {
            let w=self.output_size.0 as u32;let h=self.output_size.1 as u32;
            return Rect::new(30*w/1280,54*h/720,1220*w/1280,568*h/720).ok();
        }
        if let Some(output) = self.space.outputs().next() {
            let zone = layer_map_for_output(output).non_exclusive_zone();
            if let (Ok(x), Ok(y), Ok(w), Ok(h)) = (
                u32::try_from(zone.loc.x),
                u32::try_from(zone.loc.y),
                u32::try_from(zone.size.w),
                u32::try_from(zone.size.h),
            ) {
                if let Ok(r) = Rect::new(x, y, w, h) {
                    if full.contains(r) {
                        return Some(r);
                    }
                }
            }
        }
        Some(full)
    }
    fn export_status(&self) {
        if let Some(path) = self.status_path.as_ref() {
            let layers = self
                .space
                .outputs()
                .next()
                .map(|o| layer_map_for_output(o).layers().count())
                .unwrap_or(0);
            let active = self.policy.active_window_count();
            let stacked = if self.policy.is_fullscreen() {
                0
            } else {
                active.saturating_sub(self.layout.len())
            };
            let json=format!("{{\"workspace\":{},\"windows\":{},\"active_windows\":{},\"visible\":{},\"stacked\":{},\"layers\":{},\"width\":{},\"height\":{}}}\n",
                self.policy.active().number(),self.windows.len(),active,self.layout.len(),stacked,layers,self.output_size.0,self.output_size.1);
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, json)
                .and_then(|_| std::fs::rename(tmp, path))
                .is_err()
            {
                eprintln!("GRAFITO_STATUS_WRITE_FAILED");
            }
        }
    }
    fn reflow(&mut self) {
        let Some(rect) = self.area() else { return };
        if self.policy.layout_into(rect, &mut self.layout).is_err() {
            eprintln!("GRAFITO_LAYOUT_REJECT");
            return;
        }
        // Real visibility follows the selected workspace/fullscreen; retain the client object.
        for window in &self.windows {
            if !self.layout.iter().any(|p| p.id == window.id) {
                self.space.unmap_elem(&window.window);
                window.window.set_activated(false);
                if let Some(top) = window.window.toplevel() {
                    if initial(top.wl_surface()) {
                        top.send_pending_configure();
                    }
                }
            }
        }
        for p in self.layout.iter() {
            let Some(w) = self.windows.iter().find(|w| w.id == p.id) else {
                continue;
            };
            let r = self.client_rect(p.id,p.rect);
            self.space
                .map_element(w.window.clone(), (r.x() as i32, r.y() as i32), p.focused);
            #[cfg(feature = "xwayland")]
            if let Some(x) = w.window.x11_surface() {
                let geometry = Rectangle::new(
                    (r.x() as i32, r.y() as i32).into(),
                    (r.width() as i32, r.height() as i32).into(),
                );
                if x.geometry() != geometry {
                    if let Err(e) = x.configure(geometry) {
                        eprintln!("GRAFITO_X11_CONFIGURE_ERROR {e}");
                    }
                }
            }
            if let Some(top) = w.window.toplevel() {
                top.with_pending_state(|s| {
                    s.size = Some((r.width() as i32, r.height() as i32).into());
                    if self.policy.maximized_root()==Some(p.id)&&!p.fullscreen {
                        s.states.set(xdg_toplevel::State::Maximized);
                    } else { s.states.unset(xdg_toplevel::State::Maximized); }
                    if p.fullscreen {
                        s.states.set(xdg_toplevel::State::Fullscreen);
                    } else {
                        s.states.unset(xdg_toplevel::State::Fullscreen);
                    }
                });
                if initial(top.wl_surface()) {
                    top.send_pending_configure();
                }
            }
        }
        self.release_hidden_constraint();
        #[cfg(feature="xwayland")]
        self.x11_sync_properties();
        self.export_status();
    }
}
fn window_surface(window: &Window) -> Option<WlSurface> {
    if let Some(top) = window.toplevel() {
        return Some(top.wl_surface().clone());
    }
    #[cfg(feature = "xwayland")]
    if let Some(x) = window.x11_surface() {
        return x.wl_surface();
    }
    None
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
#[cfg(feature = "xwayland")]
pub fn maybe_xwayland_launcher() -> Option<Result<()>> {
    xauth::is_launcher().then(xauth::launch)
}

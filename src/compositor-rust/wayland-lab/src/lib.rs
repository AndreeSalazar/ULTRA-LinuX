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
impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor
    }
    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        #[cfg(feature = "xwayland")]
        if let Some(x) = client.get_data::<smithay::xwayland::XWaylandClientData>() {
            return &x.compositor_state;
        }
        &client
            .get_data::<ClientState>()
            .expect("only lab clients admitted")
            .compositor
    }
    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        self.commits = self.commits.saturating_add(1);
        if matches!(&self.cursor_image,CursorImageStatus::Surface(cursor) if cursor==surface){
            self.policy.invalidate_output();
            return;
        }
        if is_sync_subsurface(surface) {
            return;
        }
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        if smithay::backend::renderer::utils::with_renderer_surface_state(&root,|s|s.buffer().is_some_and(|b|smithay::wayland::dmabuf::get_dmabuf(b).is_err())).unwrap_or(false){
            self.shm_epoch=self.shm_epoch.saturating_add(1);
        }
        let out = self.space.outputs().next().cloned();
        if let Some(output) = out {
            let mut map = layer_map_for_output(&output);
            if let Some(layer) = map
                .layer_for_surface(&root, WindowSurfaceType::TOPLEVEL)
                .cloned()
            {
                let configured = with_states(&root, |states| {
                    states
                        .data_map
                        .get::<LayerSurfaceData>()
                        .and_then(|d| d.lock().ok().map(|s| s.initial_configure_sent))
                        .unwrap_or(false)
                });
                let moved = map.arrange();
                if !configured {
                    layer.layer_surface().send_configure();
                }
                drop(map);
                if moved || !configured {
                    self.reflow();
                }
                self.policy.invalidate_output();
                return;
            }
        }
        if let Some(w) = self
            .windows
            .iter()
            .find(|w| window_surface(&w.window).as_ref() == Some(&root))
        {
            w.window.on_commit();
            if let Some(top) = w.window.toplevel() {
                if !initial(&root) {
                    top.send_configure();
                }
            }
            if self.layout.iter().any(|p| p.id == w.id) {
                self.policy.invalidate_output();
            }
        }
    }
}
impl BufferHandler for State {
    fn buffer_destroyed(&mut self, _: &wl_buffer::WlBuffer) {}
}
impl smithay::wayland::dmabuf::DmabufHandler for State {
    fn dmabuf_state(&mut self)->&mut smithay::wayland::dmabuf::DmabufState { &mut self.dmabuf }
    fn dmabuf_imported(&mut self,_:&smithay::wayland::dmabuf::DmabufGlobal,buffer:smithay::backend::allocator::dmabuf::Dmabuf,notifier:smithay::wayland::dmabuf::ImportNotifier){
        if self.dma_import.as_mut().is_some_and(|f|f(&buffer)){let _=notifier.successful::<State>();}else{notifier.failed();}
    }
}
smithay::delegate_dmabuf!(State);
impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }
}
impl OutputHandler for State {}
impl SeatHandler for State {
    type KeyboardFocus = KeyboardFocus;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;
    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seats
    }
    fn cursor_image(&mut self, _seat: &Seat<Self>, image: CursorImageStatus) {
        self.cursor_image=image;
        self.policy.invalidate_output();
    }
    fn focus_changed(&mut self, seat: &Seat<Self>, focus: Option<&KeyboardFocus>) {
        self.release_unfocused_constraint(focus);
        // Do not grant native Wayland clipboard focus to the X server.
        let client = focus
            .and_then(KeyboardFocus::native_surface)
            .and_then(|surface| self.display_handle.get_client(surface.id()).ok());
        set_primary_focus(&self.display_handle,seat,client.clone());
        set_data_device_focus(&self.display_handle, seat, client);
    }
}
impl SelectionHandler for State {
    // X selections carry their generation, captures carry the actual saved file.
    // Stale screenshot offers never accidentally read the newest image.
    type SelectionUserData = capture_clipboard::Selection;
    #[cfg(feature="xwayland")]
    fn new_selection(&mut self, target:smithay::wayland::selection::SelectionTarget,
                     source:Option<smithay::wayland::selection::SelectionSource>,_seat:Seat<Self>){
        self.native_clipboard_changed(target,source);
    }
    fn send_selection(&mut self,target:smithay::wayland::selection::SelectionTarget,
                      mime:String,fd:std::os::fd::OwnedFd,_seat:Seat<Self>,selection:&capture_clipboard::Selection){
        match selection {
            capture_clipboard::Selection::Screenshot(image)=>{
                if target==smithay::wayland::selection::SelectionTarget::Clipboard&&mime==capture_clipboard::PNG{image.serve(fd);}
            }
            #[cfg(feature="xwayland")]
            capture_clipboard::Selection::X11(generation)=>self.x11_clipboard_send(target,mime,fd,*generation),
        }
    }
}
impl DataDeviceHandler for State {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device
    }
}
impl ClientDndGrabHandler for State{
    fn started(&mut self,_:Option<smithay::reexports::wayland_server::protocol::wl_data_source::WlDataSource>,_:Option<WlSurface>,_:Seat<Self>){
        self.client_drag=true;self.policy.invalidate_output();eprintln!("GRAFITO_CLIENT_DND_START");
    }
    fn dropped(&mut self,_:Option<WlSurface>,validated:bool,_:Seat<Self>){
        self.client_drag=false;self.policy.invalidate_output();eprintln!("GRAFITO_CLIENT_DND_END validated={validated}");
    }
}
impl PrimarySelectionHandler for State{fn primary_selection_state(&self)->&PrimarySelectionState{&self.primary}}
impl DataControlHandler for State{fn data_control_state(&self)->&DataControlState{&self.data_control}}
smithay::delegate_primary_selection!(State);
smithay::delegate_data_control!(State);
/// Limit unfocused clipboard tooling to the installed wl-clipboard helpers.
/// This is session routing, not a privilege/security boundary against same-UID code.
fn clipboard_helper(client:&Client)->bool{
    client.get_data::<ClientState>().is_some_and(|data| data.clipboard_helper)
}
impl ServerDndGrabHandler for State {}
smithay::delegate_data_device!(State);
smithay::delegate_seat!(State);
impl smithay::wayland::tablet_manager::TabletSeatHandler for State {}
smithay::delegate_cursor_shape!(State);
impl State {
    fn configure_decoration(&mut self,top:ToplevelSurface,mode:DecorationMode){
        let mode=if self.native_chrome{mode}else{DecorationMode::ClientSide};
        if let Some(w)=self.windows.iter_mut().find(|w|window_surface(&w.window).as_ref()==Some(top.wl_surface())){
            w.server_decoration=mode==DecorationMode::ServerSide;
        }
        top.with_pending_state(|s|s.decoration_mode=Some(mode));
        self.reflow();self.policy.invalidate_output();
        if initial(top.wl_surface()){top.send_pending_configure();}
    }
}
impl XdgDecorationHandler for State{
    fn new_decoration(&mut self,top:ToplevelSurface){self.configure_decoration(top,DecorationMode::ServerSide);}
    fn request_mode(&mut self,top:ToplevelSurface,mode:DecorationMode){self.configure_decoration(top,mode);}
    fn unset_mode(&mut self,top:ToplevelSurface){self.configure_decoration(top,DecorationMode::ServerSide);}
}
smithay::delegate_xdg_decoration!(State);
impl XdgShellHandler for State {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.shell
    }
    fn parent_changed(&mut self,top:ToplevelSurface){
        let Some(id)=self.windows.iter().find(|w|window_surface(&w.window).as_ref()==Some(top.wl_surface())).map(|w|w.id)else{return;};
        let parent=top.parent().and_then(|p|self.windows.iter().find(|w|window_surface(&w.window).as_ref()==Some(&p)).map(|w|w.id));
        // XDG clients may assign the parent after creating the toplevel.
        if let Some(target)=parent.and_then(|p|self.policy.dock_window(p).map(|v|v.0)){
            if self.policy.dock_window(id).is_some_and(|v|v.0!=target){
                if self.policy.set_parent(id,None).is_err()||self.policy.move_window(id,target).is_err(){return;}
            }
        }
        if self.policy.set_parent(id,parent).is_ok(){
            self.reflow();
            let focus=self.policy.focused().and_then(|id|self.windows.iter().find(|w|w.id==id)).and_then(|w|KeyboardFocus::for_window(&w.window));
            if let Some(kbd)=self.seat.get_keyboard(){kbd.set_focus(self,focus,SERIAL_COUNTER.next_serial());}
            eprintln!("GRAFITO_TRANSIENT id={id} parent={parent:?}");
        }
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
        let initial_parent=top.parent().and_then(|p|self.windows.iter().find(|w|window_surface(&w.window).as_ref()==Some(&p)).map(|w|w.id));
        let workspace=initial_parent.and_then(|p|self.policy.dock_window(p).map(|v|v.0)).unwrap_or(self.policy.active());
        if self.policy.map(id, workspace).is_err() {
            top.send_close();
            return;
        }
        self.windows.push(Surface {
            id,
            window: Window::new_wayland_window(top),
            server_decoration:false,initial_window_positioned:false,
        });
        if initial_parent.is_some(){let _=self.policy.set_parent(id,initial_parent);}
        self.reflow();
        if initial_parent.is_some(){
            let focus=self.policy.focused().and_then(|id|self.windows.iter().find(|w|w.id==id)).and_then(|w|KeyboardFocus::for_window(&w.window));
            if let Some(kbd)=self.seat.get_keyboard(){kbd.set_focus(self,focus,SERIAL_COUNTER.next_serial());}
        }
        eprintln!("GRAFITO_MAP id={id}");
    }
    fn title_changed(&mut self,top:ToplevelSurface){
        let compact=with_states(top.wl_surface(),|st|st.data_map.get::<XdgToplevelSurfaceData>()
            .and_then(|a|a.lock().ok().map(|a|a.title.as_deref()==Some("Grafito / Configuración"))).unwrap_or(false));
        if compact&&self.native_chrome{
            if let Some(id)=self.windows.iter_mut().find(|w|!w.initial_window_positioned&&window_surface(&w.window).as_ref()==Some(top.wl_surface())).map(|w|{w.initial_window_positioned=true;w.id}){
                if let Some(area)=self.area(){
                    let width=area.width().min(1030);let height=area.height().min(760);
                    if let Ok(r)=Rect::new(area.x()+(area.width()-width)/2,area.y()+(area.height()-height)/2,width,height){
                        let _=self.policy.set_mode(id,ultra_compositor_core::Mode::Floating(r));self.reflow();
                    }
                }
            }
        }
        self.policy.invalidate_output();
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
            let focus=self.policy.focused().and_then(|id|self.windows.iter().find(|w|w.id==id)).and_then(|w|KeyboardFocus::for_window(&w.window));
            if let Some(kbd)=self.seat.get_keyboard(){kbd.set_focus(self,focus,SERIAL_COUNTER.next_serial());}
            eprintln!("GRAFITO_UNMAP id={}", w.id);
        }
    }
    fn maximize_request(&mut self, top: ToplevelSurface) {
        if let Some(id)=self.windows.iter().find(|w|window_surface(&w.window).as_ref()==Some(top.wl_surface())).map(|w|w.id){
            let _=self.policy.set_maximized(id,true);self.reflow();
        }
        top.send_pending_configure();
    }
    fn unmaximize_request(&mut self, top: ToplevelSurface) {
        if let Some(id)=self.windows.iter().find(|w|window_surface(&w.window).as_ref()==Some(top.wl_surface())).map(|w|w.id){
            let _=self.policy.set_maximized(id,false);self.reflow();
        }
        top.send_pending_configure();
    }
    fn fullscreen_request(&mut self, top: ToplevelSurface, _: Option<wl_output::WlOutput>) {
        if let Some(id)=self.windows.iter().find(|w| window_surface(&w.window).as_ref()==Some(top.wl_surface())).map(|w|w.id) {
            let _=self.policy.set_fullscreen(id,true); self.reflow();
        }
        top.send_pending_configure();
    }
    fn unfullscreen_request(&mut self, top: ToplevelSurface) {
        if let Some(id)=self.windows.iter().find(|w| window_surface(&w.window).as_ref()==Some(top.wl_surface())).map(|w|w.id) {
            let _=self.policy.set_fullscreen(id,false); self.reflow();
        }
        top.send_pending_configure();
    }
    fn minimize_request(&mut self, top:ToplevelSurface) {
        if let Some(id)=self.windows.iter().find(|w|window_surface(&w.window).as_ref()==Some(top.wl_surface())).map(|w|w.id) {
            let _=self.policy.minimize(id); self.reflow();
            let focus=self.policy.focused().and_then(|id|self.windows.iter().find(|w|w.id==id)).and_then(|w|KeyboardFocus::for_window(&w.window));
            if let Some(kbd)=self.seat.get_keyboard(){kbd.set_focus(self,focus,SERIAL_COUNTER.next_serial());}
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
impl WlrLayerShellHandler for State {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell
    }
    fn new_layer_surface(
        &mut self,
        surface: WlrLayerSurface,
        wl_output: Option<wl_output::WlOutput>,
        _: Layer,
        namespace: String,
    ) {
        let Some(output) = wl_output
            .as_ref()
            .and_then(Output::from_resource)
            .or_else(|| self.space.outputs().next().cloned())
        else {
            surface.send_close();
            return;
        };
        let mut map = layer_map_for_output(&output);
        if map.layers().count() >= 8 {
            surface.send_close();
            return;
        }
        if map
            .map_layer(&LayerSurface::new(surface, namespace.clone()))
            .is_ok()
        {
            eprintln!("GRAFITO_LAYER_MAP namespace={namespace}");
        }
        drop(map);
        self.reflow();
        self.policy.invalidate_output();
    }
    fn layer_destroyed(&mut self, surface: WlrLayerSurface) {
        let out = self.space.outputs().next().cloned();
        if let Some(output) = out {
            let mut map = layer_map_for_output(&output);
            let mapped = map
                .layers()
                .find(|l| l.layer_surface() == &surface)
                .cloned();
            if let Some(l) = mapped {
                map.unmap_layer(&l);
                eprintln!("GRAFITO_LAYER_UNMAP");
            }
            drop(map);
            self.reflow();
            self.policy.invalidate_output();
        }
    }
}
smithay::delegate_layer_shell!(State);

trait RenderBackend {
    fn render(&mut self, output: &Output, space: &Space<Window>) -> Result<Option<u64>>;
    fn capture(&mut self, capture: &std::path::Path) -> Result<()>;
}
struct CpuPixman {
    renderer: PixmanRenderer,
    damage: OutputDamageTracker,
    buffer: pixman::Image<'static, 'static>,
    initialized: bool,
}
impl CpuPixman {
    fn new(output: &Output) -> Result<Self> {
        let mut renderer = PixmanRenderer::new()?;
        let buffer = renderer.create_buffer(Fourcc::Abgr8888, (W, H).into())?;
        Ok(Self {
            renderer,
            damage: OutputDamageTracker::from_output(output),
            buffer,
            initialized: false,
        })
    }
}
impl RenderBackend for CpuPixman {
    fn render(&mut self, output: &Output, space: &Space<Window>) -> Result<Option<u64>> {
        let mut fb = self.renderer.bind(&mut self.buffer)?;
        // The same buffer is retained. Age=1 only after a successful initial render.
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
            usize::from(self.initialized),
            [space],
            &[],
            &mut self.damage,
            [0.055, 0.065, 0.075, 1.0],
        )?;
        result.sync.wait()?;
        let pixels = result.damage.map(|damage| {
            damage
                .iter()
                .map(|r| (r.size.w.max(0) as u64) * (r.size.h.max(0) as u64))
                .sum()
        });
        self.initialized = true;
        Ok(pixels)
    }
    fn capture(&mut self, capture: &std::path::Path) -> Result<()> {
        if !self.initialized {
            return Err("capture before first valid render".into());
        }
        let fb = self.renderer.bind(&mut self.buffer)?;
        let mapped = self.renderer.copy_framebuffer(
            &fb,
            Rectangle::from_size((W, H).into()),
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
#[cfg(feature = "xwayland")]
pub fn maybe_xwayland_launcher() -> Option<Result<()>> {
    xauth::is_launcher().then(xauth::launch)
}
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

// SPDX-License-Identifier: GPL-2.0-only
//! XDG toplevel y decoracion, popup y layer shell.
use super::*;

// Initial geometry only: matching a title never grants protocol or input privileges.
fn compact_panel_size(title:&str)->Option<(u32,u32)>{
    Some(match title{
        "Grafito / Configuración"=>(1024,744),
        "Grafito / Equipo"=>(1020,680),
        "Grafito / Controles"=>(860,510),
        "Grafito / Aplicaciones"=>(980,690),
        "Grafito / Juegos"=>(860,580),
        "Grafito / Escritorios"=>(780,550),
        "Grafito / Emoji y simbolos"=>(760,640),
        _=>return None,
    })
}
#[cfg(test)]
#[test]
fn compact_native_panels_not_ordinary_apps(){
    assert_eq!(compact_panel_size("Grafito / Configuración"),Some((1024,744)));
    assert_eq!(compact_panel_size("Grafito / Juegos"),Some((860,580)));
    assert_eq!(compact_panel_size("Grafito / Equipo"),Some((1020,680)));
    assert_eq!(compact_panel_size("Grafito / Controles"),Some((860,510)));
    assert_eq!(compact_panel_size("Grafito / Escritorios"),Some((780,550)));
    assert_eq!(compact_panel_size("Brave"),None);
    assert_eq!(compact_panel_size("GRAFITO • Editor Wayland"),None);
}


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
        let size=with_states(top.wl_surface(),|st|st.data_map.get::<XdgToplevelSurfaceData>()
            .and_then(|a|a.lock().ok().and_then(|a|{
                let title=a.title.as_deref().unwrap_or("");
                compact_panel_size(title).map(|size|(size,title=="Grafito / Controles"))
            })));
        if let Some(((want_w,want_h),right))=size.filter(|_|self.native_chrome){
            if let Some(id)=self.windows.iter_mut().find(|w|!w.initial_window_positioned&&window_surface(&w.window).as_ref()==Some(top.wl_surface())).map(|w|{w.initial_window_positioned=true;w.id}){
                if let Some(area)=self.area(){
                    let width=area.width().min(want_w);let height=area.height().min(want_h);
                    let x=area.x()+if right{area.width()-width}else{(area.width()-width)/2};
                    let y=area.y()+if right{0}else{(area.height()-height)/2};
                    if let Ok(r)=Rect::new(x,y,width,height){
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

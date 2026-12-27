// SPDX-License-Identifier: GPL-2.0-only
//! Seat, teclado y foco, seleccion, DnD y clipboard.
use super::*;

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
    fn new_selection(&mut self, target:smithay::wayland::selection::SelectionTarget,
                     source:Option<smithay::wayland::selection::SelectionSource>,_seat:Seat<Self>){
        if target==smithay::wayland::selection::SelectionTarget::Clipboard {
            self.clipboard_epoch=self.clipboard_epoch.wrapping_add(1);
        }
        #[cfg(feature="xwayland")]
        self.native_clipboard_changed(target,source);
        #[cfg(not(feature="xwayland"))]
        let _=source;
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
pub(super) fn clipboard_helper(client:&Client)->bool{
    client.get_data::<ClientState>().is_some_and(|data| data.clipboard_helper)
}
impl ServerDndGrabHandler for State {}
smithay::delegate_data_device!(State);
smithay::delegate_seat!(State);
impl smithay::wayland::tablet_manager::TabletSeatHandler for State {}
smithay::delegate_cursor_shape!(State);

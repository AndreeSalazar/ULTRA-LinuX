// SPDX-License-Identifier: GPL-2.0-only
//! Keyboard target keeps native Wayland and X11 focus separate.
use super::State;
use smithay::{
    backend::input::KeyState,
    desktop::Window,
    input::{
        keyboard::{KeyboardTarget, KeysymHandle, ModifiersState},
        Seat,
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{IsAlive, Serial},
    wayland::seat::WaylandFocus,
};
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq)]
pub enum KeyboardFocus {
    Wayland(WlSurface),
    #[cfg(feature = "xwayland")]
    X11(smithay::xwayland::X11Surface),
}
impl KeyboardFocus {
    pub fn for_window(w: &Window) -> Option<Self> {
        if let Some(top) = w.toplevel() {
            return Some(Self::Wayland(top.wl_surface().clone()));
        }
        #[cfg(feature = "xwayland")]
        if let Some(x) = w.x11_surface() {
            if x.is_mapped() && x.alive() {
                return Some(Self::X11(x.clone()));
            }
        }
        None
    }
    pub fn native_surface(&self) -> Option<&WlSurface> {
        match self {
            Self::Wayland(w) => Some(w),
            #[cfg(feature = "xwayland")]
            Self::X11(_) => None,
        }
    }
}
impl IsAlive for KeyboardFocus {
    fn alive(&self) -> bool {
        match self {
            Self::Wayland(w) => IsAlive::alive(w),
            #[cfg(feature = "xwayland")]
            Self::X11(x) => x.alive() && x.is_mapped(),
        }
    }
}
impl WaylandFocus for KeyboardFocus {
    fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        match self {
            Self::Wayland(w) => Some(Cow::Borrowed(w)),
            #[cfg(feature = "xwayland")]
            Self::X11(x) => x.wl_surface().map(Cow::Owned),
        }
    }
}
impl KeyboardTarget<State> for KeyboardFocus {
    fn enter(
        &self,
        seat: &Seat<State>,
        data: &mut State,
        keys: Vec<KeysymHandle<'_>>,
        serial: Serial,
    ) {
        match self {
            Self::Wayland(w) => KeyboardTarget::enter(w, seat, data, keys, serial),
            #[cfg(feature = "xwayland")]
            Self::X11(x) => KeyboardTarget::enter(x, seat, data, keys, serial),
        }
    }
    fn leave(&self, seat: &Seat<State>, data: &mut State, serial: Serial) {
        match self {
            Self::Wayland(w) => KeyboardTarget::leave(w, seat, data, serial),
            #[cfg(feature = "xwayland")]
            Self::X11(x) => KeyboardTarget::leave(x, seat, data, serial),
        }
    }
    fn key(
        &self,
        seat: &Seat<State>,
        data: &mut State,
        key: KeysymHandle<'_>,
        state: KeyState,
        serial: Serial,
        time: u32,
    ) {
        match self {
            Self::Wayland(w) => KeyboardTarget::key(w, seat, data, key, state, serial, time),
            #[cfg(feature = "xwayland")]
            Self::X11(x) => KeyboardTarget::key(x, seat, data, key, state, serial, time),
        }
    }
    fn modifiers(
        &self,
        seat: &Seat<State>,
        data: &mut State,
        modifiers: ModifiersState,
        serial: Serial,
    ) {
        match self {
            Self::Wayland(w) => KeyboardTarget::modifiers(w, seat, data, modifiers, serial),
            #[cfg(feature = "xwayland")]
            Self::X11(x) => KeyboardTarget::modifiers(x, seat, data, modifiers, serial),
        }
    }
}

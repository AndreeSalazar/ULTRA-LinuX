// SPDX-License-Identifier: GPL-2.0-only
//! Portable desktop commands and audio policy; OS adapters own devices and processes.
use crate::input::KEY_MAX;
use crate::{Desktop, Error, SnapPosition, WindowId, Workspace};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioAction {
    Raise,
    Lower,
    ToggleMute,
    Normal,
    Boost(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioState {
    pub percent: u16,
    pub muted: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioChange {
    None,
    Volume(u16),
    Mute(bool),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioError {
    InvalidLevel,
}

impl AudioState {
    pub fn new(percent: u16, muted: bool) -> Result<Self, AudioError> {
        if percent > 500 {
            return Err(AudioError::InvalidLevel);
        }
        Ok(Self { percent, muted })
    }
    /// Ordinary volume keys never newly enter extreme gain; a deliberate boost
    /// permits adjustment within the high range until reduced back to <=150.
    /// Changing gain never silently unmutes a muted stream.
    pub fn plan(self, action: AudioAction) -> Result<AudioChange, AudioError> {
        if self.percent > 500 {
            return Err(AudioError::InvalidLevel);
        }
        let level = match action {
            AudioAction::Raise => {
                self.percent
                    .saturating_add(5)
                    .min(if self.percent > 150 { 500 } else { 150 })
            }
            AudioAction::Lower => self.percent.saturating_sub(5),
            AudioAction::Normal => 100,
            AudioAction::Boost(n) if [125, 150, 200, 300, 400, 500].contains(&n) => n,
            AudioAction::Boost(_) => return Err(AudioError::InvalidLevel),
            AudioAction::ToggleMute => return Ok(AudioChange::Mute(!self.muted)),
        };
        Ok(if level == self.percent {
            AudioChange::None
        } else {
            AudioChange::Volume(level)
        })
    }
}

pub trait AudioBackend {
    type Error;
    fn observe(&mut self) -> Result<AudioState, Self::Error>;
    fn change(&mut self, change: AudioChange) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowAction {
    Switch(Workspace),
    MoveFocused(Workspace),
    Cycle { backward: bool },
    Snap(SnapPosition),
    Fullscreen,
    Close,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopAction {
    Window(WindowAction),
    Audio(AudioAction),
    OpenAudioPanel,
    FocusDirection(i8,i8),
    ToggleFloating,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutDecision {
    Forward,
    Consume,
    Invoke(DesktopAction),
    Reject,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowEffect {
    Changed,
    CloseClient(WindowId),
    NoChange,
}

/// Only keys belonging to an actual shortcut are consumed (including release).
/// Modifier state is independent of the Wayland/XKB adapter; numeric key contract
/// here maps Linux evdev codes, and a BMO input adapter can translate its own.
pub struct Shortcuts {
    held: [bool; KEY_MAX as usize + 1],
    captured: [bool; KEY_MAX as usize + 1],
}
impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            held: [false; KEY_MAX as usize + 1],
            captured: [false; KEY_MAX as usize + 1],
        }
    }
}
impl Shortcuts {
    pub fn super_only(&self)->bool{
        (self.held[125]||self.held[126])&&!self.held[42]&&!self.held[54]&&!self.held[56]&&!self.held[100]&&!self.held[29]&&!self.held[97]
    }
    pub fn feed(&mut self, code: u16, pressed: bool) -> ShortcutDecision {
        if code == 0 || code > KEY_MAX {
            return ShortcutDecision::Reject;
        }
        let ix = code as usize;
        if self.held[ix] == pressed {
            return if self.captured[ix] {
                ShortcutDecision::Consume
            } else {
                ShortcutDecision::Reject
            };
        }
        self.held[ix] = pressed;
        if !pressed {
            return if core::mem::replace(&mut self.captured[ix], false) {
                ShortcutDecision::Consume
            } else {
                ShortcutDecision::Forward
            };
        }
        let super_key = self.held[125] || self.held[126];
        let shift = self.held[42] || self.held[54];
        let alt = self.held[56] || self.held[100];
        let ctrl = self.held[29] || self.held[97];
        // Physical evdev codes, independent of NumLock/XKB symbol. Ordinary
        // keypad input with no Super modifier continues to reach applications.
        let keypad_number = match code {
            79..=81 => Some((code - 78) as u8), // KP1..3
            75..=77 => Some((code - 71) as u8), // KP4..6
            71..=73 => Some((code - 64) as u8), // KP7..9
            _ => None,
        };
        let workspace_number = if (2..=10).contains(&code) {
            Some((code - 1) as u8)
        } else if shift {
            keypad_number
        } else {
            None
        };
        let action = match code {
            115 => Some(DesktopAction::Audio(AudioAction::Raise)),
            114 => Some(DesktopAction::Audio(AudioAction::Lower)),
            113 => Some(DesktopAction::Audio(AudioAction::ToggleMute)),
            _ if super_key && !alt && !ctrl && !shift && keypad_number.is_some() => keypad_number
                .and_then(|n| SnapPosition::new(n).ok())
                .map(|p| DesktopAction::Window(WindowAction::Snap(p))),
            _ if super_key && !alt && !ctrl && workspace_number.is_some() => workspace_number
                .and_then(|n| Workspace::new(n).ok())
                .map(|w| {
                    DesktopAction::Window(if shift {
                        WindowAction::MoveFocused(w)
                    } else {
                        WindowAction::Switch(w)
                    })
                }),
            15 if alt && !super_key && !ctrl => Some(DesktopAction::Window(WindowAction::Cycle {
                backward: shift,
            })),
            105 if super_key&&!alt&&!ctrl&&!shift=>Some(DesktopAction::FocusDirection(-1,0)),
            106 if super_key&&!alt&&!ctrl&&!shift=>Some(DesktopAction::FocusDirection(1,0)),
            103 if super_key&&!alt&&!ctrl&&!shift=>Some(DesktopAction::FocusDirection(0,-1)),
            108 if super_key&&!alt&&!ctrl&&!shift=>Some(DesktopAction::FocusDirection(0,1)),
            47 if super_key&&ctrl&&!alt&&!shift=>Some(DesktopAction::ToggleFloating),
            16 if super_key && !alt && !ctrl && !shift => Some(DesktopAction::Window(WindowAction::Close)),
            62 if alt && !super_key && !ctrl && !shift => {
                Some(DesktopAction::Window(WindowAction::Close))
            }
            87 if super_key && !alt && !ctrl && !shift => {
                Some(DesktopAction::Window(WindowAction::Fullscreen))
            }
            30 if super_key && !alt && !ctrl && !shift => Some(DesktopAction::OpenAudioPanel),
            _ => None,
        };
        if let Some(a) = action {
            self.captured[ix] = true;
            ShortcutDecision::Invoke(a)
        } else {
            ShortcutDecision::Forward
        }
    }
    /// Call on device loss after the OS adapter has sent appropriate releases.
    pub fn reset(&mut self) {
        self.held.fill(false);
        self.captured.fill(false);
    }
}

pub fn apply_window(d: &mut Desktop, command: WindowAction) -> Result<WindowEffect, Error> {
    match command {
        WindowAction::Switch(workspace) => {
            let before = d.active();
            d.switch(workspace);
            Ok(if before == workspace {
                WindowEffect::NoChange
            } else {
                WindowEffect::Changed
            })
        }
        WindowAction::MoveFocused(workspace) => {
            if d.active() == workspace {
                return Ok(WindowEffect::NoChange);
            }
            if let Some(id) = d.focused() {
                d.move_window(id, workspace)?;
                Ok(WindowEffect::Changed)
            } else {
                Ok(WindowEffect::NoChange)
            }
        }
        WindowAction::Cycle { backward } => {
            let before = d.focused();
            let after = d.cycle(backward);
            Ok(if before == after {
                WindowEffect::NoChange
            } else {
                WindowEffect::Changed
            })
        }
        WindowAction::Snap(p) => Ok(if d.snap_focused(p)? {
            WindowEffect::Changed
        } else {
            WindowEffect::NoChange
        }),
        WindowAction::Fullscreen => {
            if let Some(id) = d.focused() {
                d.toggle_fullscreen(id)?;
                Ok(WindowEffect::Changed)
            } else {
                Ok(WindowEffect::NoChange)
            }
        }
        WindowAction::Close => Ok(d
            .focused()
            .map_or(WindowEffect::NoChange, WindowEffect::CloseClient)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ws(n: u8) -> Workspace {
        Workspace::new(n).unwrap()
    }
    #[test]
    fn explicit_boost_not_accidental() {
        let state = AudioState::new(150, true).unwrap();
        assert_eq!(state.plan(AudioAction::Raise), Ok(AudioChange::None));
        assert_eq!(
            state.plan(AudioAction::Boost(500)),
            Ok(AudioChange::Volume(500))
        );
        assert_eq!(
            state.plan(AudioAction::Boost(501)),
            Err(AudioError::InvalidLevel)
        );
        assert_eq!(
            AudioState::new(500, false)
                .unwrap()
                .plan(AudioAction::Raise),
            Ok(AudioChange::None)
        );
        assert_eq!(
            AudioState::new(500, false)
                .unwrap()
                .plan(AudioAction::Lower),
            Ok(AudioChange::Volume(495))
        );
    }
    #[test]
    fn mute_and_zero_are_independent() {
        let state = AudioState::new(0, true).unwrap();
        assert_eq!(state.plan(AudioAction::Lower), Ok(AudioChange::None));
        assert_eq!(
            state.plan(AudioAction::Normal),
            Ok(AudioChange::Volume(100))
        );
        assert_eq!(
            state.plan(AudioAction::ToggleMute),
            Ok(AudioChange::Mute(false))
        );
    }
    #[test]
    fn shortcut_press_release_consumed_only_on_matching_chord() {
        let mut s = Shortcuts::default();
        assert_eq!(s.feed(3, true), ShortcutDecision::Forward);
        assert_eq!(s.feed(3, false), ShortcutDecision::Forward);
        assert_eq!(s.feed(125, true), ShortcutDecision::Forward);
        assert_eq!(
            s.feed(3, true),
            ShortcutDecision::Invoke(DesktopAction::Window(WindowAction::Switch(ws(2))))
        );
        assert_eq!(s.feed(3, true), ShortcutDecision::Consume);
        assert_eq!(s.feed(125, false), ShortcutDecision::Forward);
        assert_eq!(s.feed(3, false), ShortcutDecision::Consume);
    }
    #[test]
    fn numpad_snap_chords_and_ordinary_input() {
        let keys = [79, 80, 81, 75, 76, 77, 71, 72, 73];
        for (i, key) in keys.iter().copied().enumerate() {
            let mut s = Shortcuts::default();
            assert_eq!(s.feed(key, true), ShortcutDecision::Forward);
            assert_eq!(s.feed(key, false), ShortcutDecision::Forward);
            s.feed(126, true);
            assert_eq!(
                s.feed(key, true),
                ShortcutDecision::Invoke(DesktopAction::Window(WindowAction::Snap(
                    SnapPosition::new((i + 1) as u8).unwrap()
                )))
            );
            assert_eq!(s.feed(key, false), ShortcutDecision::Consume);
            s.feed(42, true);
            assert_eq!(
                s.feed(key, true),
                ShortcutDecision::Invoke(DesktopAction::Window(WindowAction::MoveFocused(ws(
                    (i + 1) as u8
                ))))
            );
            assert_eq!(s.feed(key, false), ShortcutDecision::Consume);
            s.feed(29, true);
            assert_eq!(s.feed(key, true), ShortcutDecision::Forward);
            assert_eq!(s.feed(key, false), ShortcutDecision::Forward);
        }
    }
    #[test]
    fn shortcuts_move_and_media() {
        let mut s = Shortcuts::default();
        s.feed(125, true);
        s.feed(42, true);
        assert_eq!(
            s.feed(10, true),
            ShortcutDecision::Invoke(DesktopAction::Window(WindowAction::MoveFocused(ws(9))))
        );
        s.reset();
        assert_eq!(
            s.feed(115, true),
            ShortcutDecision::Invoke(DesktopAction::Audio(AudioAction::Raise))
        );
        assert_eq!(s.feed(115, false), ShortcutDecision::Consume);
        assert_eq!(s.feed(30, true), ShortcutDecision::Forward);
    }
    #[test]
    fn control_moves_and_returns_window_then_requests_close() {
        let mut d = Desktop::default();
        d.map(1, ws(1)).unwrap();
        d.map(2, ws(1)).unwrap();
        assert_eq!(
            apply_window(&mut d, WindowAction::MoveFocused(ws(2))),
            Ok(WindowEffect::Changed)
        );
        assert_eq!(d.focused(), Some(1));
        apply_window(&mut d, WindowAction::Switch(ws(2))).unwrap();
        assert_eq!(d.focused(), Some(2));
        apply_window(&mut d, WindowAction::Fullscreen).unwrap();
        let mut p = crate::LayoutBuffer::default();
        d.layout_into(crate::Rect::new(0, 0, 1280, 720).unwrap(), &mut p)
            .unwrap();
        assert!(p[0].fullscreen);
        assert_eq!(
            apply_window(&mut d, WindowAction::Close),
            Ok(WindowEffect::CloseClient(2))
        );
        assert_eq!(d.len(), 2); // close request, not killing application.
    }
}

#[cfg(test)]
mod desktop_standard_tests{
    use super::*;
    #[test]fn super_q_consumes_both_transitions(){
        let mut s=Shortcuts::default();
        assert_eq!(s.feed(16,true),ShortcutDecision::Forward);
        assert_eq!(s.feed(16,false),ShortcutDecision::Forward);
        s.feed(125,true);assert!(s.super_only());
        assert_eq!(s.feed(16,true),ShortcutDecision::Invoke(DesktopAction::Window(WindowAction::Close)));
        s.feed(125,false);assert_eq!(s.feed(16,false),ShortcutDecision::Consume);
    }
}

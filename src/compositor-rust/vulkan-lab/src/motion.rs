// SPDX-License-Identifier: GPL-2.0-only
//! Bounded event-time motion policy. No timer/thread or permanent animation.
pub const DOCK_MS: u32 = 160;
pub const PANEL_MS: u32 = 240;
pub const SHEEN_MS: u32 = 320;
#[derive(Clone, Copy, Debug)]
pub struct MotionFrame {
    pub panel_y: f32,
    pub opacity: f32,
    pub dock_lift: f32,
    pub sheen: f32,
    pub selected: bool,
}
fn clamp_time(ms: u32, duration: u32) -> f32 {
    (ms as f32 / duration as f32).clamp(0., 1.)
}
fn ease(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}
pub fn sample(ms: u32, reduced: bool) -> MotionFrame {
    if reduced || ms >= SHEEN_MS {
        return MotionFrame {
            panel_y: 0.,
            opacity: 1.,
            dock_lift: 0.,
            sheen: 0.,
            selected: true,
        };
    }
    let panel = ease(clamp_time(ms, PANEL_MS));
    let dock = clamp_time(ms, DOCK_MS);
    let l = if dock < 0.5 {
        ease(dock * 2.)
    } else {
        ease((1. - dock) * 2.)
    };
    let shine = clamp_time(ms, SHEEN_MS);
    MotionFrame {
        panel_y: 12. * (1. - panel),
        opacity: panel,
        dock_lift: 5. * l,
        sheen: 0.28 * 4. * shine * (1. - shine),
        selected: true,
    }
}
/// A consumer arms this once per action, samples by monotonic elapsed time,
/// and stops requesting frames immediately after the final state.
#[derive(Default)]
pub struct Track {
    armed: bool,
    last: Option<u32>,
    reduced: bool,
}
impl Track {
    pub fn start(&mut self, reduced: bool) {
        self.armed = true;
        self.last = None;
        self.reduced = reduced;
    }
    pub fn tick(&mut self, elapsed: u32) -> Option<MotionFrame> {
        if !self.armed {
            return None;
        }
        let t = elapsed.min(SHEEN_MS);
        if self.last.is_some_and(|last| t <= last) {
            return None;
        }
        self.last = Some(t);
        if self.reduced || t == SHEEN_MS {
            self.armed = false;
        }
        Some(sample(t, self.reduced))
    }
}
/// Client-driven shell animation. No internal ticker, at most 240 ms.
/// Duplicate/backwards samples are ignored; final state renders with no effect.
#[derive(Default)]
pub struct LiveTrack {
    active: bool,
    elapsed: u32,
}
impl LiveTrack {
    pub fn active(&self) -> bool {
        self.active
    }
    pub fn elapsed(&self) -> u32 {
        self.elapsed
    }
    pub fn cancel(&mut self) {
        self.active = false;
        self.elapsed = 0;
    }
    pub fn start(
        &mut self,
        before: &crate::shell_state::Shell,
        after: &crate::shell_state::Shell,
    ) -> Option<MotionFrame> {
        self.cancel();
        if after.reduced || after.gaming {
            return None;
        }
        let geometry = |s: &crate::shell_state::Shell| {
            s.layout_view()
                .into_iter()
                .map(|(w, r)| (w.app, r))
                .collect::<Vec<_>>()
        };
        let focus = |s: &crate::shell_state::Shell| s.window().filter(|w| w.shown).map(|w| w.app);
        self.active = before.active != after.active
            || before.panel != after.panel
            || before.window_menu != after.window_menu
            || focus(before) != focus(after)
            || geometry(before) != geometry(after);
        self.active.then(|| sample(0, false))
    }
    pub fn tick(&mut self, elapsed: u32) -> Option<Option<MotionFrame>> {
        if !self.active || elapsed <= self.elapsed || elapsed > PANEL_MS {
            return None;
        }
        self.elapsed = elapsed;
        if elapsed == PANEL_MS {
            self.active = false;
            return Some(None);
        }
        Some(Some(sample(elapsed, false)))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_track_is_bounded_and_reduced() {
        use crate::shell_state::{Event, Shell};
        let old = Shell::default();
        let mut new = old.clone();
        new.dispatch(Event::ToggleWindows);
        let mut t = LiveTrack::default();
        assert!(t.start(&old, &new).is_some() && t.active());
        assert!(t.tick(0).is_none());
        assert!(t.tick(80).unwrap().is_some());
        assert!(t.tick(70).is_none());
        assert!(t.tick(241).is_none());
        assert!(t.tick(240).unwrap().is_none());
        assert!(!t.active() && t.tick(240).is_none());
        new.reduced = true;
        assert!(t.start(&old, &new).is_none());
        new.reduced = false;
        new.gaming = true;
        assert!(t.start(&old, &new).is_none());
        let mut slider = old.clone();
        slider.volume = 90;
        assert!(t.start(&old, &slider).is_none());
    }
    #[test]
    fn bounded_and_idle() {
        let mut t = Track::default();
        assert!(t.tick(0).is_none());
        t.start(false);
        let first = t.tick(0).unwrap();
        assert_eq!(first.opacity, 0.);
        assert!(t.tick(0).is_none());
        let mid = t.tick(80).unwrap();
        assert!(mid.opacity > 0. && mid.opacity < 1. && mid.dock_lift <= 5.);
        assert!(t.tick(70).is_none());
        let last = t.tick(320).unwrap();
        assert_eq!(last.opacity, 1.);
        assert_eq!(last.sheen, 0.);
        for i in 321..1321 {
            assert!(t.tick(i).is_none());
        }
    }
    #[test]
    fn reduced_finishes_in_one() {
        let mut t = Track::default();
        t.start(true);
        let f = t.tick(0).unwrap();
        assert!(f.selected);
        assert_eq!(
            (f.panel_y, f.opacity, f.dock_lift, f.sheen),
            (0., 1., 0., 0.)
        );
        assert!(t.tick(1).is_none());
    }
}

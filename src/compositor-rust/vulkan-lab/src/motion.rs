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
#[cfg(test)]
mod tests {
    use super::*;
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

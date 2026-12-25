// SPDX-License-Identifier: GPL-2.0-only
//! Pure, bounded desktop policy; no Wayland, GPU or privileges in this layer.
#![forbid(unsafe_code)]

pub mod controls;
pub mod input;

pub const WORKSPACES: usize = 9;
pub const MAX_WINDOWS: usize = 256;
pub type WindowId = u64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    InvalidWorkspace,
    InvalidId,
    Duplicate,
    Missing,
    Capacity,
    Geometry,
    Inactive,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Workspace(u8);
impl Workspace {
    pub fn new(value: u8) -> Result<Self, Error> {
        if (1..=WORKSPACES as u8).contains(&value) {
            Ok(Self(value))
        } else {
            Err(Error::InvalidWorkspace)
        }
    }
    pub fn number(self) -> u8 {
        self.0
    }
    fn index(self) -> usize {
        (self.0 - 1) as usize
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rect {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}
impl Rect {
    pub fn new(x: u32, y: u32, width: u32, height: u32) -> Result<Self, Error> {
        if width == 0
            || height == 0
            || x.checked_add(width).is_none()
            || y.checked_add(height).is_none()
        {
            return Err(Error::Geometry);
        }
        Ok(Self {
            x,
            y,
            width,
            height,
        })
    }
    pub fn x(self) -> u32 {
        self.x
    }
    pub fn y(self) -> u32 {
        self.y
    }
    pub fn width(self) -> u32 {
        self.width
    }
    pub fn height(self) -> u32 {
        self.height
    }
    pub fn contains(self, other: Rect) -> bool {
        other.width > 0
            && other.height > 0
            && other.x >= self.x
            && other.y >= self.y
            && other
                .x
                .checked_add(other.width)
                .is_some_and(|v| v <= self.x + self.width)
            && other
                .y
                .checked_add(other.height)
                .is_some_and(|v| v <= self.y + self.height)
    }
    pub fn overlaps(self, other: Rect) -> bool {
        self.x < other.x + other.width
            && other.x < self.x + self.width
            && self.y < other.y + other.height
            && other.y < self.y + self.height
    }
    fn inset(self, gap: u32) -> Result<Self, Error> {
        let double = gap.checked_mul(2).ok_or(Error::Geometry)?;
        let width = self.width.checked_sub(double).ok_or(Error::Geometry)?;
        let height = self.height.checked_sub(double).ok_or(Error::Geometry)?;
        Self::new(self.x + gap, self.y + gap, width, height)
    }
    fn split(self, gap: u32) -> Result<(Self, Self), Error> {
        if self.width >= self.height {
            let span = self.width.checked_sub(gap).ok_or(Error::Geometry)?;
            let a = span / 2;
            let b = span - a;
            Ok((
                Self::new(self.x, self.y, a, self.height)?,
                Self::new(self.x + a + gap, self.y, b, self.height)?,
            ))
        } else {
            let span = self.height.checked_sub(gap).ok_or(Error::Geometry)?;
            let a = span / 2;
            let b = span - a;
            Ok((
                Self::new(self.x, self.y, self.width, a)?,
                Self::new(self.x, self.y + a + gap, self.width, b)?,
            ))
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Tiled,
    Floating(Rect),
}
#[derive(Clone, Copy, Debug)]
struct Window {
    id: WindowId,
    workspace: Workspace,
    mode: Mode,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Placement {
    pub id: WindowId,
    pub rect: Rect,
    pub focused: bool,
    pub fullscreen: bool,
}

/// One pending frame at most, regardless of how many changes arrive per cycle.
/// A backend will consume these invalidations after actual buffer/frame callbacks.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameGate {
    dirty: bool,
    serial: u64,
}
impl FrameGate {
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }
    pub fn pending(&self) -> bool {
        self.dirty
    }
    pub fn take(&mut self) -> Option<u64> {
        if !self.dirty {
            return None;
        }
        self.dirty = false;
        self.serial = self.serial.saturating_add(1);
        Some(self.serial)
    }
}

pub struct Desktop {
    active: Workspace,
    windows: Vec<Window>,
    focus: [Option<WindowId>; WORKSPACES],
    fullscreen: [Option<WindowId>; WORKSPACES],
    gate: FrameGate,
    gap: u32,
}
impl Default for Desktop {
    fn default() -> Self {
        Self {
            active: Workspace(1),
            windows: Vec::new(),
            focus: [None; WORKSPACES],
            fullscreen: [None; WORKSPACES],
            gate: FrameGate::default(),
            gap: 5,
        }
    }
}
impl Desktop {
    pub fn active(&self) -> Workspace {
        self.active
    }
    pub fn focused(&self) -> Option<WindowId> {
        self.focus[self.active.index()]
    }
    pub fn len(&self) -> usize {
        self.windows.len()
    }
    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }
    pub fn pending_frame(&self) -> bool {
        self.gate.pending()
    }
    pub fn take_frame(&mut self) -> Option<u64> {
        self.gate.take()
    }
    pub fn invalidate_output(&mut self) {
        self.gate.invalidate();
    }
    pub fn switch(&mut self, ws: Workspace) {
        if self.active != ws {
            self.active = ws;
            self.gate.invalidate();
        }
    }
    fn lookup(&self, id: WindowId) -> Result<usize, Error> {
        self.windows
            .iter()
            .position(|w| w.id == id)
            .ok_or(Error::Missing)
    }
    fn repair_focus(&mut self, ws: Workspace) {
        let i = ws.index();
        if self.fullscreen[i].is_some() {
            self.focus[i] = self.fullscreen[i];
        } else if !self.focus[i]
            .is_some_and(|id| self.windows.iter().any(|w| w.id == id && w.workspace == ws))
        {
            self.focus[i] = self
                .windows
                .iter()
                .rev()
                .find(|w| w.workspace == ws)
                .map(|w| w.id);
        }
    }
    pub fn map(&mut self, id: WindowId, ws: Workspace) -> Result<(), Error> {
        if id == 0 {
            return Err(Error::InvalidId);
        }
        if self.windows.iter().any(|w| w.id == id) {
            return Err(Error::Duplicate);
        }
        if self.windows.len() >= MAX_WINDOWS {
            return Err(Error::Capacity);
        }
        self.windows.push(Window {
            id,
            workspace: ws,
            mode: Mode::Tiled,
        });
        if self.fullscreen[ws.index()].is_none() {
            self.focus[ws.index()] = Some(id);
        }
        if ws == self.active {
            self.gate.invalidate();
        }
        Ok(())
    }
    pub fn unmap(&mut self, id: WindowId) -> Result<(), Error> {
        let i = self.lookup(id)?;
        let ws = self.windows.remove(i).workspace;
        if self.fullscreen[ws.index()] == Some(id) {
            self.fullscreen[ws.index()] = None;
        }
        self.repair_focus(ws);
        if ws == self.active {
            self.gate.invalidate();
        }
        Ok(())
    }
    pub fn focus(&mut self, id: WindowId) -> Result<(), Error> {
        let i = self.lookup(id)?;
        let ws = self.windows[i].workspace;
        if ws != self.active {
            return Err(Error::Inactive);
        }
        if self.fullscreen[ws.index()].is_some_and(|v| v != id) {
            return Err(Error::Inactive);
        }
        if self.focus[ws.index()] != Some(id) {
            self.focus[ws.index()] = Some(id);
            self.gate.invalidate();
        }
        Ok(())
    }
    pub fn cycle(&mut self, backward: bool) -> Option<WindowId> {
        let ws = self.active;
        if let Some(id) = self.fullscreen[ws.index()] {
            return Some(id);
        }
        let ids: Vec<_> = self
            .windows
            .iter()
            .filter(|w| w.workspace == ws)
            .map(|w| w.id)
            .collect();
        if ids.is_empty() {
            return None;
        }
        let next = match self
            .focused()
            .and_then(|id| ids.iter().position(|&v| v == id))
        {
            Some(i) if backward => (i + ids.len() - 1) % ids.len(),
            Some(i) => (i + 1) % ids.len(),
            None => 0,
        };
        let _ = self.focus(ids[next]);
        Some(ids[next])
    }
    pub fn move_window(&mut self, id: WindowId, target: Workspace) -> Result<(), Error> {
        let i = self.lookup(id)?;
        let source = self.windows[i].workspace;
        if source == target {
            return Ok(());
        }
        if self.fullscreen[source.index()] == Some(id) {
            self.fullscreen[source.index()] = None;
        }
        self.windows[i].workspace = target;
        self.repair_focus(source);
        if self.fullscreen[target.index()].is_none() {
            self.focus[target.index()] = Some(id);
        }
        if source == self.active || target == self.active {
            self.gate.invalidate();
        }
        Ok(())
    }
    pub fn set_mode(&mut self, id: WindowId, mode: Mode) -> Result<(), Error> {
        let i = self.lookup(id)?;
        if self.windows[i].mode != mode {
            self.windows[i].mode = mode;
            if self.windows[i].workspace == self.active {
                self.gate.invalidate();
            }
        }
        Ok(())
    }
    pub fn toggle_fullscreen(&mut self, id: WindowId) -> Result<(), Error> {
        let i = self.lookup(id)?;
        let ws = self.windows[i].workspace;
        if ws != self.active {
            return Err(Error::Inactive);
        }
        let n = ws.index();
        self.fullscreen[n] = if self.fullscreen[n] == Some(id) {
            None
        } else {
            Some(id)
        };
        self.focus[n] = Some(id);
        self.gate.invalidate();
        Ok(())
    }

    /// A deterministic split policy inspired by tiling, not a clone of Hyprland's
    /// internal dwindle implementation. Floating windows are clipped to output.
    pub fn placements(&self, output: Rect) -> Result<Vec<Placement>, Error> {
        let ws = self.active;
        if let Some(id) = self.fullscreen[ws.index()] {
            return Ok(vec![Placement {
                id,
                rect: output,
                focused: true,
                fullscreen: true,
            }]);
        }
        let mut tiled: Vec<WindowId> = Vec::new();
        let mut floating = Vec::new();
        for w in self.windows.iter().filter(|w| w.workspace == ws) {
            match w.mode {
                Mode::Tiled => tiled.push(w.id),
                Mode::Floating(r) => floating.push((w.id, r)),
            }
        }
        let mut result = Vec::with_capacity(tiled.len() + floating.len());
        if !tiled.is_empty() {
            let mut rest = output.inset(self.gap)?;
            for (i, &id) in tiled.iter().enumerate() {
                let r = if i + 1 == tiled.len() {
                    rest
                } else {
                    let (a, b) = rest.split(self.gap)?;
                    rest = b;
                    a
                };
                result.push(Placement {
                    id,
                    rect: r,
                    focused: self.focused() == Some(id),
                    fullscreen: false,
                });
            }
        }
        for (id, w) in floating {
            let width = w.width.min(output.width);
            let height = w.height.min(output.height);
            let x = w.x.clamp(output.x, output.x + output.width - width);
            let y = w.y.clamp(output.y, output.y + output.height - height);
            result.push(Placement {
                id,
                rect: Rect::new(x, y, width, height)?,
                focused: self.focused() == Some(id),
                fullscreen: false,
            });
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn ws(n: u8) -> Workspace {
        Workspace::new(n).unwrap()
    }
    fn output() -> Rect {
        Rect::new(0, 0, 1920, 1080).unwrap()
    }
    #[test]
    fn nine_workspaces() {
        for i in 1..=9 {
            assert_eq!(ws(i).number(), i);
        }
        assert_eq!(Workspace::new(0), Err(Error::InvalidWorkspace));
        assert_eq!(Workspace::new(10), Err(Error::InvalidWorkspace));
    }
    #[test]
    fn map_rejects_invalid_duplicate_and_capacity() {
        let mut d = Desktop::default();
        assert_eq!(d.map(0, ws(1)), Err(Error::InvalidId));
        d.map(1, ws(1)).unwrap();
        assert_eq!(d.map(1, ws(2)), Err(Error::Duplicate));
        for id in 2..=MAX_WINDOWS as u64 {
            d.map(id, ws(1)).unwrap();
        }
        assert_eq!(d.map(999, ws(2)), Err(Error::Capacity));
    }
    #[test]
    fn hidden_workspace_does_not_render() {
        let mut d = Desktop::default();
        d.map(1, ws(2)).unwrap();
        assert!(!d.pending_frame());
        assert!(d.placements(output()).unwrap().is_empty());
        d.switch(ws(2));
        assert_eq!(d.focused(), Some(1));
        assert!(d.take_frame().is_some());
    }
    #[test]
    fn frame_gate_coalesces_and_idle_sleeps() {
        let mut d = Desktop::default();
        assert_eq!(d.take_frame(), None);
        d.map(1, ws(1)).unwrap();
        d.map(2, ws(1)).unwrap();
        assert_eq!(d.take_frame(), Some(1));
        assert_eq!(d.take_frame(), None);
        d.focus(2).unwrap();
        assert_eq!(d.take_frame(), None);
        d.focus(1).unwrap();
        assert_eq!(d.take_frame(), Some(2));
    }
    #[test]
    fn tiled_geometry_is_bounded_and_disjoint() {
        let mut d = Desktop::default();
        for id in 1..=6 {
            d.map(id, ws(1)).unwrap();
        }
        let r = d.placements(output()).unwrap();
        assert_eq!(r.len(), 6);
        for (i, a) in r.iter().enumerate() {
            assert!(output().contains(a.rect));
            for b in r.iter().skip(i + 1) {
                assert!(!a.rect.overlaps(b.rect));
            }
        }
    }
    #[test]
    fn too_small_output_fails_without_panic() {
        let mut d = Desktop::default();
        d.map(1, ws(1)).unwrap();
        assert_eq!(
            d.placements(Rect::new(0, 0, 2, 2).unwrap()),
            Err(Error::Geometry)
        );
        assert_eq!(Rect::new(u32::MAX, 0, 2, 2), Err(Error::Geometry));
    }
    #[test]
    fn fullscreen_only_visible_and_per_workspace() {
        let mut d = Desktop::default();
        d.map(1, ws(1)).unwrap();
        d.map(2, ws(1)).unwrap();
        d.toggle_fullscreen(1).unwrap();
        assert_eq!(
            d.placements(output()).unwrap(),
            vec![Placement {
                id: 1,
                rect: output(),
                focused: true,
                fullscreen: true
            }]
        );
        assert_eq!(d.focus(2), Err(Error::Inactive));
        d.switch(ws(2));
        assert!(d.placements(output()).unwrap().is_empty());
        d.switch(ws(1));
        d.toggle_fullscreen(1).unwrap();
        assert_eq!(d.placements(output()).unwrap().len(), 2);
    }
    #[test]
    fn move_and_unmap_restore_focus() {
        let mut d = Desktop::default();
        d.map(1, ws(1)).unwrap();
        d.map(2, ws(1)).unwrap();
        d.toggle_fullscreen(2).unwrap();
        d.move_window(2, ws(3)).unwrap();
        assert_eq!(d.focused(), Some(1));
        d.switch(ws(3));
        assert_eq!(d.focused(), Some(2));
        assert!(!d.placements(output()).unwrap()[0].fullscreen);
        d.unmap(2).unwrap();
        assert!(d.focused().is_none());
    }
    #[test]
    fn floating_clips_to_output() {
        let mut d = Desktop::default();
        d.map(1, ws(1)).unwrap();
        d.set_mode(1, Mode::Floating(Rect::new(1900, 1000, 400, 500).unwrap()))
            .unwrap();
        assert!(output().contains(d.placements(output()).unwrap()[0].rect));
    }
    #[test]
    fn focus_cycle_wraps() {
        let mut d = Desktop::default();
        d.map(1, ws(1)).unwrap();
        d.map(2, ws(1)).unwrap();
        assert_eq!(d.cycle(false), Some(1));
        assert_eq!(d.cycle(true), Some(2));
    }
}

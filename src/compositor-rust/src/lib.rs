// SPDX-License-Identifier: GPL-2.0-only
//! Pure, bounded desktop policy; no Wayland, GPU or privileges in this layer.
#![no_std]
#![forbid(unsafe_code)]

#[cfg(feature = "alloc")]
extern crate alloc;
#[cfg(test)]
extern crate std;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

pub mod adaptive;
pub mod controls;
pub mod decoration;
pub mod dock;
pub mod input;
pub mod invoke_wait;
pub mod frame_transaction;
pub mod shm_blit;
pub mod render_policy;
pub mod frame_pacing;
pub mod frame_mailbox;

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
}
/// Physical numeric keypad directions, relative to the current output region.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SnapPosition(u8);
impl SnapPosition {
    pub fn new(n: u8) -> Result<Self, Error> {
        if (1..=9).contains(&n) {
            Ok(Self(n))
        } else {
            Err(Error::Geometry)
        }
    }
    pub fn number(self) -> u8 {
        self.0
    }
    pub fn mask(self) -> u8 {
        match self.0 {
            1 => 4,
            2 => 12,
            3 => 8,
            4 => 5,
            5 => 15,
            6 => 10,
            7 => 1,
            8 => 3,
            9 => 2,
            _ => 0,
        }
    }
    pub fn rect(self, area: Rect) -> Result<Rect, Error> {
        if self.0 == 5 {
            return Ok(area);
        }
        let left = area.width / 2;
        let right = area.width - left;
        let top = area.height / 2;
        let bottom = area.height - top;
        let (x, y, w, h) = match self.0 {
            1 => (area.x, area.y + top, left, bottom),
            2 => (area.x, area.y + top, area.width, bottom),
            3 => (area.x + left, area.y + top, right, bottom),
            4 => (area.x, area.y, left, area.height),
            6 => (area.x + left, area.y, right, area.height),
            7 => (area.x, area.y, left, top),
            8 => (area.x, area.y, area.width, top),
            9 => (area.x + left, area.y, right, top),
            _ => return Err(Error::Geometry),
        };
        Rect::new(x, y, w, h)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Tiled,
    Floating(Rect),
    Snapped(SnapPosition),
}
#[derive(Clone, Copy, Debug)]
struct Window {
    id: WindowId,
    workspace: Workspace,
    mode: Mode,
    focus_epoch: u32,
    minimized: bool,
    maximized: bool,
    parent: Option<WindowId>,
}

const EMPTY_WINDOW: Window = Window {
    id: 0,
    workspace: Workspace(1),
    mode: Mode::Tiled,
    focus_epoch: 0,
    minimized: false,
    maximized: false,
    parent: None,
};

/// Bounded dense window store; no allocation, no unsafe, insertion order preserved.
struct WindowStore {
    entries: [Window; MAX_WINDOWS],
    len: usize,
}
impl Default for WindowStore {
    fn default() -> Self {
        Self {
            entries: [EMPTY_WINDOW; MAX_WINDOWS],
            len: 0,
        }
    }
}
impl core::ops::Deref for WindowStore {
    type Target = [Window];
    fn deref(&self) -> &Self::Target {
        &self.entries[..self.len]
    }
}
impl core::ops::DerefMut for WindowStore {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.entries[..self.len]
    }
}
impl WindowStore {
    fn push(&mut self, window: Window) -> Result<(), Error> {
        if self.len >= MAX_WINDOWS {
            return Err(Error::Capacity);
        }
        self.entries[self.len] = window;
        self.len += 1;
        Ok(())
    }
    fn remove(&mut self, i: usize) -> Option<Window> {
        if i >= self.len {
            return None;
        }
        let value = self.entries[i];
        self.entries.copy_within(i + 1..self.len, i);
        self.len -= 1;
        self.entries[self.len] = EMPTY_WINDOW;
        Some(value)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Placement {
    pub id: WindowId,
    pub rect: Rect,
    pub focused: bool,
    pub fullscreen: bool,
}

const EMPTY_PLACEMENT: Placement = Placement {
    id: 0,
    rect: Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    },
    focused: false,
    fullscreen: false,
};

/// Caller-owned fixed layout scratch. Reuse across updates; only initialized
/// entries are exposed. The storage is bounded by MAX_WINDOWS.
#[derive(Debug, Eq, PartialEq)]
pub struct LayoutBuffer {
    entries: [Placement; MAX_WINDOWS],
    len: usize,
}
impl Default for LayoutBuffer {
    fn default() -> Self {
        Self {
            entries: [EMPTY_PLACEMENT; MAX_WINDOWS],
            len: 0,
        }
    }
}
impl LayoutBuffer {
    pub fn as_slice(&self) -> &[Placement] {
        &self.entries[..self.len]
    }
    pub fn clear(&mut self) {
        self.len = 0;
    }
    fn push(&mut self, p: Placement) -> Result<(), Error> {
        if self.len >= MAX_WINDOWS {
            return Err(Error::Capacity);
        }
        self.entries[self.len] = p;
        self.len += 1;
        Ok(())
    }
}
impl core::ops::Deref for LayoutBuffer {
    type Target = [Placement];
    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

// Both wrappers share the same tiling logic. The alloc adapter avoids
// initializing the entire fixed buffer for callers that prefer a Vec.
trait LayoutSink {
    fn append(&mut self, p: Placement) -> Result<(), Error>;
}
impl LayoutSink for LayoutBuffer {
    fn append(&mut self, p: Placement) -> Result<(), Error> {
        self.push(p)
    }
}
#[cfg(feature = "alloc")]
impl LayoutSink for Vec<Placement> {
    fn append(&mut self, p: Placement) -> Result<(), Error> {
        if self.len() >= MAX_WINDOWS {
            return Err(Error::Capacity);
        }
        self.push(p);
        Ok(())
    }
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
    windows: WindowStore,
    focus: [Option<WindowId>; WORKSPACES],
    fullscreen: [Option<WindowId>; WORKSPACES],
    gate: FrameGate,
    gap: u32,
    focus_epoch: u32,
}
impl Default for Desktop {
    fn default() -> Self {
        Self {
            active: Workspace(1),
            windows: WindowStore::default(),
            focus: [None; WORKSPACES],
            fullscreen: [None; WORKSPACES],
            gate: FrameGate::default(),
            gap: 5,
            focus_epoch: 0,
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
    pub fn occupied_workspaces(&self)->u16 {
        self.windows.iter().fold(0,|mask,w|mask|(1u16<<w.workspace.index()))
    }
    pub fn active_minimized_count(&self)->usize {
        self.windows.iter().filter(|w|w.workspace==self.active&&w.minimized).count()
    }
    pub fn active_window_count(&self) -> usize {
        self.windows
            .iter()
            .filter(|w| w.workspace == self.active)
            .count()
    }
    /// State exposed to a taskbar without exposing other client data.
    pub fn dock_window(&self,id:WindowId)->Option<(Workspace,bool,u32)> {
        let i=self.lookup(id).ok()?; let w=&self.windows[i];
        Some((w.workspace,w.minimized,w.focus_epoch))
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
    /// A bounded ancestor walk; malformed chains cannot loop indefinitely.
    fn descendant_depth(&self,id:WindowId,ancestor:WindowId)->Option<usize>{
        let mut current=id;
        for depth in 0..=MAX_WINDOWS {
            if current==ancestor{return Some(depth);}
            let w=&self.windows[self.lookup(current).ok()?];
            if w.minimized{return None;}
            current=w.parent?;
        }
        None
    }
    pub fn parent(&self,id:WindowId)->Option<WindowId>{
        self.windows[self.lookup(id).ok()?].parent
    }
    pub fn set_parent(&mut self,id:WindowId,parent:Option<WindowId>)->Result<(),Error>{
        let i=self.lookup(id)?;
        let ws=self.windows[i].workspace;
        if let Some(p)=parent{
            let mut current=Some(p);
            for _ in 0..MAX_WINDOWS {
                let Some(value)=current else {break};
                let w=&self.windows[self.lookup(value)?];
                if value==id || w.workspace!=ws{return Err(Error::Inactive);}
                current=w.parent;
            }
            if current.is_some(){return Err(Error::Inactive);}
        }
        if self.windows[i].parent==parent{return Ok(());}
        self.windows[i].parent=parent;
        self.repair_focus(ws);
        if ws==self.active{
            if self.fullscreen[ws.index()].is_some_and(|root|self.descendant_depth(id,root).is_some()){
                let _=self.focus(id);
            }
            self.gate.invalidate();
        }
        Ok(())
    }
    fn restore_parent_focus(&mut self,ws:Workspace,parent:Option<WindowId>){
        let mut candidate=parent;
        for _ in 0..MAX_WINDOWS{
            let Some(id)=candidate else {break};
            let Ok(i)=self.lookup(id) else {break};
            let w=&self.windows[i];
            if !w.minimized && self.fullscreen[ws.index()].is_none_or(|root|self.descendant_depth(id,root).is_some()){
                self.focus[ws.index()]=Some(id);return;
            }
            candidate=w.parent;
        }
        self.repair_focus(ws);
    }
    fn repair_focus(&mut self, ws: Workspace) {
        let i = ws.index();
        if let Some(root)=self.fullscreen[i] {
            if !self.focus[i].is_some_and(|id|self.descendant_depth(id,root).is_some()) {self.focus[i]=Some(root);}
        } else if !self.focus[i]
            .is_some_and(|id| self.windows.iter().any(|w| w.id == id && w.workspace == ws && !w.minimized))
        {
            self.focus[i] = self
                .windows
                .iter()
                .rev()
                .find(|w| w.workspace == ws && !w.minimized)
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
        self.focus_epoch = self.focus_epoch.saturating_add(1);
        self.windows.push(Window {
            id,
            workspace: ws,
            mode: Mode::Tiled,
            focus_epoch: self.focus_epoch,
            minimized: false,
            maximized: false,
            parent: None,
        })?;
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
        let removed=self.windows.remove(i).ok_or(Error::Missing)?;
        let ws=removed.workspace;
        // Orphaned descendants inherit the removed parent's own parent.
        for j in 0..self.windows.len(){if self.windows[j].parent==Some(id){self.windows[j].parent=removed.parent;}}
        if self.fullscreen[ws.index()] == Some(id) {
            self.fullscreen[ws.index()] = None;
        }
        if self.focus[ws.index()]==Some(id){self.restore_parent_focus(ws,removed.parent);}else{self.repair_focus(ws);}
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
        if self.fullscreen[ws.index()].is_some_and(|v| v!=id && !self.parent(id).is_some_and(|p|self.descendant_depth(p,v).is_some())) {
            return Err(Error::Inactive);
        }
        if self.windows[i].minimized {
            self.windows[i].minimized = false;
            self.gate.invalidate();
        }
        if self.focus[ws.index()] != Some(id) {
            self.focus_epoch = self.focus_epoch.saturating_add(1);
            self.windows[i].focus_epoch = self.focus_epoch;
            self.focus[ws.index()] = Some(id);
            self.gate.invalidate();
        }
        Ok(())
    }
    pub fn cycle(&mut self, backward: bool) -> Option<WindowId> {
        let ws = self.active;
        if let Some(id) = self.fullscreen[ws.index()] {
            return self.focused().or(Some(id));
        }
        let focused = self.focused();
        let mut ids = self
            .windows
            .iter()
            .filter(|w| w.workspace == ws)
            .map(|w| w.id);
        let first = ids.next()?;
        let mut last = first;
        let mut prior = None;
        let mut next = None;
        for id in ids {
            if Some(last) == focused {
                next = Some(id);
            }
            if Some(id) == focused {
                prior = Some(last);
            }
            last = id;
        }
        let selected = match focused {
            Some(f) if backward && f == first => last,
            Some(_) if backward => prior.unwrap_or(first),
            Some(_) => next.unwrap_or(first),
            None => first,
        };
        let _ = self.focus(selected);
        Some(selected)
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
        // Move a family as a unit; moving a dialog alone would violate workspace ancestry.
        let mut root=id;
        for _ in 0..MAX_WINDOWS {
            match self.parent(root) {Some(parent)=>root=parent,None=>break}
        }
        if self.parent(root).is_some(){return Err(Error::Inactive);}
        let mut family=[false;MAX_WINDOWS];
        for (j,w) in self.windows.iter().enumerate(){
            let mut cur=Some(w.id);
            for _ in 0..MAX_WINDOWS{
                if cur==Some(root){family[j]=true;break;}
                cur=cur.and_then(|v|self.parent(v));
                if cur.is_none(){break;}
            }
        }
        if self.fullscreen[source.index()].is_some_and(|v|self.lookup(v).is_ok_and(|j|family[j])){self.fullscreen[source.index()]=None;}
        for (j,member) in family.into_iter().enumerate().take(self.windows.len()){if member{self.windows[j].workspace=target;}}
        self.repair_focus(source);
        if self.fullscreen[target.index()].is_none() && !self.windows[i].minimized {
            self.focus[target.index()] = Some(id);
        }
        if source == self.active || target == self.active {
            self.gate.invalidate();
        }
        Ok(())
    }
    pub fn set_mode(&mut self, id: WindowId, mode: Mode) -> Result<(), Error> {
        let i = self.lookup(id)?;
        if self.windows[i].mode != mode || self.windows[i].maximized {
            self.windows[i].mode = mode;
            self.windows[i].maximized=false;
            if self.windows[i].workspace == self.active {
                self.gate.invalidate();
            }
        }
        Ok(())
    }
    pub fn toggle_floating(&mut self,id:WindowId,rect:Rect)->Result<(),Error>{
        let i=self.lookup(id)?;
        let mode=if matches!(self.windows[i].mode,Mode::Floating(_)){Mode::Tiled}else{Mode::Floating(rect)};
        self.set_mode(id,mode)
    }
    /// Hide a client without destroying its surface or losing its placement.
    pub fn minimize(&mut self, id: WindowId) -> Result<(), Error> {
        let i = self.lookup(id)?;
        let ws = self.windows[i].workspace;
        self.windows[i].minimized = true;
        if self.fullscreen[ws.index()] == Some(id) { self.fullscreen[ws.index()] = None; }
        if self.focus[ws.index()]==Some(id){self.restore_parent_focus(ws,self.windows[i].parent);}else{self.repair_focus(ws);}
        if ws == self.active { self.gate.invalidate(); }
        Ok(())
    }
    /// Maximized is separate from fullscreen: keep the work area and client
    /// decorations, and preserve the prior floating/tiled placement.
    pub fn set_maximized(&mut self,id:WindowId,enabled:bool)->Result<(),Error>{
        let i=self.lookup(id)?;
        if self.windows[i].maximized!=enabled{
            self.windows[i].maximized=enabled;
            if self.windows[i].workspace==self.active{self.gate.invalidate();}
        }
        if enabled&&self.windows[i].workspace==self.active&&!self.is_fullscreen(){self.focus(id)?;}
        Ok(())
    }
    pub fn is_maximized(&self,id:WindowId)->bool{
        self.lookup(id).is_ok_and(|i|self.windows[i].maximized)
    }
    pub fn set_fullscreen(&mut self, id: WindowId, enabled: bool) -> Result<(), Error> {
        let i = self.lookup(id)?;
        let ws = self.windows[i].workspace;
        if ws != self.active { return Err(Error::Inactive); }
        if enabled {
            if self.fullscreen[ws.index()].is_some_and(|root|root!=id&&self.descendant_depth(id,root).is_some()){return Ok(());}
            self.windows[i].minimized = false;
            self.fullscreen[ws.index()] = Some(id);
            self.focus[ws.index()] = Some(id);
        } else if self.fullscreen[ws.index()] == Some(id) {
            self.fullscreen[ws.index()] = None;
        }
        self.gate.invalidate();
        Ok(())
    }
    pub fn is_fullscreen(&self) -> bool {self.fullscreen_root().is_some()}
    pub fn fullscreen_root(&self)->Option<WindowId>{self.fullscreen[self.active.index()]}
    pub fn fullscreen_family_member(&self,id:WindowId)->bool{
        self.fullscreen_root().is_some_and(|root|id==root||self.parent(id).is_some_and(|p|self.descendant_depth(p,root).is_some()))
    }
    /// A focused dialog retains its maximized ancestor's work area.
    pub fn maximized_root(&self)->Option<WindowId>{
        let mut cursor=self.focused();let mut root=None;
        for _ in 0..MAX_WINDOWS{
            let Some(id)=cursor else{break};
            let Ok(i)=self.lookup(id) else{break};
            let w=&self.windows[i];
            if w.minimized||w.workspace!=self.active{break;}
            if w.maximized{root=Some(id);}
            cursor=w.parent;
        }
        root
    }
    /// Repeated snaps are idempotent and do not schedule unnecessary frames.
    pub fn snap_focused(&mut self, position: SnapPosition) -> Result<bool, Error> {
        let Some(id) = self.focused() else {
            return Ok(false);
        };
        let i = self.lookup(id)?;
        let ws = self.active.index();
        if self.fullscreen[ws].is_some_and(|root|root!=id&&self.descendant_depth(id,root).is_some()){return Ok(false);}
        if position.number() == 5 {
            if self.fullscreen[ws] == Some(id) {
                return Ok(false);
            }
            self.fullscreen[ws] = Some(id);
        } else {
            let mode = Mode::Snapped(position);
            if self.fullscreen[ws].is_none() && self.windows[i].mode == mode && !self.windows[i].maximized {
                return Ok(false);
            }
            self.fullscreen[ws] = None;
            self.windows[i].mode = mode;
            self.windows[i].maximized=false;
        }
        self.gate.invalidate();
        Ok(true)
    }
    pub fn toggle_fullscreen(&mut self, id: WindowId) -> Result<(), Error> {
        let i = self.lookup(id)?;
        let ws = self.windows[i].workspace;
        if ws != self.active {
            return Err(Error::Inactive);
        }
        let n = ws.index();
        if self.fullscreen[n].is_some_and(|root|root!=id&&self.descendant_depth(id,root).is_some()){return Ok(());}
        self.fullscreen[n] = if self.fullscreen[n] == Some(id) {
            None
        } else {
            Some(id)
        };
        self.focus[n] = Some(id);
        self.gate.invalidate();
        Ok(())
    }

    /// Deterministic split policy. No heap allocation, no temporary lists.
    /// On failure the output buffer is empty (never a partial layout).
    pub fn layout_into(&self, output: Rect, buffer: &mut LayoutBuffer) -> Result<(), Error> {
        buffer.clear();
        let result = self.layout_impl(output, buffer);
        if result.is_err() {
            buffer.clear();
        }
        result
    }

    fn layout_impl<S: LayoutSink>(&self, output: Rect, buffer: &mut S) -> Result<(), Error> {
        let ws = self.active;
        if let Some(id) = self.fullscreen_root().or_else(||self.maximized_root()) {
            let focused=self.focused();
            buffer.append(Placement{id,rect:output,focused:focused==Some(id),fullscreen:self.fullscreen_root()==Some(id)})?;
            // Parent first, descendants ordered by depth, focused peer last.
            for depth in 1..MAX_WINDOWS {
                let mut any=false;
                for pass in 0..2 {
                    for w in self.windows.iter().filter(|w|w.workspace==ws&&!w.minimized){
                        if (focused==Some(w.id))!=(pass==1)||self.descendant_depth(w.id,id)!=Some(depth){continue;}
                        any=true;
                        let width=((u64::from(output.width)*3/5) as u32).clamp(1,960);
                        let height=((u64::from(output.height)*3/5) as u32).clamp(1,640);
                        // Incrementally inset nested dialogs so the ancestor remains visible.
                        let inset=u32::try_from(depth-1).unwrap_or(0).saturating_mul(24).min(width/4).min(height/4);
                        let width=width-2*inset;let height=height-2*inset;
                        let r=Rect::new(output.x+(output.width-width)/2,output.y+(output.height-height)/2,width,height)?;
                        buffer.append(Placement{id:w.id,rect:r,focused:focused==Some(w.id),fullscreen:false})?;
                    }
                }
                if !any{break;}
            }
            return Ok(());
        }
        let tiled_count = self
            .windows
            .iter()
            .filter(|w| w.workspace == ws && !w.minimized && w.mode == Mode::Tiled)
            .count();
        let focused = self.focused();
        // Collect non-overlapping snapped regions; focused snap wins any stack.
        let mut selected = [None; 4];
        let mut n = 0usize;
        let mut occupied = 0u8;
        for pass in 0..2 {
            for w in self.windows.iter().rev().filter(|w| w.workspace == ws && !w.minimized) {
                if (pass == 0) != (focused == Some(w.id)) {
                    continue;
                }
                if let Mode::Snapped(pos) = w.mode {
                    let mask = pos.mask();
                    if mask & occupied == 0 && n < 4 {
                        selected[n] = Some((w.id, pos));
                        n += 1;
                        occupied |= mask;
                    }
                }
            }
        }
        let focus_auto = self
            .windows
            .iter()
            .any(|w| Some(w.id) == focused && w.workspace == ws && !w.minimized && w.mode == Mode::Tiled);
        // If snapped windows fill all four quadrants and the user focuses an
        // automatic window, temporarily show it in a bottom-right stack slot.
        // No window is closed or moved to another workspace.
        if occupied == 15 && focus_auto {
            occupied = 0;
            for slot in &mut selected {
                if slot.is_some_and(|(_, p)| p.mask() & 8 != 0) {
                    *slot = None;
                }
                if let Some((_, p)) = slot {
                    occupied |= p.mask();
                }
            }
        }
        let auto_area = if occupied == 0 {
            Some(output)
        } else {
            // Largest contiguous free region on the same keypad grid.
            [5u8, 4, 6, 8, 2, 7, 9, 1, 3]
                .into_iter()
                .filter_map(|n| SnapPosition::new(n).ok())
                .filter(|p| p.mask() & occupied == 0)
                .filter_map(|p| p.rect(output).ok())
                .max_by_key(|r| u64::from(r.width()) * u64::from(r.height()))
        };
        if tiled_count != 0 {
            if let Some(area) = auto_area {
                let grid = adaptive::Grid::plan(area, tiled_count, self.gap)?;
                let cap = grid.visible();
                // A crowded group reserves its final tile for the most recently
                // focused client in the overflow tail. Clicking a base tile does
                // not exchange the overflow representative or move other tiles.
                let stacked = tiled_count > cap;
                let base = cap - usize::from(stacked);
                let mut i = 0usize;
                let mut representative: Option<&Window> = None;
                for w in self
                    .windows
                    .iter()
                    .filter(|w| w.workspace == ws && !w.minimized && w.mode == Mode::Tiled)
                {
                    if i < base {
                        buffer.append(Placement {
                            id: w.id,
                            rect: grid.rect(i)?,
                            focused: focused == Some(w.id),
                            fullscreen: false,
                        })?;
                        i += 1;
                    } else if stacked && representative.is_none_or(|r| {
                            (focused == Some(w.id), w.focus_epoch)
                                > (focused == Some(r.id), r.focus_epoch)
                        }) {
                            representative = Some(w);
                    }
                }
                if let Some(w) = representative {
                    buffer.append(Placement {
                        id: w.id,
                        rect: grid.rect(i)?,
                        focused: focused == Some(w.id),
                        fullscreen: false,
                    })?;
                }
            }
        }
        for w in self.windows.iter().filter(|w| w.workspace == ws && !w.minimized) {
            if let Some((id, pos)) = selected.iter().flatten().find(|(id, _)| *id == w.id) {
                buffer.append(Placement {
                    id: *id,
                    rect: pos.rect(output)?,
                    focused: focused == Some(*id),
                    fullscreen: false,
                })?;
            }
        }
        for pass in 0..2 {
        for w in self.windows.iter().filter(|w| w.workspace == ws && !w.minimized) {
            if (pass==1)!=(focused==Some(w.id)){continue;}
            if let Mode::Floating(r) = w.mode {
                let width = r.width.min(output.width);
                let height = r.height.min(output.height);
                let x = r.x.clamp(output.x, output.x + output.width - width);
                let y = r.y.clamp(output.y, output.y + output.height - height);
                buffer.append(Placement {
                    id: w.id,
                    rect: Rect::new(x, y, width, height)?,
                    focused: focused == Some(w.id),
                    fullscreen: false,
                })?;
            }
        }
        }
        Ok(())
    }

    /// Compatibility adapter for existing alloc-capable clients.
    /// New compositors should retain a LayoutBuffer and call layout_into.
    #[cfg(feature = "alloc")]
    pub fn placements(&self, output: Rect) -> Result<Vec<Placement>, Error> {
        let mut buffer = Vec::with_capacity(self.len());
        self.layout_impl(output, &mut buffer)?;
        Ok(buffer)
    }
}

#[cfg(test)]
include!("core_tests.rs");

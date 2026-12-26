// SPDX-License-Identifier: GPL-2.0-only
//! Strict output transaction model. No IO, allocations or hardware claims.
//! Caller verifies render completion and actual KMS completion externally.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Slot,
    Busy,
    Stale,
    Phase,
    Exhausted,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Free,
    Rendering,
    GpuReady,
    FlipPending,
    Visible,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameId {
    epoch: u64,
    serial: u64,
    slot: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Output {
    epoch: u64,
    serial: u64,
    states: [Slot; 2],
    front: usize,
    current: Option<FrameId>,
}
impl Default for Output {
    fn default() -> Self {
        Self::new()
    }
}
impl Output {
    pub const fn new() -> Self {
        Self {
            epoch: 1,
            serial: 0,
            states: [Slot::Visible, Slot::Free],
            front: 0,
            current: None,
        }
    }
    pub fn visible(&self) -> usize {
        self.front
    }
    pub fn is_idle(&self) -> bool {
        self.current.is_none()
    }
    pub fn state(&self, slot: usize) -> Option<Slot> {
        self.states.get(slot).copied()
    }
    pub fn begin(&mut self, slot: usize) -> Result<FrameId, Error> {
        if self.current.is_some() {
            return Err(Error::Busy);
        }
        if self.state(slot) != Some(Slot::Free) {
            return Err(Error::Slot);
        }
        let serial = self.serial.checked_add(1).ok_or(Error::Exhausted)?;
        self.serial = serial;
        let id = FrameId {
            epoch: self.epoch,
            serial,
            slot,
        };
        self.states[slot] = Slot::Rendering;
        self.current = Some(id);
        Ok(id)
    }
    fn require(&self, id: FrameId, phase: Slot) -> Result<(), Error> {
        if self.current != Some(id) {
            return Err(Error::Stale);
        }
        if self.state(id.slot) != Some(phase) {
            return Err(Error::Phase);
        }
        Ok(())
    }
    /// Adapter must have observed its GPU producer fence.
    pub fn gpu_ready(&mut self, id: FrameId) -> Result<(), Error> {
        self.require(id, Slot::Rendering)?;
        self.states[id.slot] = Slot::GpuReady;
        Ok(())
    }
    /// Only commit after GPU ready (or a negotiated external acquire dependency).
    pub fn queue(&mut self, id: FrameId) -> Result<(), Error> {
        self.require(id, Slot::GpuReady)?;
        self.states[id.slot] = Slot::FlipPending;
        Ok(())
    }
    /// Actual, matching output event plus verified framebuffer identity.
    pub fn presented(&mut self, id: FrameId, observed_slot: usize) -> Result<usize, Error> {
        self.require(id, Slot::FlipPending)?;
        if observed_slot != id.slot {
            return Err(Error::Slot);
        }
        let retired = self.front;
        self.states[retired] = Slot::Free;
        self.states[id.slot] = Slot::Visible;
        self.front = id.slot;
        self.current = None;
        Ok(retired)
    }
    /// Explicitly rejected commit, never an ambiguous timeout.
    pub fn rejected(&mut self, id: FrameId) -> Result<(), Error> {
        self.require(id, Slot::FlipPending)?;
        self.states[id.slot] = Slot::Free;
        self.current = None;
        Ok(())
    }
    /// GPU completion proved before start of any commit; discard work safely.
    pub fn discard_ready(&mut self, id: FrameId) -> Result<(), Error> {
        self.require(id, Slot::GpuReady)?;
        self.states[id.slot] = Slot::Free;
        self.current = None;
        Ok(())
    }
    /// No reset while a producer or flip could still own a resource.
    pub fn next_epoch(&mut self) -> Result<(), Error> {
        if self.current.is_some() {
            return Err(Error::Busy);
        }
        self.epoch = self.epoch.checked_add(1).ok_or(Error::Exhausted)?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_transaction_retires_only_previous_front() {
        let mut out = Output::new();
        assert_eq!(out.begin(0), Err(Error::Slot));
        let id = out.begin(1).unwrap();
        assert_eq!(out.visible(), 0);
        assert_eq!(out.queue(id), Err(Error::Phase));
        out.gpu_ready(id).unwrap();
        out.queue(id).unwrap();
        assert_eq!(out.state(0), Some(Slot::Visible));
        assert_eq!(out.state(1), Some(Slot::FlipPending));
        assert_eq!(out.presented(id, 0), Err(Error::Slot));
        assert_eq!(out.begin(0), Err(Error::Busy));
        assert_eq!(out.presented(id, 1), Ok(0));
        assert_eq!(out.state(0), Some(Slot::Free));
        assert_eq!(out.presented(id, 1), Err(Error::Stale));
        assert_eq!(out.visible(), 1);
    }
    #[test]
    fn stale_event_cannot_retire_new_buffer() {
        let mut out = Output::new();
        let old = out.begin(1).unwrap();
        out.gpu_ready(old).unwrap();
        out.queue(old).unwrap();
        out.rejected(old).unwrap();
        out.next_epoch().unwrap();
        let new = out.begin(1).unwrap();
        out.gpu_ready(new).unwrap();
        out.queue(new).unwrap();
        assert_eq!(out.presented(old, 1), Err(Error::Stale));
        assert_eq!(out.visible(), 0);
        assert_eq!(out.presented(new, 1), Ok(0));
    }
    #[test]
    fn timeout_has_no_release_transition() {
        let mut out = Output::new();
        let id = out.begin(1).unwrap();
        assert_eq!(out.discard_ready(id), Err(Error::Phase));
        assert_eq!(out.next_epoch(), Err(Error::Busy));
        out.gpu_ready(id).unwrap();
        out.queue(id).unwrap();
        assert_eq!(out.next_epoch(), Err(Error::Busy));
        assert_eq!(out.discard_ready(id), Err(Error::Phase));
        assert_eq!(out.state(0), Some(Slot::Visible));
        assert_eq!(out.state(1), Some(Slot::FlipPending));
    }
    #[test]
    fn discard_only_when_gpu_done() {
        let mut out = Output::new();
        let id = out.begin(1).unwrap();
        out.gpu_ready(id).unwrap();
        out.discard_ready(id).unwrap();
        assert!(out.begin(1).is_ok());
    }
}

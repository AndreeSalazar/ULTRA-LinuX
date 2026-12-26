// SPDX-License-Identifier: GPL-2.0-only
//! Portable BMO-inspired admission model. No IO, GPU access, sleep or allocation.
//! This prototype cannot grant a DRM/Vulkan capability. Backend evidence is required.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket {
    generation: u64,
    serial: u64,
    owner: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    Busy,
    InvalidOwner,
    Deadline,
    Exhausted,
    Stale,
    AlreadyCompleted,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    Done,
    Transient,
    Permanent,
    Revoked,
    DeviceLost,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    Pending,
    TimedOut,
    Cancelled,
    Completed(Completion),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Work {
    ticket: Ticket,
    deadline: u64,
    outcome: Option<Completion>,
    cancelled: bool,
}
/// One bounded lane. A deadline or cancellation stops the observer, NOT work.
/// Only the resource owner may confirm completion after hardware release.
pub struct Lane {
    generation: u64,
    next: u64,
    work: Option<Work>,
}
impl Default for Lane {
    fn default() -> Self {
        Self::new()
    }
}
impl Lane {
    pub const fn new() -> Self {
        Self {
            generation: 1,
            next: 0,
            work: None,
        }
    }
    pub fn invoke(&mut self, owner: u64, now: u64, deadline: u64) -> Result<Ticket, Reject> {
        if owner == 0 {
            return Err(Reject::InvalidOwner);
        }
        if deadline <= now {
            return Err(Reject::Deadline);
        }
        if self.work.is_some() {
            return Err(Reject::Busy);
        }
        let serial = self.next.checked_add(1).ok_or(Reject::Exhausted)?;
        self.next = serial;
        let ticket = Ticket {
            generation: self.generation,
            serial,
            owner,
        };
        self.work = Some(Work {
            ticket,
            deadline,
            outcome: None,
            cancelled: false,
        });
        Ok(ticket)
    }
    fn lookup(&self, ticket: Ticket) -> Result<&Work, Reject> {
        self.work
            .as_ref()
            .filter(|w| w.ticket == ticket)
            .ok_or(Reject::Stale)
    }
    fn lookup_mut(&mut self, ticket: Ticket) -> Result<&mut Work, Reject> {
        self.work
            .as_mut()
            .filter(|w| w.ticket == ticket)
            .ok_or(Reject::Stale)
    }
    pub fn wait(&self, ticket: Ticket, now: u64) -> Result<Wait, Reject> {
        let w = self.lookup(ticket)?;
        Ok(if let Some(outcome) = w.outcome {
            Wait::Completed(outcome)
        } else if w.cancelled {
            Wait::Cancelled
        } else if now >= w.deadline {
            Wait::TimedOut
        } else {
            Wait::Pending
        })
    }
    pub fn cancel(&mut self, ticket: Ticket) -> Result<(), Reject> {
        let w = self.lookup_mut(ticket)?;
        if w.outcome.is_some() {
            return Err(Reject::AlreadyCompleted);
        }
        w.cancelled = true;
        Ok(())
    }
    /// Model-level completion. Adapter must establish hardware completion/release.
    pub fn complete(
        &mut self,
        ticket: Ticket,
        owner: u64,
        outcome: Completion,
    ) -> Result<(), Reject> {
        let w = self.lookup_mut(ticket)?;
        if w.ticket.owner != owner {
            return Err(Reject::InvalidOwner);
        }
        if w.outcome.is_some() {
            return Err(Reject::AlreadyCompleted);
        }
        w.outcome = Some(outcome);
        Ok(())
    }
    /// Only a completed operation may be retired. Timeout alone cannot free it.
    pub fn retire(&mut self, ticket: Ticket) -> Result<(), Reject> {
        if self.lookup(ticket)?.outcome.is_none() {
            return Err(Reject::Busy);
        }
        self.work = None;
        Ok(())
    }
    /// Revoke admission epoch only with no outstanding work.
    pub fn advance_generation(&mut self) -> Result<(), Reject> {
        if self.work.is_some() {
            return Err(Reject::Busy);
        }
        self.generation = self.generation.checked_add(1).ok_or(Reject::Exhausted)?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn success_and_duplicate() {
        let mut lane = Lane::new();
        let t = lane.invoke(2, 1, 10).unwrap();
        assert_eq!(lane.wait(t, 2), Ok(Wait::Pending));
        assert_eq!(
            lane.complete(t, 3, Completion::Done),
            Err(Reject::InvalidOwner)
        );
        assert_eq!(lane.complete(t, 2, Completion::Done), Ok(()));
        assert_eq!(
            lane.complete(t, 2, Completion::Done),
            Err(Reject::AlreadyCompleted)
        );
        assert_eq!(lane.wait(t, 5), Ok(Wait::Completed(Completion::Done)));
        assert_eq!(lane.retire(t), Ok(()));
    }
    #[test]
    fn timeout_does_not_release() {
        let mut lane = Lane::new();
        let t = lane.invoke(2, 1, 10).unwrap();
        assert_eq!(lane.wait(t, 10), Ok(Wait::TimedOut));
        assert_eq!(lane.retire(t), Err(Reject::Busy));
        assert_eq!(lane.invoke(2, 11, 12), Err(Reject::Busy));
        lane.complete(t, 2, Completion::Done).unwrap();
        lane.retire(t).unwrap();
        assert!(lane.invoke(2, 11, 12).is_ok());
    }
    #[test]
    fn cancellation_does_not_release() {
        let mut lane = Lane::new();
        let t = lane.invoke(2, 1, 10).unwrap();
        lane.cancel(t).unwrap();
        assert_eq!(lane.wait(t, 2), Ok(Wait::Cancelled));
        assert_eq!(lane.advance_generation(), Err(Reject::Busy));
        lane.complete(t, 2, Completion::Revoked).unwrap();
        lane.retire(t).unwrap();
        lane.advance_generation().unwrap();
        let next = lane.invoke(2, 3, 11).unwrap();
        assert_ne!(t, next);
        assert_eq!(lane.complete(t, 2, Completion::Done), Err(Reject::Stale));
    }
    #[test]
    fn admission_rejects_bad_inputs_and_overflow() {
        let mut lane = Lane::new();
        assert_eq!(lane.invoke(0, 1, 10), Err(Reject::InvalidOwner));
        assert_eq!(lane.invoke(2, 4, 4), Err(Reject::Deadline));
        lane.next = u64::MAX;
        assert_eq!(lane.invoke(2, 1, 10), Err(Reject::Exhausted));
        lane.generation = u64::MAX;
        assert_eq!(lane.advance_generation(), Err(Reject::Exhausted));
    }
}

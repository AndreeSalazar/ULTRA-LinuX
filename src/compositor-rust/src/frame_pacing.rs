// SPDX-License-Identifier: GPL-2.0-only
//! Fixed-refresh deadline arithmetic and monotonic presentation feedback.
//! Pure policy: schedules no timer, submits no GPU work, retires no buffers.
//! Use only a verified KMS sequence and timestamp in the same monotonic domain.
const NS_MILLIHZ: u128 = 1_000_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Rate,
    Clock,
    Epoch,
    Stale,
    Overflow,
    VariableRefresh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feedback {
    pub epoch: u64,
    pub sequence: u64,
    pub timestamp_ns: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub epoch: u64,
    pub sequence: u64,
    pub present_ns: u64,
    pub start_ns: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refresh {
    FixedMilliHz(u32),
    Variable,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameClock {
    refresh: Refresh,
    anchor: Feedback,
}
fn checked_rate(rate: u32) -> Result<u128, Error> {
    if (1_000..=1_000_000).contains(&rate) {
        Ok(u128::from(rate))
    } else {
        Err(Error::Rate)
    }
}
fn as_u64(n: u128) -> Result<u64, Error> {
    n.try_into().map_err(|_| Error::Overflow)
}

impl FrameClock {
    pub fn new(refresh: Refresh, anchor: Feedback) -> Result<Self, Error> {
        if anchor.epoch == 0 {
            return Err(Error::Epoch);
        }
        if let Refresh::FixedMilliHz(rate) = refresh {
            checked_rate(rate)?;
        }
        Ok(Self { refresh, anchor })
    }
    pub const fn anchor(&self) -> Feedback {
        self.anchor
    }

    /// Never advance the clock from a stale out-of-order completion.
    /// Modeset/seat/output changes must create a distinct clock/epoch.
    pub fn observe(&mut self, feedback: Feedback) -> Result<(), Error> {
        if feedback.epoch != self.anchor.epoch {
            return Err(Error::Epoch);
        }
        if feedback.sequence <= self.anchor.sequence {
            return Err(Error::Stale);
        }
        if feedback.timestamp_ns <= self.anchor.timestamp_ns {
            return Err(Error::Clock);
        }
        self.anchor = feedback;
        Ok(())
    }

    /// Earliest feasible future refresh. Work budget is observed CPU/GPU/commit
    /// lead, not FPS or a sleep. One existing reservation can force the next
    /// refresh but cannot make an old frame eligible. Use measured feedback to
    /// re-anchor on every verified event instead of accumulating rounded periods.
    pub fn target(
        &self,
        now_ns: u64,
        work_ns: u64,
        reserved: Option<Target>,
    ) -> Result<Target, Error> {
        let rate = match self.refresh {
            Refresh::FixedMilliHz(rate) => checked_rate(rate)?,
            Refresh::Variable => return Err(Error::VariableRefresh),
        };
        if now_ns < self.anchor.timestamp_ns {
            return Err(Error::Clock);
        }
        let earliest = now_ns.checked_add(work_ns).ok_or(Error::Overflow)?;
        // Even a zero-cost frame must not target a refresh that is already due.
        let earliest = earliest.max(now_ns.checked_add(1).ok_or(Error::Overflow)?);
        let elapsed = u128::from(earliest - self.anchor.timestamp_ns);
        let delta = as_u64((elapsed * rate).div_ceil(NS_MILLIHZ))?.max(1);
        let mut sequence = self
            .anchor
            .sequence
            .checked_add(delta)
            .ok_or(Error::Overflow)?;
        if let Some(prev) = reserved {
            if prev.epoch != self.anchor.epoch {
                return Err(Error::Epoch);
            }
            if prev.sequence > self.anchor.sequence {
                sequence = sequence.max(prev.sequence.checked_add(1).ok_or(Error::Overflow)?);
            }
        }
        let delta = u128::from(sequence - self.anchor.sequence);
        let offset = as_u64(delta * NS_MILLIHZ / rate)?;
        let present_ns = self
            .anchor
            .timestamp_ns
            .checked_add(offset)
            .ok_or(Error::Overflow)?;
        let start_ns = present_ns.checked_sub(work_ns).ok_or(Error::Clock)?;
        if start_ns < now_ns {
            return Err(Error::Clock);
        }
        Ok(Target {
            epoch: self.anchor.epoch,
            sequence,
            present_ns,
            start_ns,
        })
    }
}

/// Optional fixed-output cap cadence, expressed in integer refresh slots.
///
/// Rational ratio prevents drift (30 fps / 120 Hz => every four slots).
/// This is not the scheduler of an application and does not enable a cap.
/// Non-divisible rates intentionally alternate intervals; VRR does not use this.
pub fn fixed_cap_slot(frame_index: u64, display_mhz: u32, content_mhz: u32) -> Result<u64, Error> {
    let display = checked_rate(display_mhz)?;
    let content = checked_rate(content_mhz)?;
    if content > display {
        return Err(Error::Rate);
    }
    as_u64((u128::from(frame_index) * display).div_ceil(content))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn feedback(sequence: u64, timestamp_ns: u64) -> Feedback {
        Feedback {
            epoch: 2,
            sequence,
            timestamp_ns,
        }
    }
    fn clock(rate: u32) -> FrameClock {
        FrameClock::new(Refresh::FixedMilliHz(rate), feedback(100, 1_000_000_000)).unwrap()
    }
    #[test]
    fn thirty_on_sixty_and_one_twenty_has_exact_multiples() {
        for frame in 0..3600 {
            assert_eq!(fixed_cap_slot(frame, 60_000, 30_000), Ok(frame * 2));
            assert_eq!(fixed_cap_slot(frame, 120_000, 30_000), Ok(frame * 4));
        }
    }
    #[test]
    fn sixty_on_seventy_five_has_expected_one_two_slot_cadence() {
        let slots = [0, 2, 3, 4, 5, 7, 8, 9, 10];
        for (i, slot) in slots.into_iter().enumerate() {
            assert_eq!(fixed_cap_slot(i as u64, 75_000, 60_000), Ok(slot));
        }
        assert_eq!(fixed_cap_slot(3600, 74_973, 60_000), Ok(4499));
    }
    #[test]
    fn native_noninteger_refresh_does_not_round_to_seventy_five() {
        let c = clock(74_973);
        let t = c.target(1_000_000_000, 0, None).unwrap();
        assert_eq!(t.sequence, 101);
        assert_eq!(t.present_ns, 1_013_338_135);
        let t2 = c.target(1_000_000_000, 29_000_000, None).unwrap();
        assert_eq!(t2.sequence, 103);
        assert!(t2.start_ns >= 1_000_000_000);
    }
    #[test]
    fn no_double_booking_a_pending_refresh() {
        let c = clock(75_000);
        let first = c.target(1_000_000_000, 2_000_000, None).unwrap();
        let second = c.target(1_000_000_000, 2_000_000, Some(first)).unwrap();
        assert_eq!(second.sequence, first.sequence + 1);
        assert!(second.present_ns > first.present_ns);
        assert_eq!(
            c.target(1_000_000_000, 0, Some(Target { epoch: 1, ..first })),
            Err(Error::Epoch)
        );
    }
    #[test]
    fn exact_boundary_is_not_missed_if_future_and_ready() {
        let c = clock(50_000);
        let t = c.target(1_000_000_000, 20_000_000, None).unwrap();
        assert_eq!(t.present_ns, 1_020_000_000);
        assert_eq!(
            c.target(t.present_ns, 0, None).unwrap().present_ns,
            1_040_000_000
        );
    }
    #[test]
    fn stale_or_old_epoch_feedback_cannot_move_clock() {
        let mut c = clock(75_000);
        let original = c.anchor();
        assert_eq!(c.observe(feedback(100, 1_020_000_000)), Err(Error::Stale));
        assert_eq!(c.observe(feedback(101, 1_000_000_000)), Err(Error::Clock));
        assert_eq!(
            c.observe(Feedback {
                epoch: 1,
                ..feedback(101, 1_020_000_000)
            }),
            Err(Error::Epoch)
        );
        assert_eq!(c.anchor(), original);
        c.observe(feedback(101, 1_014_000_000)).unwrap();
        assert_eq!(c.target(1_014_000_000, 0, None).unwrap().sequence, 102);
        assert_eq!(c.observe(original), Err(Error::Stale));
    }
    #[test]
    fn variable_refresh_never_fakes_a_fixed_prediction() {
        let mut c = FrameClock::new(Refresh::Variable, feedback(1, 100)).unwrap();
        c.observe(feedback(2, 150)).unwrap();
        assert_eq!(c.target(150, 0, None), Err(Error::VariableRefresh));
    }
    #[test]
    fn overflow_invalid_rate_and_clock_are_rejected() {
        let c = clock(75_000);
        assert_eq!(c.target(999_999_999, 0, None), Err(Error::Clock));
        assert_eq!(c.target(u64::MAX, 1, None), Err(Error::Overflow));
        assert_eq!(
            fixed_cap_slot(u64::MAX, 120_000, 30_000),
            Err(Error::Overflow)
        );
        assert_eq!(fixed_cap_slot(1, 60_000, 120_000), Err(Error::Rate));
        assert_eq!(
            FrameClock::new(Refresh::FixedMilliHz(0), feedback(0, 0)),
            Err(Error::Rate)
        );
    }
}

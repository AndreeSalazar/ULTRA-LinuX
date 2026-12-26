// SPDX-License-Identifier: GPL-2.0-only
//! Report-only session guardian. The renderer never waits for it.
//! No polling while idle: one parked worker, atomic progress, monotonic deadlines.
//! No signals, kills, clocks, OOM settings or privileged device access.
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        OnceLock,
    },
    thread::{self, JoinHandle, Thread},
    time::{Duration, Instant},
};
const STALL_MS: u64 = 3000;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Stage {
    Setup = 1,
    Dispatch = 2,
    Vulkan = 3,
    Kms = 4,
    Restore = 5,
    Cleanup = 6,
}
fn pack(ms: u64, stage: Stage) -> u64 {
    (ms.min(u64::MAX >> 3) << 3) | stage as u64
}
fn name(state: u64) -> &'static str {
    match state & 7 {
        1 => "setup",
        2 => "dispatch",
        3 => "vulkan",
        4 => "kms",
        5 => "restore",
        6 => "cleanup",
        _ => "idle",
    }
}
fn overdue(state: u64, now: u64) -> Option<u64> {
    if state == 0 {
        return None;
    }
    let elapsed = now.saturating_sub(state >> 3);
    (elapsed >= STALL_MS).then_some(elapsed)
}
struct Shared {
    start: Instant,
    state: AtomicU64,
    stop: AtomicBool,
    idle_waiting: AtomicBool,
    worker: OnceLock<Thread>,
    alarms: AtomicU64,
}
static SHARED: OnceLock<Shared> = OnceLock::new();
fn ms(s: &Shared) -> u64 {
    s.start.elapsed().as_millis().min(u64::MAX as u128) as u64
}
fn watch(s: &Shared) {
    let mut reported = 0;
    while !s.stop.load(Ordering::Acquire) {
        let state = s.state.load(Ordering::Acquire);
        if reported != 0 && reported != state {
            eprintln!(
                "GRAFITO_GUARDIAN_PROGRESS_RESUMED previous_stage={} now_stage={}",
                name(reported),
                name(state)
            );
            reported = 0;
        }
        if state == 0 {
            // Paired sequentially consistent handshake prevents a lost wake.
            s.idle_waiting.store(true, Ordering::SeqCst);
            if s.state.load(Ordering::SeqCst) == 0 && !s.stop.load(Ordering::Acquire) {
                thread::park();
            }
            s.idle_waiting.store(false, Ordering::SeqCst);
            continue;
        }
        let now = ms(s);
        if let Some(elapsed) = overdue(state, now) {
            if reported != state {
                // Recheck identity: a stage may have finished while we woke.
                if s.state.load(Ordering::Acquire) == state {
                    s.alarms.fetch_add(1, Ordering::Relaxed);
                    eprintln!("GRAFITO_GUARDIAN_STALL stage={} elapsed_ms={elapsed} action=report_only recovery=existing_seat_supervisor",name(state));
                    reported = state;
                }
            }
            // Only a real stalled episode gets periodic reconciliation.
            thread::park_timeout(Duration::from_secs(1));
        } else {
            thread::park_timeout(Duration::from_millis(
                STALL_MS
                    .saturating_sub(now.saturating_sub(state >> 3))
                    .max(1),
            ));
        }
    }
}
pub struct Guardian(Option<JoinHandle<()>>);
impl Guardian {
    pub fn start() -> std::io::Result<Self> {
        let s = SHARED.get_or_init(|| Shared {
            start: Instant::now(),
            state: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            idle_waiting: AtomicBool::new(false),
            worker: OnceLock::new(),
            alarms: AtomicU64::new(0),
        });
        if s.worker.get().is_some() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "guardian already started",
            ));
        }
        let worker = thread::Builder::new()
            .name("grafito-guardian".into())
            .stack_size(256 * 1024)
            .spawn(move || watch(s))?;
        let _ = s.worker.set(worker.thread().clone());
        eprintln!("GRAFITO_GUARDIAN_READY scope=session report_only=true deadline_ms={STALL_MS} idle=park");
        Ok(Self(Some(worker)))
    }
}
impl Drop for Guardian {
    fn drop(&mut self) {
        if let Some(s) = SHARED.get() {
            s.stop.store(true, Ordering::Release);
            if let Some(worker) = s.worker.get() {
                worker.unpark();
            }
            if let Some(worker) = self.0.take() {
                let _ = worker.join();
            }
            eprintln!(
                "GRAFITO_GUARDIAN_STOP alarms={} action=report_only",
                s.alarms.load(Ordering::Relaxed)
            );
        }
    }
}
pub fn mark(stage: Stage) {
    if let Some(s) = SHARED.get() {
        let previous = s.state.swap(pack(ms(s), stage), Ordering::SeqCst);
        // Avoid waking on every frame. Wake only when worker is parked idle.
        if previous == 0 && s.idle_waiting.load(Ordering::SeqCst) {
            if let Some(worker) = s.worker.get() {
                worker.unpark();
            }
        }
    }
}
pub fn idle() {
    if let Some(s) = SHARED.get() {
        s.state.store(0, Ordering::Release);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_never_alarms_and_deadline_is_monotone() {
        assert_eq!(overdue(0, u64::MAX), None);
        let state = pack(10, Stage::Vulkan);
        assert_eq!(name(state), "vulkan");
        assert_eq!(overdue(state, 9), None);
        assert_eq!(overdue(state, 3009), None);
        assert_eq!(overdue(state, 3010), Some(3000));
    }
    #[test]
    fn progress_and_stage_identity_reset_deadline() {
        let state = pack(2000, Stage::Kms);
        assert_eq!(overdue(state, 4999), None);
        let next = pack(4999, Stage::Restore);
        assert_eq!(overdue(next, 5000), None);
        assert_ne!(state, next);
        assert_eq!(name(next), "restore");
    }

    #[test]
    fn real_worker_reports_stall_once_without_touching_the_renderer() {
        let shared = Shared {
            start: Instant::now() - Duration::from_secs(4),
            state: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            idle_waiting: AtomicBool::new(false),
            worker: OnceLock::new(),
            alarms: AtomicU64::new(0),
        };
        thread::scope(|scope| {
            let worker = scope.spawn(|| watch(&shared));
            // Local, independent state: no global guardian and no hardware.
            thread::sleep(Duration::from_millis(10));
            assert_eq!(shared.alarms.load(Ordering::Relaxed), 0);
            shared.state.store(pack(0, Stage::Vulkan), Ordering::SeqCst);
            worker.thread().unpark();
            let end = Instant::now() + Duration::from_secs(2);
            while shared.alarms.load(Ordering::Acquire) == 0 && Instant::now() < end {
                thread::sleep(Duration::from_millis(5));
            }
            let alarms = shared.alarms.load(Ordering::Acquire);
            shared.state.store(0, Ordering::SeqCst);
            shared.stop.store(true, Ordering::Release);
            worker.thread().unpark();
            worker.join().unwrap();
            assert_eq!(alarms, 1);
        });
    }
}

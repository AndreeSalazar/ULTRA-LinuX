// SPDX-License-Identifier: GPL-2.0-only
//! Bounded evdev record reader. No keys are logged, no allocation per read.
//! Linux evdev returns integral input_event records. Caller retains order,
//! SYN_DROPPED reconciliation and per-device budget.
use std::{io, os::fd::RawFd};
pub const CAPACITY: usize = 32;
pub const DEVICE_BUDGET: usize = 128;
pub struct Batch {
    events: [libc::input_event; CAPACITY],
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Read {
    Records(usize),
    WouldBlock,
    Interrupted,
}
impl Batch {
    pub fn new() -> Self {
        // Linux input_event consists only of integer/timeval fields.
        Self {
            events: unsafe { std::mem::zeroed() },
        }
    }
    pub fn records(&self, n: usize) -> &[libc::input_event] {
        &self.events[..n]
    }
    pub fn read(&mut self, fd: RawFd, budget: usize) -> io::Result<Read> {
        let count = budget.min(CAPACITY);
        if count == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "empty input budget",
            ));
        }
        let size = std::mem::size_of::<libc::input_event>();
        let n = unsafe { libc::read(fd, self.events.as_mut_ptr().cast(), count * size) };
        if n < 0 {
            let err = io::Error::last_os_error();
            return match err.kind() {
                io::ErrorKind::WouldBlock => Ok(Read::WouldBlock),
                io::ErrorKind::Interrupted => Ok(Read::Interrupted),
                _ => Err(err),
            };
        }
        if n == 0 || n as usize % size != 0 || n as usize > count * size {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "input device disconnected or short record",
            ));
        }
        Ok(Read::Records(n as usize / size))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, os::fd::AsRawFd, os::unix::net::UnixStream};
    #[test]
    fn bounded_records_order_and_syscall_count() {
        let (mut tx, rx) = UnixStream::pair().unwrap();
        rx.set_nonblocking(true).unwrap();
        let mut events: [libc::input_event; DEVICE_BUDGET + 3] = unsafe { std::mem::zeroed() };
        for (i, ev) in events.iter_mut().enumerate() {
            ev.type_ = 2;
            ev.code = 0;
            ev.value = i as i32;
        }
        // Fixture initializes all bytes and uses the same ABI as the reader.
        let bytes = unsafe {
            std::slice::from_raw_parts(events.as_ptr().cast::<u8>(), std::mem::size_of_val(&events))
        };
        tx.write_all(bytes).unwrap();
        let mut batch = Batch::new();
        let mut n = 0;
        let mut reads = 0;
        while n < DEVICE_BUDGET {
            let result = batch.read(rx.as_raw_fd(), DEVICE_BUDGET - n).unwrap();
            let Read::Records(count) = result else {
                panic!("fixture incomplete")
            };
            for e in batch.records(count) {
                assert_eq!(e.value, n as i32);
                n += 1;
            }
            reads += 1;
        }
        assert_eq!(reads, 4);
        assert_eq!(n, 128);
        let Read::Records(count) = batch.read(rx.as_raw_fd(), DEVICE_BUDGET).unwrap() else {
            panic!("tail missing")
        };
        assert_eq!(count, 3);
        for (i, e) in batch.records(count).iter().enumerate() {
            assert_eq!(e.value, (128 + i) as i32);
        }
        assert_eq!(
            batch.read(rx.as_raw_fd(), DEVICE_BUDGET).unwrap(),
            Read::WouldBlock
        );
        println!("GRAFITO_EVDEV_BATCH_PASS synthetic_records=128 old_reads=128 batch_reads={reads} order=true");
    }
    #[test]
    fn short_record_zero_budget_and_disconnect_are_errors() {
        let (mut tx, rx) = UnixStream::pair().unwrap();
        rx.set_nonblocking(true).unwrap();
        let mut batch = Batch::new();
        assert_eq!(
            batch.read(rx.as_raw_fd(), 0).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        tx.write_all(&[1]).unwrap();
        assert_eq!(
            batch
                .read(rx.as_raw_fd(), DEVICE_BUDGET)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        drop(tx);
        assert_eq!(
            batch
                .read(rx.as_raw_fd(), DEVICE_BUDGET)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
    }
}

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
/// Only seat-owned nonblocking descriptors; no readiness wait on hot path.
pub fn ready_mask(files:&[std::fs::File])->io::Result<u32>{
    use std::os::fd::AsRawFd;
    if files.is_empty()||files.len()>32{return Err(io::Error::new(io::ErrorKind::InvalidInput,"input fd count"));}
    let mut fds=[libc::pollfd{fd:-1,events:libc::POLLIN,revents:0};32];
    for (p,f) in fds.iter_mut().zip(files){p.fd=f.as_raw_fd();}
    let n=unsafe{libc::poll(fds.as_mut_ptr(),files.len() as libc::nfds_t,0)};
    if n<0{
        let e=io::Error::last_os_error();return if e.kind()==io::ErrorKind::Interrupted{Ok(0)}else{Err(e)};
    }
    let mut ready=0;
    for (i,p) in fds[..files.len()].iter().enumerate(){
        if p.revents&(libc::POLLERR|libc::POLLHUP|libc::POLLNVAL)!=0{return Err(io::Error::new(io::ErrorKind::BrokenPipe,"seat input fd unavailable"));}
        if p.revents&libc::POLLIN!=0{ready|=1u32<<i;}
    }
    Ok(ready)
}
/// EVIOCSCLOCKID: Linux _IOW('E', 0xa0, int), x86_64. Configure only the
/// opened evdev client fd; no system clock changes. Unknown capability is not
/// treated as a comparable monotonic timestamp domain.
pub fn set_monotonic_clock(fd:RawFd)->bool{
    let id:libc::c_int=libc::CLOCK_MONOTONIC;
    (unsafe{libc::ioctl(fd,0x400445a0u32 as libc::Ioctl,&id)})==0
}
pub fn monotonic_us()->Option<u64>{
    let mut ts:libc::timespec=unsafe{std::mem::zeroed()};
    if unsafe{libc::clock_gettime(libc::CLOCK_MONOTONIC,&mut ts)}!=0{return None;}
    let sec=u64::try_from(ts.tv_sec).ok()?;let ns=u64::try_from(ts.tv_nsec).ok()?;
    if ns>=1_000_000_000{return None;}
    sec.checked_mul(1_000_000)?.checked_add(ns/1000)
}
pub fn event_age_us(event:&libc::input_event,now:u64)->Option<u64>{
    let sec=u64::try_from(event.time.tv_sec).ok()?;let us=u64::try_from(event.time.tv_usec).ok()?;
    if us>=1_000_000{return None;}
    let stamp=sec.checked_mul(1_000_000)?.checked_add(us)?;
    if stamp==0{return None;}
    now.checked_sub(stamp)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, os::fd::AsRawFd, os::unix::net::UnixStream};
    #[test]
    fn kernel_age_rejects_unknown_and_future_timestamps(){
        let mut e:libc::input_event=unsafe{std::mem::zeroed()};
        assert_eq!(event_age_us(&e,100),None);
        e.time.tv_sec=2;e.time.tv_usec=100;
        assert_eq!(event_age_us(&e,2_000_200),Some(100));
        assert_eq!(event_age_us(&e,2_000_099),None);
        e.time.tv_usec=1_000_000;assert_eq!(event_age_us(&e,4_000_000),None);
        e.time.tv_sec=-1;e.time.tv_usec=0;assert_eq!(event_age_us(&e,4_000_000),None);
    }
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

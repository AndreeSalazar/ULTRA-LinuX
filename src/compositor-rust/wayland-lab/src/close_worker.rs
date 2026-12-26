// SPDX-License-Identifier: GPL-2.0-only
//! Bounded, non-destructive X11 close queue. No X11 I/O on the compositor thread.
use rustix::{
    event::{poll, PollFd, PollFlags, Timespec},
    io::Errno,
    net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType},
};
use std::{
    io::{self, IoSlice},
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixStream,
    },
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc,
    },
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, EventMask},
    rust_connection::{DefaultStream, PollMode, RustConnection, Stream},
    utils::RawFdContainer,
};

const CAPACITY: usize = 4;
const DEADLINE: Duration = Duration::from_millis(1000);
const CANCEL_INTERVAL: Duration = Duration::from_millis(25);

#[derive(Clone, Debug)]
pub struct SocketIdentity {
    path: PathBuf,
    dev: u64,
    ino: u64,
    uid: u32,
}
impl SocketIdentity {
    pub fn capture(display: u32) -> io::Result<Self> {
        let path = PathBuf::from(format!("/tmp/.X11-unix/X{display}"));
        let m = std::fs::symlink_metadata(&path)?;
        if !m.file_type().is_socket() || m.uid() != rustix::process::geteuid().as_raw() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "unexpected X11 socket type or owner",
            ));
        }
        Ok(Self {
            path,
            dev: m.dev(),
            ino: m.ino(),
            uid: m.uid(),
        })
    }
    fn verify(&self) -> io::Result<()> {
        let m = std::fs::symlink_metadata(&self.path)?;
        if !m.file_type().is_socket()
            || m.dev() != self.dev
            || m.ino() != self.ino
            || m.uid() != self.uid
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "X11 socket identity changed",
            ));
        }
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Sent,
    Unsupported,
    Expired,
    Cancelled,
    DeliveryUncertain(String),
    Error(String),
}
#[derive(Debug, Clone)]
pub struct Report {
    pub id: u64,
    pub xid: u32,
    pub outcome: Outcome,
    pub elapsed_ms: u128,
}
#[derive(Debug)]
struct Job {
    id: u64,
    xid: u32,
    queued: Instant,
    expires: Instant,
    cancel: Arc<AtomicBool>,
}
struct Slot {
    id: u64,
    cancel: Arc<AtomicBool>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Submit {
    Queued,
    Duplicate,
    Full,
    Offline,
}

pub struct CloseQueue {
    tx: SyncSender<Job>,
    rx: Receiver<Report>,
    pending: Vec<Slot>,
}
impl CloseQueue {
    pub fn spawn(socket: SocketIdentity, cookie: [u8; 16]) -> io::Result<Self> {
        Self::spawn_with(move |job| execute(&socket, job, &cookie))
    }
    fn spawn_with(execute: impl Fn(&Job) -> Outcome + Send + 'static) -> io::Result<Self> {
        let (tx, work) = mpsc::sync_channel::<Job>(CAPACITY);
        let (report, rx) = mpsc::sync_channel(CAPACITY);
        std::thread::Builder::new()
            .name("grafito-x11-close".into())
            .spawn(move || {
                while let Ok(job) = work.recv() {
                    let outcome = if job.cancel.load(Ordering::Acquire) {
                        Outcome::Cancelled
                    } else if Instant::now() >= job.expires {
                        Outcome::Expired
                    } else {
                        execute(&job)
                    };
                    // At most CAPACITY outstanding jobs. Never stall a worker on results.
                    if report
                        .try_send(Report {
                            id: job.id,
                            xid: job.xid,
                            outcome,
                            elapsed_ms: job.queued.elapsed().as_millis(),
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            tx,
            rx,
            pending: Vec::with_capacity(CAPACITY),
        })
    }
    pub fn request(&mut self, id: u64, xid: u32) -> Submit {
        if self.pending.iter().any(|p| p.id == id) {
            return Submit::Duplicate;
        }
        if self.pending.len() >= CAPACITY {
            return Submit::Full;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let queued = Instant::now();
        let job = Job {
            id,
            xid,
            queued,
            expires: queued + DEADLINE,
            cancel: cancel.clone(),
        };
        match self.tx.try_send(job) {
            Ok(()) => {
                self.pending.push(Slot { id, cancel });
                Submit::Queued
            }
            Err(mpsc::TrySendError::Full(_)) => Submit::Full,
            Err(mpsc::TrySendError::Disconnected(_)) => Submit::Offline,
        }
    }
    pub fn cancel(&self, id: u64) {
        for p in &self.pending {
            if p.id == id {
                p.cancel.store(true, Ordering::Release);
            }
        }
    }
    pub fn drain(&mut self) -> Vec<Report> {
        let mut out = Vec::new();
        while let Ok(report) = self.rx.try_recv() {
            self.pending.retain(|p| p.id != report.id);
            out.push(report);
        }
        out
    }
}
impl Drop for CloseQueue {
    fn drop(&mut self) {
        for p in &self.pending {
            p.cancel.store(true, Ordering::Release);
        }
    }
}

fn check(deadline: Instant, cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Acquire) {
        return Err(io::Error::new(
            io::ErrorKind::ConnectionAborted,
            "close cancelled",
        ));
    }
    if Instant::now() >= deadline {
        return Err(io::Error::new(io::ErrorKind::TimedOut, "close deadline"));
    }
    Ok(())
}
fn wait_fd(
    fd: &impl rustix::fd::AsFd,
    flags: PollFlags,
    deadline: Instant,
    cancel: &AtomicBool,
) -> io::Result<()> {
    loop {
        check(deadline, cancel)?;
        let time = deadline
            .saturating_duration_since(Instant::now())
            .min(CANCEL_INTERVAL);
        let timeout = Timespec {
            tv_sec: time.as_secs() as i64,
            tv_nsec: time.subsec_nanos() as i64,
        };
        let mut fds = [PollFd::new(fd, flags)];
        match poll(&mut fds, Some(&timeout)) {
            Ok(0) | Err(Errno::INTR) => continue,
            Ok(_) => {
                check(deadline, cancel)?;
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        }
    }
}
struct DeadlineStream {
    inner: DefaultStream,
    deadline: Instant,
    cancel: Arc<AtomicBool>,
    committed: Arc<AtomicBool>,
}
impl DeadlineStream {
    fn new(
        stream: UnixStream,
        deadline: Instant,
        cancel: Arc<AtomicBool>,
        committed: Arc<AtomicBool>,
    ) -> io::Result<Self> {
        let (inner, _) = DefaultStream::from_unix_stream(stream)?;
        Ok(Self {
            inner,
            deadline,
            cancel,
            committed,
        })
    }
    fn cancellation(&self) -> &AtomicBool {
        // Once the send starts, do not mistake a normal client unmap for
        // a cancelled request. The absolute deadline remains enforced.
        static NEVER_CANCEL: AtomicBool = AtomicBool::new(false);
        if self.committed.load(Ordering::Acquire) {
            &NEVER_CANCEL
        } else {
            &self.cancel
        }
    }
    fn check(&self) -> io::Result<()> {
        check(self.deadline, self.cancellation())
    }
}
impl Stream for DeadlineStream {
    fn poll(&self, mode: PollMode) -> io::Result<()> {
        let mut flags = PollFlags::empty();
        if mode.readable() {
            flags |= PollFlags::IN;
        }
        if mode.writable() {
            flags |= PollFlags::OUT;
        }
        wait_fd(&self.inner, flags, self.deadline, self.cancellation())
    }
    fn read(&self, buf: &mut [u8], fds: &mut Vec<RawFdContainer>) -> io::Result<usize> {
        self.check()?;
        self.inner.read(buf, fds)
    }
    fn write(&self, buf: &[u8], fds: &mut Vec<RawFdContainer>) -> io::Result<usize> {
        self.check()?;
        self.inner.write(buf, fds)
    }
    fn write_vectored(
        &self,
        buf: &[IoSlice<'_>],
        fds: &mut Vec<RawFdContainer>,
    ) -> io::Result<usize> {
        self.check()?;
        self.inner.write_vectored(buf, fds)
    }
}
fn connect(
    socket: &SocketIdentity,
    job: &Job,
    committed: Arc<AtomicBool>,
    cookie: &[u8; 16],
) -> Result<RustConnection<DeadlineStream>, Box<dyn std::error::Error>> {
    check(job.expires, &job.cancel)?;
    socket.verify()?;
    // Only the exact filesystem socket created by our lab XWayland.
    // No abstract socket, TCP, inherited DISPLAY or ambient XAUTHORITY.
    let fd = net::socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::NONBLOCK | SocketFlags::CLOEXEC,
        None,
    )?;
    let addr = SocketAddrUnix::new(&socket.path)?;
    match net::connect(&fd, &addr) {
        Ok(()) => (),
        Err(Errno::INPROGRESS) => {
            wait_fd(&fd, PollFlags::OUT, job.expires, &job.cancel)?;
            net::sockopt::socket_error(&fd)??;
        }
        Err(e) => return Err(e.into()),
    }
    socket.verify()?;
    let stream = DeadlineStream::new(
        UnixStream::from(fd),
        job.expires,
        job.cancel.clone(),
        committed,
    )?;
    // Use only the exact cookie generated for our local lab session.
    Ok(RustConnection::connect_to_stream_with_auth_info(
        stream,
        0,
        super::xauth::PROTOCOL.to_vec(),
        cookie.to_vec(),
    )?)
}
/// Probe the authenticated X socket off the compositor thread. DRI3+Present
/// are necessary, not sufficient, for accelerated game presentation.
pub fn probe_dri3(socket: SocketIdentity, cookie: [u8;16]) -> io::Result<Receiver<Result<bool,String>>> {
    let (tx,rx)=mpsc::sync_channel(1);
    std::thread::Builder::new().name("grafito-x11-dri3-probe".into()).spawn(move|| {
        let queued=Instant::now();
        let job=Job{id:0,xid:0,queued,expires:queued+DEADLINE,cancel:Arc::new(AtomicBool::new(false))};
        let result=(|| -> Result<bool,Box<dyn std::error::Error>> {
            let conn=connect(&socket,&job,Arc::new(AtomicBool::new(false)),&cookie)?;
            let dri3=conn.query_extension(b"DRI3")?.reply()?.present;
            let present=conn.query_extension(b"Present")?.reply()?.present;
            Ok(dri3&&present)
        })().map_err(|e|e.to_string());
        let _=tx.send(result);
    })?;
    Ok(rx)
}
fn execute(socket: &SocketIdentity, job: &Job, cookie: &[u8; 16]) -> Outcome {
    let committed = Arc::new(AtomicBool::new(false));
    let work = (|| -> Result<bool, Box<dyn std::error::Error>> {
        let conn = connect(socket, job, committed.clone(), cookie)?;
        let protocols = conn.intern_atom(true, b"WM_PROTOCOLS")?.reply()?.atom;
        let delete = conn.intern_atom(true, b"WM_DELETE_WINDOW")?.reply()?.atom;
        if protocols == 0 || delete == 0 {
            return Ok(false);
        }
        let reply = conn
            .get_property(false, job.xid, protocols, AtomEnum::ATOM, 0, 128)?
            .reply()?;
        if reply.type_ != u32::from(AtomEnum::ATOM)
            || reply.format != 32
            || reply.bytes_after != 0
            || !reply
                .value32()
                .is_some_and(|mut atoms| atoms.any(|a| a == delete))
        {
            return Ok(false);
        }
        // Recheck cancellation immediately before sending. A request already
        // on the wire cannot be recalled; never destroy or kill the target.
        check(job.expires, &job.cancel)?;
        committed.store(true, Ordering::Release);
        let event = ClientMessageEvent::new(32, job.xid, protocols, [delete, 0, 0, 0, 0]);
        conn.send_event(false, job.xid, EventMask::NO_EVENT, event)?
            .check()?;
        conn.flush()?;
        Ok(true)
    })();
    match work {
        Ok(true) => Outcome::Sent,
        Ok(false) => Outcome::Unsupported,
        Err(e) if committed.load(Ordering::Acquire) => Outcome::DeliveryUncertain(e.to_string()),
        Err(_) if job.cancel.load(Ordering::Acquire) => Outcome::Cancelled,
        Err(_) if Instant::now() >= job.expires => Outcome::Expired,
        Err(e) => Outcome::Error(e.to_string()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deadline_on_silent_socket() {
        let (a, _silent) = UnixStream::pair().unwrap();
        let start = Instant::now();
        let stream = DeadlineStream::new(
            a,
            start + Duration::from_millis(60),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        assert_eq!(
            stream.poll(PollMode::Readable).unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
        assert!(start.elapsed() >= Duration::from_millis(50));
        assert!(start.elapsed() < Duration::from_secs(1));
    }
    #[test]
    fn x11_protocol_handshake_has_real_deadline() {
        let (a, _silent) = UnixStream::pair().unwrap();
        let start = Instant::now();
        let stream = DeadlineStream::new(
            a,
            start + Duration::from_millis(60),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        assert!(RustConnection::connect_to_stream(stream, 0).is_err());
        assert!(
            start.elapsed() >= Duration::from_millis(50)
                && start.elapsed() < Duration::from_secs(1)
        );
        eprintln!(
            "GRAFITO_X11_HANDSHAKE_TIMEOUT elapsed_ms={}",
            start.elapsed().as_millis()
        );
    }
    #[test]
    fn cancellation_interrupts_wait() {
        let (a, _silent) = UnixStream::pair().unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let other = cancel.clone();
        let h = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            other.store(true, Ordering::Release);
        });
        let start = Instant::now();
        let stream = DeadlineStream::new(
            a,
            start + DEADLINE,
            cancel,
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        assert_eq!(
            stream.poll(PollMode::Readable).unwrap_err().kind(),
            io::ErrorKind::ConnectionAborted
        );
        assert!(start.elapsed() < Duration::from_millis(500));
        h.join().unwrap();
    }
    #[test]
    fn committed_request_ignores_cancel_but_not_deadline() {
        let (a, _silent) = UnixStream::pair().unwrap();
        let start = Instant::now();
        let stream = DeadlineStream::new(
            a,
            start + Duration::from_millis(40),
            Arc::new(AtomicBool::new(true)),
            Arc::new(AtomicBool::new(true)),
        )
        .unwrap();
        assert_eq!(
            stream.poll(PollMode::Readable).unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
    }
    #[test]
    fn queue_bounded_and_deduplicated_while_peer_stalls() {
        let mut queue = CloseQueue::spawn_with(|job| {
            let (a, _silent) = UnixStream::pair().unwrap();
            let stream = DeadlineStream::new(
                a,
                job.expires,
                job.cancel.clone(),
                Arc::new(AtomicBool::new(false)),
            )
            .unwrap();
            match stream.poll(PollMode::Readable) {
                Err(e) if e.kind() == io::ErrorKind::ConnectionAborted => Outcome::Cancelled,
                Err(e) if e.kind() == io::ErrorKind::TimedOut => Outcome::Expired,
                _ => panic!("unexpected silent peer result"),
            }
        })
        .unwrap();
        let start = Instant::now();
        for id in 1..=4 {
            assert_eq!(queue.request(id, id as u32), Submit::Queued);
        }
        assert_eq!(queue.request(1, 1), Submit::Duplicate);
        assert_eq!(queue.request(5, 5), Submit::Full);
        assert!(start.elapsed() < Duration::from_millis(100));
        queue.cancel(2);
        let mut results = Vec::new();
        let mut ticks = 0;
        while start.elapsed() < Duration::from_secs(2) && results.len() < 4 {
            ticks += 1;
            results.extend(queue.drain());
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(results.len(), 4);
        assert!(ticks >= 50, "caller must remain responsive");
        eprintln!(
            "GRAFITO_X11_QUEUE_STALL ticks={ticks} elapsed_ms={} reports={results:?}",
            start.elapsed().as_millis()
        );
        assert!(results
            .iter()
            .any(|r| r.id == 2 && r.outcome == Outcome::Cancelled));
        assert!(results
            .iter()
            .any(|r| r.id == 1 && r.outcome == Outcome::Expired));
        assert_eq!(queue.request(5, 5), Submit::Queued);
    }
}

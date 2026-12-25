// SPDX-License-Identifier: GPL-2.0-only
//! ULTRA clipboard watcher: no database, media parsing, polling or clipboard data.
//! The one-shot Python helper continues to enforce history privacy and quotas.
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
compile_error!("ULTRA clipboard watcher requires Linux x86_64");
use std::{io, os::raw::c_int, os::unix::process::CommandExt, process::{Child, Command}, thread, time::Duration};

const SIG_BLOCK: c_int = 0;
const SIG_UNBLOCK: c_int = 1;
const SIG_SETMASK: c_int = 2;
const SIGHUP: c_int = 1;
const SIGINT: c_int = 2;
const SIGKILL: c_int = 9;
const SIGTERM: c_int = 15;
const SIGCHLD: c_int = 17;
const P_PID: c_int = 1;
const WNOHANG: c_int = 1;
const WEXITED: c_int = 4;
const WNOWAIT: c_int = 0x01000000;
const HELPER: &str = "/usr/local/bin/ultra-portapapeles";

// Linux x86_64 glibc and musl expose a 128-byte, word-aligned sigset_t.
#[repr(C)]
#[derive(Clone, Copy)]
struct SignalSet { words: [usize; 16] }
 // Linux x86_64 siginfo_t is 128 bytes, aligned to 8 bytes; only the
 // first field (si_signo) is used. Linux sets it to zero if WNOHANG
 // found no waitable child. WNOWAIT pins the child PID until final wait.
#[repr(C, align(8))]
struct ChildInfo { signo: c_int, rest: [u8; 124] }
extern "C" {
    fn waitid(idtype: c_int, id: u32, info: *mut ChildInfo, options: c_int) -> c_int;
    fn signal(sig: c_int, handler: usize) -> usize;
    fn sigemptyset(set: *mut SignalSet) -> c_int;
    fn sigaddset(set: *mut SignalSet, sig: c_int) -> c_int;
    fn pthread_sigmask(how: c_int, set: *const SignalSet, old: *mut SignalSet) -> c_int;
    fn sigwait(set: *const SignalSet, sig: *mut c_int) -> c_int;
    fn setsid() -> c_int;
    fn geteuid() -> u32;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn umask(mask: u32) -> u32;
}
fn pthread_result(code: c_int) -> io::Result<()> {
    if code == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(code)) }
}
fn mask_signals() -> io::Result<(SignalSet, SignalSet)> {
    let mut set = SignalSet { words: [0; 16] };
    let mut old = set;
    // SAFETY: both pointers refer to aligned writable sigset_t values.
    unsafe {
        if sigemptyset(&mut set) != 0 { return Err(io::Error::last_os_error()); }
        for sig in [SIGCHLD, SIGTERM, SIGINT, SIGHUP] {
            if sigaddset(&mut set, sig) != 0 { return Err(io::Error::last_os_error()); }
        }
        pthread_result(pthread_sigmask(SIG_BLOCK, &set, &mut old))?;
    }
    Ok((set, old))
}
fn watcher(kind: &str, old: SignalSet) -> io::Result<Child> {
    let mut command = Command::new("wl-paste");
    command.args(["--type", kind, "--watch", HELPER, "guardar"]);
    // SAFETY: after fork, pre_exec uses only async-signal-safe libc operations.
    // The child restores the prior signal mask and becomes its own session/group,
    // exactly as the former Python start_new_session=True watcher.
    unsafe {
        command.pre_exec(move || {
            // Keep termination signals deliverable even if inherited blocked.
            // The old mask is restored, then our own four signals are unblocked.
            pthread_result(pthread_sigmask(SIG_SETMASK, &old, std::ptr::null_mut()))?;
            let mut unblock = SignalSet { words: [0; 16] };
            if sigemptyset(&mut unblock) != 0 { return Err(io::Error::last_os_error()); }
            for sig in [SIGCHLD, SIGTERM, SIGINT, SIGHUP] {
                if sigaddset(&mut unblock, sig) != 0 { return Err(io::Error::last_os_error()); }
            }
            pthread_result(pthread_sigmask(SIG_UNBLOCK, &unblock, std::ptr::null_mut()))?;
            if setsid() < 0 { return Err(io::Error::last_os_error()); }
            Ok(())
        });
    }
    command.spawn()
}
fn child_exited(child: &Child) -> io::Result<bool> {
    let mut info = ChildInfo { signo: 0, rest: [0; 124] };
    // SAFETY: Linux x86_64 siginfo_t layout, valid writable memory. Do not
    // reap: the child PID must remain reserved until all group signals end.
    let result = unsafe { waitid(P_PID, child.id(), &mut info, WEXITED | WNOHANG | WNOWAIT) };
    if result == 0 { Ok(info.signo != 0) } else { Err(io::Error::last_os_error()) }
}
fn group_signal(child: &Child, sig: c_int) {
    // Confirm this is still our child. If unexpectedly reaped (ECHILD),
    // avoid signalling a possibly recycled process-group ID.
    if child_exited(child).is_err() { return; }
    // Child was created as session leader; negative PID addresses its group,
    // not arbitrary individual processes. Only UID 1000 is permitted to run us.
    if let Ok(pid) = c_int::try_from(child.id()) {
        if pid > 1 { unsafe { kill(-pid, sig); } }
    }
}
fn stop(children: &mut [Child]) {
    for child in children.iter() { group_signal(child, SIGTERM); }
    // Keep leaders unreaped throughout the grace period. This reserves the
    // PID of each session even if a leader dies before its descendants.
    // No group signal is sent after Child::wait.
    if !children.is_empty() {
        thread::sleep(Duration::from_secs(2));
        for child in children.iter() { group_signal(child, SIGKILL); }
    }
    for child in children.iter_mut() { let _ = child.wait(); }
}
fn supervise(children: &mut Vec<Child>, watched: SignalSet, old: SignalSet) -> io::Result<()> {
    for kind in ["text", "image"] { children.push(watcher(kind, old)?); }
    loop {
        // SIGCHLD may report stop or continue, not only exit.
        for child in children.iter_mut() {
            if child_exited(child)? {
                return Err(io::Error::other("El observador Wayland termino; vuelve a abrir el escritorio"));
            }
        }
        let mut sig = 0;
        pthread_result(unsafe { sigwait(&watched, &mut sig) })?;
        match sig {
            SIGTERM | SIGINT | SIGHUP => return Ok(()),
            SIGCHLD => continue,
            _ => return Err(io::Error::other("Senal de observador inesperada")),
        }
    }
}
fn run() -> io::Result<()> {
    if unsafe { geteuid() } != 1000 {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "Abrir como usuario del escritorio"));
    }
    if std::env::args_os().len() != 1 { return Err(io::Error::other("Accion desconocida")); }
        // A launcher can inherit SIGCHLD ignored, which auto-reaps children.
    // Explicitly restore SIG_DFL before spawning so WNOWAIT pins PIDs.
    // Linux x86_64 sighandler_t is pointer-sized; SIG_DFL=0, SIG_ERR=-1.
    unsafe {
        umask(0o077);
        if signal(SIGCHLD, 0) == usize::MAX { return Err(io::Error::last_os_error()); }
    }
    let (watched, old) = mask_signals()?;
    let mut children = Vec::with_capacity(2);
    let result = supervise(&mut children, watched, old);
    stop(&mut children); // includes partially successful startup
    result
}
fn main() {
    if let Err(error) = run() {
        eprintln!("Portapapeles: {error}");
        std::process::exit(1);
    }
}

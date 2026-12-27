// SPDX-License-Identifier: GPL-2.0-only
//! Bounded, seatd-mediated KMS probe. No real modesets or privilege changes.
//! The native libseat API retains a listener and userdata until close_seat.
use crate::Res;
use libloading::Library;
use std::{
    cell::Cell,
    ffi::{c_char, c_int, c_void, CString},
    fs::{self, File},
    io,
    os::{
        fd::FromRawFd,
        unix::{
            ffi::OsStrExt,
            fs::{FileTypeExt, MetadataExt},
        },
    },
    path::Path,
};
type SeatPtr = *mut c_void;
type Close = unsafe extern "C" fn(SeatPtr) -> c_int;
type Dispatch = unsafe extern "C" fn(SeatPtr, c_int) -> c_int;
type OpenDevice = unsafe extern "C" fn(SeatPtr, *const c_char, *mut c_int) -> c_int;
type CloseDevice = unsafe extern "C" fn(SeatPtr, c_int) -> c_int;

#[repr(C)]
struct Listener {
    enable: extern "C" fn(SeatPtr, *mut c_void),
    disable: extern "C" fn(SeatPtr, *mut c_void),
}
struct State {
    active: Cell<bool>,
    revoked: Cell<bool>,
}
extern "C" fn enable(_: SeatPtr, data: *mut c_void) {
    // SAFETY: boxed State lives until the seat closes; callbacks dispatch on this thread.
    unsafe { &*data.cast::<State>() }.active.set(true);
}
extern "C" fn disable(_: SeatPtr, data: *mut c_void) {
    let s = unsafe { &*data.cast::<State>() };
    s.active.set(false);
    s.revoked.set(true);
}
struct Seat {
    raw: SeatPtr,
    state: Box<State>,
    _listener: Box<Listener>,
    close: Close,
    disable: Close,
    dispatch: Dispatch,
    open_device: OpenDevice,
    close_device: CloseDevice,
    _lib: Library,
}
impl Seat {
    fn open() -> Res<Self> {
        // SAFETY: only the documented libseat ABI is used. Library outlives symbols.
        unsafe {
            let lib = Library::new("libseat.so.1")?;
            let open = *lib.get::<unsafe extern "C" fn(*const Listener, *mut c_void) -> SeatPtr>(
                b"libseat_open_seat\0",
            )?;
            let close = *lib.get::<Close>(b"libseat_close_seat\0")?;
            let disable_fn = *lib.get::<Close>(b"libseat_disable_seat\0")?;
            let dispatch = *lib.get::<Dispatch>(b"libseat_dispatch\0")?;
            let open_device = *lib.get::<OpenDevice>(b"libseat_open_device\0")?;
            let close_device = *lib.get::<CloseDevice>(b"libseat_close_device\0")?;
            let mut state = Box::new(State {
                active: Cell::new(false),
                revoked: Cell::new(false),
            });
            let listener = Box::new(Listener { enable, disable });
            let raw = open(&*listener, (&mut *state as *mut State).cast());
            if raw.is_null() {
                return Err(io::Error::last_os_error().into());
            }
            Ok(Self {
                raw,
                state,
                _listener: listener,
                close,
                disable: disable_fn,
                dispatch,
                open_device,
                close_device,
                _lib: lib,
            })
        }
    }
    fn pump(&self, timeout: c_int) -> Res<()> {
        if unsafe { (self.dispatch)(self.raw, timeout) } < 0 {
            return Err(io::Error::last_os_error().into());
        }
        if self.state.revoked.get() {
            return Err("seat revoked; probe aborted".into());
        }
        Ok(())
    }
}
impl Drop for Seat {
    fn drop(&mut self) {
        unsafe {
            if self.state.revoked.get() {
                (self.disable)(self.raw);
            }
            (self.close)(self.raw);
        }
    }
}
fn eligible(status: &str) -> bool {
    let field = |k: &str| status.lines().find_map(|l| l.strip_prefix(k));
    ["Uid:", "Gid:"].iter().all(|k| {
        field(k).is_some_and(|x| {
            let v: Vec<_> = x.split_whitespace().collect();
            v == ["1000"; 4]
        })
    }) && ["CapInh:", "CapPrm:", "CapEff:", "CapBnd:", "CapAmb:"]
        .iter()
        .all(|k| {
            field(k).is_some_and(|x| !x.trim().is_empty() && x.trim().bytes().all(|b| b == b'0'))
        })
        && field("NoNewPrivs:").is_some_and(|x| x.trim() == "1")
}
#[derive(Clone,Copy)]
pub(crate) struct SeatInputs<'a>{pub files:&'a[File],pub monotonic_mask:u32}
pub(crate) fn with_card(
    path: &Path,
    live: bool,
    run: impl FnOnce(File, &dyn Fn(i32) -> Res<()>, SeatInputs<'_>) -> Res<()>,
) -> Res<()> {
    if !eligible(&fs::read_to_string("/proc/self/status")?) {
        return Err("seat probe requires UID/GID 1000, all capabilities zero, NoNewPrivs".into());
    }
    if std::env::var("LIBSEAT_BACKEND").as_deref() != Ok("seatd") {
        return Err("explicit seatd backend required".into());
    }
    let seat = Seat::open()?;
    for _ in 0..20 {
        if seat.state.active.get() {
            break;
        }
        seat.pump(100)?;
    }
    if !seat.state.active.get() || seat.state.revoked.get() {
        return Err("seat not active".into());
    }
    let name = CString::new(path.as_os_str().as_bytes())?;
    let mut fd = -1;
    let id = unsafe { (seat.open_device)(seat.raw, name.as_ptr(), &mut fd) };
    if id < 0 || fd < 0 {
        return Err(io::Error::last_os_error().into());
    }
    // SAFETY: successful open_device transfers a live descriptor to the caller.
    // The closure consumes File, closing the fd before the seat device is released.
    let file = unsafe { File::from_raw_fd(fd) };
    println!("GRAFITO_SEAT_ACQUIRED uid=1000 scope=bounded_session");
    let mut inputs = InputDevices {
        seat: &seat,
        devices: Vec::new(),monotonic_mask:0,
    };
    let result = seat.pump(0).and_then(|_| {
        if live {
            inputs.open()?;
        }
        let files: Vec<File> = inputs
            .devices
            .iter()
            .map(|(_, f)| f.try_clone())
            .collect::<Result<_, _>>()?;
        run(file, &|timeout| seat.pump(timeout), SeatInputs{files:&files,monotonic_mask:inputs.monotonic_mask})
    });
    drop(inputs);
    let close_result = unsafe { (seat.close_device)(seat.raw, id) };
    let pump_result = seat.pump(0);
    result?;
    if close_result < 0 {
        return Err("libseat close_device failed".into());
    }
    pump_result?;
    println!("GRAFITO_SEAT_RELEASE_PASS");
    Ok(())
}
struct InputDevices<'a> {
    seat: &'a Seat,
    devices: Vec<(c_int, File)>,
    monotonic_mask:u32,
}
impl Drop for InputDevices<'_> {
    fn drop(&mut self) {
        for (id, f) in self.devices.drain(..) {
            drop(f);
            unsafe {
                (self.seat.close_device)(self.seat.raw, id);
            }
        }
    }
}
impl InputDevices<'_> {
    fn open(&mut self) -> Res<()> {
        let mut kinds = (0, 0);
        for item in fs::read_dir("/dev/input")? {
            let item = item?;
            let path = item.path();
            let name = item.file_name();
            if !name
                .to_str()
                .and_then(|n| n.strip_prefix("event"))
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            {
                continue;
            }
            let m = fs::symlink_metadata(&path)?;
            if !m.file_type().is_char_device() {
                continue;
            }
            let property = fs::read_to_string(format!(
                "/run/udev/data/c{}:{}",
                libc::major(m.rdev()),
                libc::minor(m.rdev())
            ))
            .unwrap_or_default();
            let keyboard = property.lines().any(|l| l == "E:ID_INPUT_KEYBOARD=1");
            let mouse = property.lines().any(|l| l == "E:ID_INPUT_MOUSE=1");
            if (!mouse && !keyboard)
                || property
                    .lines()
                    .any(|l| l.starts_with("E:ID_SEAT=") && l != "E:ID_SEAT=seat0")
            {
                continue;
            }
            if self.devices.len() >= 32 {
                return Err("too many input devices".into());
            }
            let name = CString::new(path.as_os_str().as_bytes())?;
            let mut fd = -1;
            let id = unsafe { (self.seat.open_device)(self.seat.raw, name.as_ptr(), &mut fd) };
            if id < 0 || fd < 0 {
                return Err(io::Error::last_os_error().into());
            }
            let f = unsafe { File::from_raw_fd(fd) };
            self.devices.push((id, f));
            let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
            if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0
            {
                return Err(io::Error::last_os_error().into());
            }
            if crate::native_input::set_event_clock(fd){self.monotonic_mask|=1u32<<(self.devices.len()-1);}
            kinds.0 += usize::from(keyboard);
            kinds.1 += usize::from(mouse);
        }
        if kinds.0 == 0 || kinds.1 == 0 {
            return Err("require seat keyboard and relative pointer".into());
        }
        println!(
            "GRAFITO_INPUT_SEAT_PASS keyboards={} pointers={} monotonic_fds={} key_logging=false",
            kinds.0, kinds.1,self.monotonic_mask.count_ones()
        );
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const CLEAN: &str = "Uid: 1000 1000 1000 1000\nGid: 1000 1000 1000 1000\nCapInh: 0\nCapPrm: 000\nCapEff: 0\nCapBnd: 0\nCapAmb: 0\nNoNewPrivs: 1\n";
    #[test]
    fn credentials_fail_closed() {
        assert!(eligible(CLEAN));
        for bad in [
            CLEAN.replace("Uid: 1000", "Uid: 0"),
            CLEAN.replace("CapEff: 0", "CapEff: 1"),
            CLEAN.replace("NoNewPrivs: 1", "NoNewPrivs: 0"),
            CLEAN.replace("CapBnd: 0", ""),
        ] {
            assert!(!eligible(&bad));
        }
    }
}

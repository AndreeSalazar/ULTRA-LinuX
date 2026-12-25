// SPDX-License-Identifier: GPL-2.0-only
use std::io::{self, Read, Write};
use std::path::Path;
use std::fs::File;

const LIMIT: usize = 1024 * 1024;
fn snapshot(path: &Path) -> Vec<u8> {
    let mut data = Vec::new();
    if File::open(path).and_then(|f| f.take((LIMIT+1) as u64).read_to_end(&mut data)).is_err() || data.len() > LIMIT {
        data.clear();
    }
    data
}

// The existing Python formatter performs the exact same notification diff,
// but is started only when the root-owned snapshot has actually changed.
// Two bounded, length-prefixed binary strings avoid JSON escaping/framing bugs.
fn frames(mut out: impl Write, old: &[u8], new: &[u8]) -> io::Result<()> {
    for data in [old,new] {
        if data.len() > LIMIT { return Err(io::Error::other("estado USB demasiado grande")); }
        out.write_all(&(data.len() as u32).to_le_bytes())?;
        out.write_all(data)?;
    }
    Ok(())
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::{ffi::CString, os::{fd::{AsRawFd, FromRawFd, OwnedFd},unix::ffi::OsStrExt},
        process::{Command,Stdio}, thread, time::Duration};
    use std::os::raw::{c_char,c_int,c_short};
    const PUBLIC: &str = "/run/ultra-usb";
    const STATE: &str = "estado.json";
    const IN_CLOSE_WRITE:u32=0x8;
    const IN_MOVED_TO:u32=0x80;
    const IN_MOVED_FROM:u32=0x40;
    const IN_CREATE:u32=0x100;
    const IN_DELETE:u32=0x200;
    const IN_DELETE_SELF:u32=0x400;
    const IN_MOVE_SELF:u32=0x800;
    const IN_Q_OVERFLOW:u32=0x4000;
    const IN_IGNORED:u32=0x8000;
    const CHANGE:u32=IN_CLOSE_WRITE|IN_MOVED_TO|IN_MOVED_FROM|IN_CREATE|IN_DELETE;
    const INVALID:u32=IN_DELETE_SELF|IN_MOVE_SELF|IN_Q_OVERFLOW|IN_IGNORED;
    #[repr(C)]
    struct PollFd { fd:c_int, events:c_short, revents:c_short }
    extern "C" {
        fn inotify_init1(flags:c_int)->c_int;
        fn inotify_add_watch(fd:c_int,path:*const c_char,mask:u32)->c_int;
        fn poll(fds:*mut PollFd,nfds:usize,timeout:c_int)->c_int;
        fn geteuid()->u32;
    }
    struct Watch(File);
    impl Watch {
        fn new(dir:&Path)->io::Result<Self> {
            let name = CString::new(dir.as_os_str().as_bytes())?;
            // O_NONBLOCK | O_CLOEXEC on Linux: do not inherit the fd in notifier.
            let raw = unsafe { inotify_init1(0x800|0x80000) };
            if raw<0 {return Err(io::Error::last_os_error());}
            // SAFETY: raw was returned by inotify_init1 and ownership is unique.
            let fd = unsafe { OwnedFd::from_raw_fd(raw) };
            if unsafe { inotify_add_watch(fd.as_raw_fd(), name.as_ptr(), CHANGE|IN_DELETE_SELF|IN_MOVE_SELF) } < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(File::from(fd)))
        }
        // (read snapshot, re-arm watch); timeout reconciles even on dropped events.
        fn wait(&mut self,timeout:c_int)->io::Result<(bool,bool)> {
            let mut p=PollFd{fd:self.0.as_raw_fd(), events:1,revents:0};
            let res=unsafe { poll(&mut p,1,timeout) };
            if res<0 {return Err(io::Error::last_os_error());}
            if res==0 || p.revents & !1 != 0 {return Ok((true,true));}
            let mut data=[0u8;8192];
            match self.0.read(&mut data) {
                Ok(0)=>Ok((true,true)),
                Ok(n)=>Ok(events(&data[..n])),
                Err(e) if e.kind()==io::ErrorKind::WouldBlock =>Ok((false,false)),
                Err(e)=>Err(e),
            }
        }
    }
    fn events(mut data:&[u8])->(bool,bool) {
        let mut changed=false;
        while data.len()>=16 {
            let mask=u32::from_ne_bytes(data[4..8].try_into().unwrap());
            let len=u32::from_ne_bytes(data[12..16].try_into().unwrap()) as usize;
            data=&data[16..];
            if len>data.len()||mask&INVALID!=0{return (true,true);}
            let name=data[..len].split(|b|*b==0).next().unwrap_or_default();
            changed|=mask&CHANGE!=0 && name==STATE.as_bytes();
            data=&data[len..];
        }
        if !data.is_empty(){return (true,true);}
        (changed,false)
    }
    fn notify(old:&[u8],new:&[u8])->io::Result<()> {
        let mut child=Command::new("/usr/local/bin/ultra-usb")
            .arg("--notificar-cambio").stdin(Stdio::piped()).spawn()?;
        let result=frames(child.stdin.take().ok_or_else(||io::Error::other("stdin USB ausente"))?,old,new);
        let status=child.wait()?;
        result?;
        if !status.success(){return Err(io::Error::other("notificador USB fallo"));}
        Ok(())
    }
    pub fn run()->io::Result<()> {
        if unsafe { geteuid() }!=1000 {return Err(io::Error::other("abrir como usuario del escritorio"));}
        if std::env::args_os().len()!=1 {return Err(io::Error::other("Uso: ultra-usb-watch"));}
        let dir=Path::new(PUBLIC);
        let path=dir.join(STATE);
        let mut watch=Watch::new(dir).ok();
        // Already-mounted devices at login are the baseline, not new arrivals.
        let mut known=snapshot(&path);
        loop {
            let (refresh,rearm)=match watch.as_mut() {
                Some(w)=>match w.wait(30_000) {
                    Err(e) if e.kind()==io::ErrorKind::Interrupted =>continue,
                    Err(_)=> (true,true),
                    Ok(value)=>value,
                },
                // At boot, or if this kernel does not offer inotify, preserve
                // the original two-second polling cadence while retrying.
                None=>{thread::sleep(Duration::from_secs(2));(true,true)}
            };
            if rearm {watch=Watch::new(dir).ok();}
            if refresh {
                let now=snapshot(&path);
                if now!=known {
                    if let Err(e)=notify(&known,&now) {eprintln!("USB: {e}");}
                    known=now;
                }
            }
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        fn event(mask:u32,name:&str)->Vec<u8>{
            let mut data=vec![0u8;16];
            data[4..8].copy_from_slice(&mask.to_ne_bytes());
            let len=((name.len()+1+3)/4*4) as u32;
            data[12..16].copy_from_slice(&len.to_ne_bytes());
            data.extend_from_slice(name.as_bytes());
            data.resize(16+len as usize,0);data
        }
        #[test]
        fn only_state_and_overflow_wake(){
            assert_eq!(events(&event(IN_MOVED_TO,"estado.json")),(true,false));
            assert_eq!(events(&event(IN_CLOSE_WRITE,".usb-abc")),(false,false));
            assert_eq!(events(&event(IN_MOVED_TO,"resultado.json")),(false,false));
            assert_eq!(events(&event(IN_Q_OVERFLOW,"")),(true,true));
            assert_eq!(events(&[1,2]),(true,true));
        }
        #[test]
        fn real_atomic_replace_is_observed(){
            let dir=std::env::temp_dir().join(format!("ultra-usb-test-{}",std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            let mut w=Watch::new(&dir).unwrap();
            std::fs::write(dir.join(".usb-test"),b"{}").unwrap();
            assert_eq!(w.wait(1000).unwrap(),(false,false));
            std::fs::rename(dir.join(".usb-test"),dir.join(STATE)).unwrap();
            assert_eq!(w.wait(1000).unwrap(),(true,false));
            assert_eq!(snapshot(&dir.join(STATE)),b"{}");
            std::fs::remove_file(dir.join(STATE)).unwrap();
            assert_eq!(w.wait(1000).unwrap(),(true,false));
            std::fs::remove_dir(&dir).unwrap();
        }
    }
}
#[cfg(target_os="linux")]
fn main(){
    if let Err(e)=linux::run(){eprintln!("USB: {e}");std::process::exit(1)}
}
#[cfg(not(target_os="linux"))]
fn main(){eprintln!("ultra-usb-watch requiere Linux");}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn frame_preserves_both_snapshots(){
        let mut data=vec![];
        frames(&mut data,b"{}",b"[]\n").unwrap();
        assert_eq!(data,b"\x02\0\0\0{}\x03\0\0\0[]\n");
        assert!(frames(&mut data,&vec![0;LIMIT+1],b"").is_err());
    }
}

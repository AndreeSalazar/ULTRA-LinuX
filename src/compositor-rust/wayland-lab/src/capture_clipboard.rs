// SPDX-License-Identifier: GPL-2.0-only
//! Session-owned screenshot offer. Serve the saved file on demand, never render
//! or read back the GPU a second time; no resident writer or clipboard service.
use std::{fs::File, io, os::{fd::OwnedFd,unix::fs::FileExt}, sync::{Arc,atomic::{AtomicUsize,Ordering}}, time::{Duration,Instant}};
use rustix::{event::{poll,PollFd,PollFlags,Timespec},fs::{fcntl_getfl,fcntl_setfl,OFlags}};
pub(super) const PNG:&str="image/png";
const MAX_BYTES:u64=26*1024*1024;
const MAX_WRITERS:usize=4;
static WRITERS:AtomicUsize=AtomicUsize::new(0);

#[derive(Clone,Debug)]
pub(super) struct Screenshot {
    file:Arc<File>,len:u64,
}
#[derive(Clone,Debug)]
pub(super) enum Selection {
    #[cfg(feature="xwayland")]
    X11(u64),
    Screenshot(Screenshot),
}
struct Permit;
impl Drop for Permit {fn drop(&mut self){WRITERS.fetch_sub(1,Ordering::AcqRel);}}
impl Screenshot {
    pub(super) fn new(file:File)->io::Result<Self>{
        let meta=file.metadata()?;
        let len=meta.len();
        if !meta.is_file()||!(8..=MAX_BYTES).contains(&len){return Err(io::Error::new(io::ErrorKind::InvalidInput,"invalid screenshot file size"));}
        let mut signature=[0;8];file.read_exact_at(&mut signature,0)?;
        if &signature!=b"\x89PNG\r\n\x1a\n"{return Err(io::Error::new(io::ErrorKind::InvalidData,"invalid screenshot signature"));}
        Ok(Self{file:Arc::new(file),len})
    }
    pub(super) fn serve(&self,fd:OwnedFd){
        if WRITERS.fetch_update(Ordering::AcqRel,Ordering::Acquire,|n|(n<MAX_WRITERS).then_some(n+1)).is_err(){
            eprintln!("GRAFITO_SCREENSHOT_CLIPBOARD_BUSY");return;
        }
        let permit=Permit;
        let screenshot=self.clone();
        if std::thread::Builder::new().name("grafito-png-clipboard".into()).spawn(move||{
            let _permit=permit;
            if screenshot.write(fd).is_err(){eprintln!("GRAFITO_SCREENSHOT_CLIPBOARD_TRANSFER_FAILED");}
        }).is_err(){eprintln!("GRAFITO_SCREENSHOT_CLIPBOARD_WORKER_FAILED");}
    }
    fn write(&self,fd:OwnedFd)->io::Result<()> {
        // A client may never consume its fd. Never block the compositor or
        // retain unlimited workers; bound each transfer by wall time.
        let flags=fcntl_getfl(&fd)?;fcntl_setfl(&fd,flags|OFlags::NONBLOCK)?;
        let deadline=Instant::now()+Duration::from_secs(4);
        let mut pos=0u64;let mut buffer=vec![0u8;64*1024];
        while pos<self.len {
            let n=(self.len-pos).min(buffer.len() as u64) as usize;
            self.file.read_exact_at(&mut buffer[..n],pos)?;
            let mut offset=0;
            while offset<n {
                if Instant::now()>=deadline{return Err(io::Error::new(io::ErrorKind::TimedOut,"clipboard transfer timed out"));}
                match rustix::io::write(&fd,&buffer[offset..n]){
                    Ok(0)=>return Err(io::Error::new(io::ErrorKind::WriteZero,"clipboard fd closed")),
                    Ok(written)=>offset+=written,
                    Err(rustix::io::Errno::INTR)=>continue,
                    Err(rustix::io::Errno::AGAIN)=>{
                        let mut fds=[PollFd::new(&fd,PollFlags::OUT)];
                        let timeout=Timespec{tv_sec:0,tv_nsec:50_000_000};
                        match poll(&mut fds,Some(&timeout)){
                            Ok(_)=>{if fds[0].revents().intersects(PollFlags::ERR|PollFlags::HUP){return Err(io::Error::new(io::ErrorKind::BrokenPipe,"clipboard reader gone"));}},
                            Err(rustix::io::Errno::INTR)=>continue,
                            Err(e)=>return Err(e.into()),
                        }
                    }
                    Err(e)=>return Err(e.into()),
                }
            }
            pos+=n as u64;
        }
        Ok(())
    }
}

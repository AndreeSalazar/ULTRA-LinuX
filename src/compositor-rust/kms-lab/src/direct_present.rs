// SPDX-License-Identifier: GPL-2.0-only
//! Guarded atomic presentation: blocking rescue or single-outstanding event retirement.
use crate::{gbm_path, Card, Props, Res};
use ultra_compositor_core::frame_transaction::{FrameId,Output};
use drm::control::{self, atomic::AtomicModeReq, AtomicCommitFlags, Device as _, ResourceHandle};
use std::{
    os::fd::{AsFd,AsRawFd},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
/// Bounded histogram of host-observed intervals, not GPU execution time.
pub struct Timing{
    bins:[u64;129],pub count:u64,pub sum_us:u64,pub max_us:u64
}
impl Default for Timing{fn default()->Self{Self{bins:[0;129],count:0,sum_us:0,max_us:0}}}
impl Timing{
    pub fn record(&mut self,d:Duration){self.record_us(d.as_micros().min(u64::MAX as u128) as u64);}
    pub fn record_us(&mut self,us:u64){
        self.count=self.count.saturating_add(1);self.sum_us=self.sum_us.saturating_add(us);
        self.max_us=self.max_us.max(us);
        let b=(us/1000).min(128) as usize;self.bins[b]=self.bins[b].saturating_add(1);
    }
    pub fn mean_us(&self)->u64{if self.count==0{0}else{self.sum_us/self.count}}
    /// Rounded down to a one-ms bucket; 128 means >=128 ms.
    pub fn percentile_ms(&self,pct:u64)->Option<usize>{
        if self.count==0||!(1..=100).contains(&pct){return None}
        let target=((self.count as u128)*u128::from(pct)).div_ceil(100);let mut sum=0u128;
        self.bins.iter().position(|&n|{sum+=u128::from(n);sum>=target})
    }
}
/// Gap classifications are observations, not causal conclusions. In particular
/// DMA and idle can both be seen between flips.
#[derive(Default)]
struct Cadence {all:Timing,without_idle:Timing,idle_only:u64,dma_only:u64,mixed:u64,continuous:u64,long_without_idle:u64}
impl Cadence {
    fn record(&mut self,us:u64,period:u64,idle:bool,dma:bool){
        self.all.record_us(us);
        match (idle,dma){
            (false,false)=>self.continuous+=1,
            (false,true)=>self.dma_only+=1,
            (true,false)=>self.idle_only+=1,
            (true,true)=>self.mixed+=1,
        }
        if !idle{self.without_idle.record_us(us);if us>3*period{self.long_without_idle+=1;}}
    }
    fn report(&self,label:&str){
        println!("GRAFITO_CADENCE scope={label} all={} all_p95_ms={:?} all_p99_ms={:?} all_max_us={} without_idle={} no_idle_p95_ms={:?} no_idle_p99_ms={:?} no_idle_max_us={} continuous={} dma_observed={} idle_observed={} mixed={} long_without_idle={}",
            self.all.count,self.all.percentile_ms(95),self.all.percentile_ms(99),self.all.max_us,self.without_idle.count,self.without_idle.percentile_ms(95),self.without_idle.percentile_ms(99),self.without_idle.max_us,self.continuous,self.dma_only,self.idle_only,self.mixed,self.long_without_idle);
    }
}
/// Explicit opt-in pending QEMU and physical validation. RequireEvent is only
/// reachable from the QEMU-only entry point; unsupported must fail that test.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum PresentMode { Blocking, TryEvent, RequireEvent }
impl PresentMode {
    pub fn persistent_preference()->Self {
        use std::io::Read;
        use std::os::unix::fs::OpenOptionsExt;
        let Some(home)=std::env::var_os("HOME").map(std::path::PathBuf::from)else{return Self::Blocking;};
        if !home.is_absolute(){return Self::Blocking;}
        let Ok(file)=std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK|libc::O_CLOEXEC)
            .open(home.join(".config/grafito-present-mode"))else{return Self::Blocking;};
        if !file.metadata().is_ok_and(|m|m.is_file()&&m.len()<=32){return Self::Blocking;}
        let mut value=String::new();
        if file.take(33).read_to_string(&mut value).is_err()||value.len()>32{return Self::Blocking;}
        Self::parse_preference(&value)
    }
    fn parse_preference(value:&str)->Self {
        if value.trim()=="event"{Self::TryEvent}else{Self::Blocking}
    }
}
mod event_route {
    //! No KMS async tearing flag, no reuse on ambiguous timeout, one pending
    //! transaction per owned CRTC. The drm crate discards atomic user_data;
    //! use the fixed Linux UAPI for the one-property flip so each completion
    //! can echo our unique token. CRTC + token + framebuffer identity retire
    //! ownership; only valid monotonic vblank samples feed the clock.
    use super::*;
    use drm::{Device as _,DriverCapability};
    use ultra_compositor_core::frame_pacing::{Feedback,FrameClock,Refresh,Target};
    use ultra_compositor_core::frame_mailbox::{Advisor,Evidence};
    const EPOCH:u64=1;
    const WAIT_MS:u64=500;
    const SEAT_SLICE_MS:i32=4;
    // Linux UAPI drm_mode_atomic, ioctl DRM_IOWR('d',0xbc,56). Verified
    // against system libdrm headers; no unbounded objects or external pointers.
    #[repr(C)]
    struct AtomicFlip {flags:u32,count_objs:u32,objs_ptr:u64,count_props_ptr:u64,
        props_ptr:u64,prop_values_ptr:u64,reserved:u64,user_data:u64}
    const _:()=assert!(core::mem::size_of::<AtomicFlip>()==56);
    const DRM_MODE_ATOMIC:libc::c_ulong=0xc03864bc;
    const FLIP_COMPLETE:u32=0x02;
    fn submit(card:&Card,plane:u32,property:u32,framebuffer:u32,token:u64)->std::io::Result<()>{
        let objects=[plane];let counts=[1u32];let props=[property];let values=[u64::from(framebuffer)];
        let mut request=AtomicFlip{
            flags:(AtomicCommitFlags::NONBLOCK|AtomicCommitFlags::PAGE_FLIP_EVENT).bits(),count_objs:1,
            objs_ptr:objects.as_ptr() as u64,count_props_ptr:counts.as_ptr() as u64,
            props_ptr:props.as_ptr() as u64,prop_values_ptr:values.as_ptr() as u64,reserved:0,user_data:token};
        // SAFETY: fixed ABI, four stack arrays live through the ioctl; one FB_ID only.
        if unsafe{libc::ioctl(card.as_fd().as_raw_fd(),DRM_MODE_ATOMIC,&mut request)}<0{
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
    #[derive(Clone,Copy,Debug,Eq,PartialEq)]
    struct Flip {token:u64,crtc:u32,raw:u32,stamp:u64}
    /// Parse fixed-length kernel events without unaligned reads or allocating.
    fn parse_batch(mut bytes:&[u8],mut each:impl FnMut(Flip)->Res<()>)->Res<()>{
        while !bytes.is_empty(){
            if bytes.len()<8{return Err("truncated DRM event header".into());}
            let kind=u32::from_ne_bytes(bytes[0..4].try_into()?);
            let len=u32::from_ne_bytes(bytes[4..8].try_into()?) as usize;
            if len<8||len>bytes.len(){return Err("invalid DRM event length".into());}
            if kind==FLIP_COMPLETE{
                if len<32{return Err("truncated DRM flip event".into());}
                let token=u64::from_ne_bytes(bytes[8..16].try_into()?);
                let seconds=u32::from_ne_bytes(bytes[16..20].try_into()?);
                let micros=u32::from_ne_bytes(bytes[20..24].try_into()?);
                let raw=u32::from_ne_bytes(bytes[24..28].try_into()?);
                let crtc=u32::from_ne_bytes(bytes[28..32].try_into()?);
                let stamp=if micros<1_000_000{u64::from(seconds)*1_000_000_000+u64::from(micros)*1000}else{0};
                each(Flip{token,crtc,raw,stamp})?;
            }
            bytes=&bytes[len..];
        }
        Ok(())
    }
    fn read_batch(card:&Card,buf:&mut [u8;4096])->std::io::Result<usize>{
        // SAFETY: sole reader of the owned DRM descriptor after poll readiness.
        let n=unsafe{libc::read(card.as_fd().as_raw_fd(),buf.as_mut_ptr().cast(),buf.len())};
        if n<=0{return Err(if n==0{std::io::Error::new(std::io::ErrorKind::UnexpectedEof,"DRM event fd closed")}else{std::io::Error::last_os_error()});}
        Ok(n as usize)
    }
    pub(super) fn monotonic_ns()->Res<u64>{
        let mut ts:libc::timespec=unsafe{std::mem::zeroed()};
        if unsafe{libc::clock_gettime(libc::CLOCK_MONOTONIC,&mut ts)}!=0{return Err(std::io::Error::last_os_error().into());}
        let secs=u64::try_from(ts.tv_sec)?;
        let nanos=u64::try_from(ts.tv_nsec)?;
        if nanos>=1_000_000_000{return Err("invalid monotonic time".into());}
        Ok(secs.checked_mul(1_000_000_000).and_then(|s|s.checked_add(nanos)).ok_or("monotonic overflow")?)
    }
    fn ready(card:&Card,timeout:i32)->std::io::Result<bool>{
        let mut p=libc::pollfd{fd:card.as_fd().as_raw_fd(),events:libc::POLLIN,revents:0};
        let n=unsafe{libc::poll(&mut p,1,timeout)};
        if n<0{return Err(std::io::Error::last_os_error());}
        if p.revents&(libc::POLLERR|libc::POLLHUP|libc::POLLNVAL)!=0{
            return Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe,"DRM event fd unavailable"));
        }
        Ok(n>0&&p.revents&libc::POLLIN!=0)
    }
    fn nominal_interval(period:u64,slots:u64,elapsed:u64)->bool{
        period>0&&slots>0&&period.checked_mul(slots).is_some_and(|expected|expected.abs_diff(elapsed)<=period/4)
    }
    #[derive(Clone,Copy,Debug,Default)]
    struct Sequence{raw:Option<u32>,expanded:u64,last_ns:u64}
    impl Sequence{
        /// Accept only newer events on this epoch. Unsigned wrap is allowed,
        /// backwards or duplicate events are never used for buffer retirement.
        fn accept(&mut self,raw:u32,stamp:u64,submitted:u64,now:u64,period:u64)->Option<Feedback>{
            // Drivers may stamp the beginning of the active vblank before
            // the ioctl returns; at most one physical period is tolerated.
            if stamp==0||stamp>now||stamp<submitted.saturating_sub(period)||stamp<=self.last_ns{return None;}
            let next=if let Some(previous)=self.raw{
                let delta=raw.wrapping_sub(previous);
                if delta==0||delta>i32::MAX as u32{return None;}
                self.expanded.checked_add(u64::from(delta))?
            }else{u64::from(raw)};
            self.raw=Some(raw);self.expanded=next;self.last_ns=stamp;
            Some(Feedback{epoch:EPOCH,sequence:next,timestamp_ns:stamp})
        }
    }
    #[derive(Clone,Copy)]
    struct PendingCommit{token:u64,framebuffer:u32,submitted:u64,deadline:Instant,matched:bool}
    pub(super) struct Route{
        crtc:control::crtc::Handle,period_ns:u64,mhz:u32,sequence:Sequence,
        clock:Option<FrameClock>,last:Option<Feedback>,pub(super) confirmed:u64,
        rejected_events:u64,predicted:Option<Target>,intervals:Timing,pub(super) skipped_slots:u64,
        strict:bool,token:u64,feedback_valid:u64,feedback_unavailable:u64,
        pending:Option<PendingCommit>,advisor:Advisor,fixed_refresh:bool,
    }
    /// Token-matched event separately carries optional valid VBlank feedback.
    pub(super) enum Outcome{Confirmed(Option<Feedback>),Unsupported}
    pub(super) enum Submission{Accepted,Unsupported}
    impl Route{
        pub(super) fn open(card:&Card,crtc:control::crtc::Handle,mhz:u32,strict:bool)->Res<Option<Self>>{
            let supported=card.get_driver_capability(DriverCapability::MonotonicTimestamp).unwrap_or(0)==1
                && card.get_driver_capability(DriverCapability::CRTCInVBlankEvent).unwrap_or(0)==1;
            if !supported||mhz==0 {
                if strict{return Err("required CRTC/timestamp event capabilities unavailable".into());}
                eprintln!("GRAFITO_KMS_EVENT_FALLBACK reason=capabilities mode=blocking");
                return Ok(None)
            }
            // Unknown/active VRR must not feed a fixed-refresh triple advice.
            // Read once per owned modeset; no hot-path property query.
            let fixed_refresh=Props::read(card,crtc).ok().and_then(|p|p.get("VRR_ENABLED").ok()).is_some_and(|(_,value)|value==0);
            // No queued events may survive into this epoch. A bounded drain
            // avoids matching a prior modeset. There is no other reader of fd.
            for _ in 0..8{
                if !ready(card,0)?{return Ok(Some(Self{crtc,period_ns:1_000_000_000_000/u64::from(mhz),mhz,
                    sequence:Sequence::default(),clock:None,last:None,confirmed:0,rejected_events:0,
                    predicted:None,intervals:Timing::default(),skipped_slots:0,strict,token:0,feedback_valid:0,feedback_unavailable:0,
                    pending:None,advisor:Advisor::default(),fixed_refresh}));}
                let mut buf=[0u8;4096];let n=read_batch(card,&mut buf)?;
                parse_batch(&buf[..n],|_|Ok(()))?;
            }
            if strict{return Err("DRM queue not quiescent".into());}
            eprintln!("GRAFITO_KMS_EVENT_FALLBACK reason=nonempty_queue mode=blocking");
            Ok(None)
        }
        /// Submit exactly once. The accepted token remains owned through
        /// event collection AND framebuffer verification; never resubmit an
        /// accepted commit even if its event is lost.
        pub(super) fn begin(&mut self,card:&Card,plane:u32,property:u32,framebuffer:u32)->Res<Submission>{
            if self.pending.is_some(){return Err("KMS route already owns a commit".into());}
            let submitted=monotonic_ns()?;
            self.token=self.token.checked_add(1).ok_or("atomic token exhausted")?;
            let token=self.token;
            match submit(card,plane,property,framebuffer,token){
                Ok(())=>{
                    self.pending=Some(PendingCommit{token,framebuffer,submitted,deadline:Instant::now()+Duration::from_millis(WAIT_MS),matched:false});
                    Ok(Submission::Accepted)
                }
                Err(e) if !self.strict&&matches!(e.raw_os_error(),Some(libc::EINVAL)|Some(libc::EOPNOTSUPP)|Some(libc::ENOSYS))=>{
                    eprintln!("GRAFITO_KMS_EVENT_FALLBACK reason=explicit_reject errno={:?}",e.raw_os_error());
                    Ok(Submission::Unsupported)
                }
                Err(e)=>Err(e.into()),
            }
        }
        /// The producer may prepare a different, free slot between begin and
        /// collect. There is still only one accepted kernel commit.
        pub(super) fn collect(&mut self,card:&Card,pump:&dyn Fn(i32)->Res<()>,on_timeout:&mut dyn FnMut()->Res<()>)->Res<Option<Feedback>>{
            let p=self.pending.ok_or("no KMS commit to collect")?;
            if p.matched{return Err("KMS commit event already collected".into());}
            let token=p.token;let submitted=p.submitted;let deadline=p.deadline;
            loop {
                // Do not break on STOP while commit ownership is unresolved.
                // Seat revoke aborts to the existing restore/seat path.
                pump(0)?;
                let left=deadline.saturating_duration_since(Instant::now());
                if left.is_zero(){eprintln!("GRAFITO_KMS_EVENT_TIMEOUT token={token} rejected={} confirmed={}",self.rejected_events,self.confirmed);return Err("KMS event timeout: accepted commit unresolved; abort without reusing either framebuffer".into());}
                let ms=left.as_millis().clamp(1,SEAT_SLICE_MS as u128) as i32;
                match ready(card,ms){
                    Err(e) if e.kind()==std::io::ErrorKind::Interrupted=>continue,
                    Err(e)=>return Err(e.into()),Ok(false)=>{on_timeout()?;continue},Ok(true)=>{}
                }
                let mut buf=[0u8;4096];
                let n=match read_batch(card,&mut buf){
                    Ok(v)=>v,Err(e) if matches!(e.kind(),std::io::ErrorKind::Interrupted|std::io::ErrorKind::WouldBlock)=>continue,
                    Err(e)=>return Err(e.into())
                };
                let mut matched=None;
                parse_batch(&buf[..n],|f|{
                    if f.crtc!=u32::from(self.crtc)||f.token!=token{self.rejected_events+=1;return Ok(());}
                    if matched.replace(f).is_some(){return Err("multiple matching events for one pending commit".into());}
                    Ok(())
                })?;
                if let Some(f)=matched{
                    // Some virtual drivers provide fake vblank events (constant
                    // sequence or zero stamp). Token still proves the commit;
                    // do not claim or predict a physical refresh from bad data.
                    let feedback=self.sequence.accept(f.raw,f.stamp,submitted,monotonic_ns()?,self.period_ns);
                    if self.strict{println!("GRAFITO_KMS_EVENT_MATCH token={} crtc={} raw_sequence={} timestamp_ns={} feedback_valid={}",f.token,f.crtc,f.raw,f.stamp,feedback.is_some());}
                    self.pending.as_mut().ok_or("pending route lost")?.matched=true;
                    return Ok(feedback);
                }
            }
        }
        pub(super) fn submit_wait(&mut self,card:&Card,plane:u32,property:u32,framebuffer:u32,pump:&dyn Fn(i32)->Res<()>,on_timeout:&mut dyn FnMut()->Res<()>)->Res<Outcome>{
            match self.begin(card,plane,property,framebuffer)?{
                Submission::Unsupported=>Ok(Outcome::Unsupported),
                Submission::Accepted=>Ok(Outcome::Confirmed(self.collect(card,pump,on_timeout)?)),
            }
        }
        /// Feedback is published ONLY after ioctl completion AND framebuffer
        /// identity verification in the parent transaction. Predictions are
        /// diagnostic for this first adapter, not an active limiter.
        pub(super) fn retire(&mut self,verified_fb:u32,f:Option<Feedback>,work_ns:u64,continuous:bool)->Res<()>{
            let p=self.pending.ok_or("no KMS commit to retire")?;
            if !p.matched||p.framebuffer!=verified_fb{return Err("KMS retire before matched event/framebuffer".into());}
            self.pending=None;
            self.confirmed+=1;
            let Some(f)=f else{
                self.feedback_unavailable+=1;self.predicted=None;
                // No extrapolation across invalid clock evidence. Keep the
                // sequence guard but create a new clock on the next valid event.
                self.last=None;self.clock=None;self.advisor=Advisor::default();return Ok(());
            };
            self.feedback_valid+=1;
            let has_interval=self.last.is_some();
            let fixed_interval=self.fixed_refresh&&self.last.is_some_and(|old|nominal_interval(self.period_ns,f.sequence-old.sequence,f.timestamp_ns-old.timestamp_ns));
            let missed=self.last.is_some_and(|old|f.sequence-old.sequence>1);
            self.advisor.observe(Evidence{fixed_clock_valid:fixed_interval,continuous,
                period_ns:self.period_ns,work_ns,missed_refresh:missed});
            if let Some(old)=self.last{
                self.intervals.record_us((f.timestamp_ns-old.timestamp_ns)/1000);
                self.skipped_slots=self.skipped_slots.saturating_add(f.sequence-old.sequence-1);
            }
            if self.fixed_refresh{
                if fixed_interval&&self.clock.is_some(){
                    self.clock.as_mut().unwrap().observe(f).map_err(|e|format!("frame clock observe {e:?}"))?;
                }else{
                    // Restart the anchor after a non-nominal interval.
                    self.clock=Some(FrameClock::new(Refresh::FixedMilliHz(self.mhz),f).map_err(|e|format!("frame clock init {e:?}"))?);
                }
            }else{self.clock=None;}
            self.last=Some(f);
            self.predicted=if has_interval&&fixed_interval{
                let now=monotonic_ns()?;
                self.clock.as_ref().and_then(|c|c.target(now,work_ns.min(self.period_ns),None).ok())
            }else{None};
            Ok(())
        }
        pub(super) fn report(&self){
            let(slow,fast)=self.advisor.streaks();
            println!("GRAFITO_MAILBOX_ADVICE mode={:?} slow_streak={slow} fast_streak={fast} fixed_clock={} scope=diagnostic_only active=false",self.advisor.advice(),self.fixed_refresh);
            println!("GRAFITO_KMS_EVENT_STATS confirmed={} rejected_events={} feedback_valid={} feedback_unavailable={} skipped_vblank_slots_including_idle={} event_interval_p95_ms={:?} event_interval_p99_ms={:?} predicted_sequence={:?} predicted_start_ns={:?} scope=kernel_monotonic_feedback predicted_only=true",
                self.confirmed,self.rejected_events,self.feedback_valid,self.feedback_unavailable,self.skipped_slots,self.intervals.percentile_ms(95),self.intervals.percentile_ms(99),
                self.predicted.map(|t|t.sequence),self.predicted.map(|t|t.start_ns));
        }
    }
    #[cfg(test)]
    mod tests{
        use super::*;
        #[test]fn nominal_period_evidence_is_bounded(){
            assert!(nominal_interval(13_338_000,2,26_676_000));
            assert!(nominal_interval(13_338_000,1,14_000_000));
            assert!(!nominal_interval(13_338_000,1,100_000));
            assert!(!nominal_interval(13_338_000,2,13_338_000));
            assert!(!nominal_interval(u64::MAX,2,0));
        }
        #[test]fn rejects_stale_duplicate_future_and_accepts_wrap(){
            let mut s=Sequence::default();
            assert!(s.accept(1,0,100,200,20).is_none());
            assert!(s.accept(1,70,100,200,20).is_none());
            assert!(s.accept(1,201,100,200,20).is_none());
            assert_eq!(s.accept(u32::MAX,100,100,200,20).unwrap().sequence,u64::from(u32::MAX));
            assert!(s.accept(u32::MAX,110,110,200,20).is_none());
            assert!(s.accept(u32::MAX-1,112,110,200,20).is_none());
            assert_eq!(s.accept(0,120,120,200,20).unwrap().sequence,u64::from(u32::MAX)+1);
            assert!(s.accept(1,119,120,200,20).is_none());
            assert_eq!(s.accept(2,160,150,200,20).unwrap().sequence,u64::from(u32::MAX)+3);
        }
        #[test]fn token_and_crtc_survive_fake_vblank_and_malformed_input(){
            let mut bytes=[0u8;32];bytes[0..4].copy_from_slice(&FLIP_COMPLETE.to_ne_bytes());
            bytes[4..8].copy_from_slice(&32u32.to_ne_bytes());bytes[8..16].copy_from_slice(&9u64.to_ne_bytes());
            bytes[28..32].copy_from_slice(&37u32.to_ne_bytes());
            let mut parsed=None;
            parse_batch(&bytes,|f|{parsed=Some(f);Ok(())}).unwrap();
            let f=parsed.unwrap();assert_eq!((f.token,f.crtc,f.raw,f.stamp),(9,37,0,0));
            assert_ne!(f.token,10);assert_ne!(f.crtc,38);
            assert!(Sequence::default().accept(f.raw,f.stamp,100,200,20).is_none());
            assert!(parse_batch(&bytes[..31],|_|Ok(())).is_err());
            bytes[4..8].copy_from_slice(&0u32.to_ne_bytes());
            assert!(parse_batch(&bytes,|_|Ok(())).is_err());
        }
        #[test]fn monotonic_clock_is_valid(){
            let a=monotonic_ns().unwrap();let b=monotonic_ns().unwrap();assert!(a>0&&b>=a);
        }
    }
}
static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}
pub fn install_signals() -> Res<()> {
    STOP.store(false, Ordering::Relaxed);
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = stop as *const () as usize;
        libc::sigemptyset(&mut action.sa_mask);
        action.sa_flags = libc::SA_RESTART;
        for s in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            if libc::sigaction(s, &action, std::ptr::null_mut()) != 0 {
                return Err(std::io::Error::last_os_error().into());
            }
        }
    }
    Ok(())
}
fn timing(
    m: control::Mode,
) -> (
    u32,
    (u16, u16),
    (u16, u16, u16),
    (u16, u16, u16),
    u16,
    u16,
    u32,
    u32,
) {
    (
        m.clock(),
        m.size(),
        m.hsync(),
        m.vsync(),
        m.hskew(),
        m.vscan(),
        m.vrefresh(),
        m.flags().bits(),
    )
}
fn values<H: ResourceHandle>(card: &Card, object: H, names: &[&str]) -> Res<Vec<u64>> {
    let p = Props::read(card, object)?;
    names.iter().map(|n| p.get(n).map(|(_, v)| v)).collect()
}
const PLANE: &[&str] = &[
    "FB_ID", "CRTC_ID", "SRC_X", "SRC_Y", "SRC_W", "SRC_H", "CRTC_X", "CRTC_Y", "CRTC_W", "CRTC_H",
];
const FLAGS: AtomicCommitFlags = AtomicCommitFlags::ALLOW_MODESET;
struct Saved<'a> {
    card: &'a Card,
    blob: Option<u64>,
    restore: AtomicModeReq,
    committed: bool,
    pump: &'a dyn Fn(i32) -> Res<()>,
}
impl Drop for Saved<'_> {
    fn drop(&mut self) {
        if self.committed {
            crate::guardian::mark(crate::guardian::Stage::Restore);
            if (self.pump)(0).is_ok() {
                for attempt in 0..4 {
                    match self.card.atomic_commit(FLAGS, self.restore.clone()) {
                        Ok(())=>{eprintln!("GRAFITO_EMERGENCY_RESTORE_COMMIT");break;}
                        Err(e) if e.raw_os_error()==Some(libc::EBUSY)&&attempt<3=>{
                            if (self.pump)(10).is_err(){eprintln!("GRAFITO_SEAT_REVOKED_DRIVER_RESTORE_ONLY");break;}
                        }
                        Err(e)=>{eprintln!("GRAFITO_EMERGENCY_RESTORE_FAIL {e}");break;}
                    }
                }
            } else {
                eprintln!("GRAFITO_SEAT_REVOKED_DRIVER_RESTORE_ONLY")
            }
        }
        if let Some(b) = self.blob.take() {
            let _ = self.card.destroy_property_blob(b);
        }
    }
}
/// Shared modeset ownership for both the two-buffer session and the
/// experimental three-buffer lab. Every candidate and the restore request
/// pass TEST_ONLY before the first scanout; normal and emergency restore share
/// the same Saved guard. No frame resource is retired by a timing guess.
struct ActiveOutput<'a>{
    saved:Saved<'a>,
    con:control::connector::Handle,
    crtc:control::crtc::Handle,
    plane:control::plane::Handle,
    fbprop:control::property::Handle,
    prior_mode:Option<control::Mode>,
    prior_fb:Option<control::framebuffer::Handle>,
    prior_con:Vec<u64>,prior_crtc:Vec<u64>,prior_plane:Vec<u64>,
}
impl<'a> ActiveOutput<'a>{
    fn open(card:&'a Card,con:control::connector::Handle,crtc:control::crtc::Handle,plane:control::plane::Handle,
        mode:control::Mode,fbs:&[control::framebuffer::Handle],new_blob:u64,pump:&'a dyn Fn(i32)->Res<()>)->Res<Self>{
        if !(1..=3).contains(&fbs.len())||fbs.iter().enumerate().any(|(i,f)|fbs[..i].contains(f)){
            return Err("framebuffer roster must be unique and bounded".into());
        }
        let prior = card.get_crtc(crtc)?;
        let prior_con = values(card, con, &["CRTC_ID"])?;
        let prior_crtc = values(card, crtc, &["ACTIVE"])?;
        let prior_plane = values(card, plane, PLANE)?;
        // Refuse to steal an active overlay or cursor from another session.
        for h in card.plane_handles()? {
            if h != plane
                && card.get_plane(h)?.crtc() == Some(crtc)
                && card.get_plane(h)?.framebuffer().is_some()
            {
                return Err("another plane is active; refusing takeover".into());
            }
        }
        let (mut req, restore, fbprop) =
            gbm_path::build_request(card, con, crtc, plane, mode, new_blob)?;
        let fb = fbs[0];
        req.add_raw_property(plane.into(), fbprop, u32::from(fb) as u64);
        let blob = prior
            .mode()
            .map(|m| card.create_property_blob(&m).map(Into::into))
            .transpose()?;
        let mut saved = Saved {
            card,
            blob,
            restore,
            committed: false,
            pump,
        };
        if let Some(b)=saved.blob{
            saved.restore.add_raw_property(crtc.into(), Props::read(card, crtc)?.get("MODE_ID")?.0,b);
        }
        crate::guardian::mark(crate::guardian::Stage::Kms);
        pump(0)?;
        card.atomic_commit(FLAGS | AtomicCommitFlags::TEST_ONLY, req.clone())?;
        card.atomic_commit(FLAGS | AtomicCommitFlags::TEST_ONLY, saved.restore.clone())?;
        for &other in fbs.iter().skip(1) {
            // Test full geometry as well; CRTC may be inactive before initial commit.
            let (mut initial, _, _) = gbm_path::build_request(card, con, crtc, plane, mode, new_blob)?;
            initial.add_raw_property(plane.into(), fbprop, u32::from(other) as u64);
            card.atomic_commit(FLAGS | AtomicCommitFlags::TEST_ONLY, initial)?;
        }
        println!("GRAFITO_DIRECT_PREFLIGHT_PASS both_requests=true framebuffer_count={}",fbs.len());
        if STOP.load(Ordering::Relaxed) {
            return Err("cancelled before modeset".into());
        }
        pump(0)?;
        card.atomic_commit(FLAGS, req)?;
        saved.committed = true;
        let observed=card.get_crtc(crtc)?;
        if observed.framebuffer()!=Some(fb)||card.get_plane(plane)?.framebuffer()!=Some(fb)
            ||!observed.mode().is_some_and(|m|timing(m)==timing(mode)){
            return Err("initial scanout framebuffer/mode mismatch".into());
        }
        crate::telemetry::startup_mark("first_modeset");
        Ok(Self{saved,con,crtc,plane,fbprop,prior_mode:prior.mode(),prior_fb:prior.framebuffer(),
            prior_con,prior_crtc,prior_plane})

    }
    fn verify_fb(&self,fb:control::framebuffer::Handle)->Res<()>{
        if self.saved.card.get_crtc(self.crtc)?.framebuffer()!=Some(fb)
            ||self.saved.card.get_plane(self.plane)?.framebuffer()!=Some(fb){
            return Err("page flip framebuffer mismatch".into());
        }
        Ok(())
    }
    fn restore(&mut self)->Res<()>{
        crate::guardian::mark(crate::guardian::Stage::Restore);
        (self.saved.pump)(0)?;
        let card=self.saved.card;
        card.atomic_commit(FLAGS|AtomicCommitFlags::TEST_ONLY,self.saved.restore.clone())?;
        card.atomic_commit(FLAGS,self.saved.restore.clone())?;
        let after=card.get_crtc(self.crtc)?;
        if after.mode().map(timing)!=self.prior_mode.map(timing)
            ||after.framebuffer()!=self.prior_fb
            ||values(card,self.con,&["CRTC_ID"])?!=self.prior_con
            ||values(card,self.crtc,&["ACTIVE"])?!=self.prior_crtc
            ||values(card,self.plane,PLANE)?!=self.prior_plane{
            return Err("rollback properties mismatch".into());
        }
        self.saved.committed=false;
        crate::guardian::mark(crate::guardian::Stage::Cleanup);
        println!("GRAFITO_DIRECT_RESTORE_PASS interrupted={}",STOP.load(Ordering::Relaxed));
        Ok(())
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Idle,
    /// The step has already blocked on a bounded readiness wait.
    /// Do not delay the event by waiting again on the seat socket.
    AlreadyWaited,
    DmaWaited,
    DmaDeferred,
    /// A pending/confirmed observer did not advance output state.
    Observed,
    Flip(FrameId),
    Stop,
}
/// The output coordinator has the sole right to announce confirmed flips.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum FramePhase{Prepare{front:usize},WaitingForFlip,Confirmed{tx:FrameId}}
/// Only unresolved work (e.g. an unsignalled DMA fence) or an unbound
/// laboratory idle step needs a separate yield. Seat is still dispatched
/// at the beginning of every iteration, and before any modeset/flip.
fn extra_idle_seat_wait(step:Step, double_buffered:bool)->Option<i32>{
    (matches!(step,Step::Idle|Step::DmaDeferred)&&double_buffered).then_some(1)
}
pub fn once(
    card: &Card,
    con: control::connector::Handle,
    crtc: control::crtc::Handle,
    plane: control::plane::Handle,
    mode: control::Mode,
    fb: control::framebuffer::Handle,
    new_blob: u64,
    hold_ms: u64,
    pump: &dyn Fn(i32) -> Res<()>,
) -> Res<()> {
    loop_frames(
        card,
        con,
        crtc,
        plane,
        mode,
        &[fb],
        new_blob,
        hold_ms,
        PresentMode::Blocking,
        pump,
        &mut |_,_| Ok(Step::Idle),
    )
}
pub fn loop_frames(
    card: &Card,
    con: control::connector::Handle,
    crtc: control::crtc::Handle,
    plane: control::plane::Handle,
    mode: control::Mode,
    fbs: &[control::framebuffer::Handle],
    new_blob: u64,
    hold_ms: u64,
    present_mode: PresentMode,
    pump: &dyn Fn(i32) -> Res<()>,
    step: &mut dyn FnMut(FramePhase,&mut Output) -> Res<Step>,
) -> Res<()> {
    if (!(1000..=60000).contains(&hold_ms) && !(hold_ms==0 && fbs.len()==2))
        || !(1..=2).contains(&fbs.len())
        || (fbs.len() == 2 && fbs[0] == fbs[1])
    {
        return Err("hold outside bounded interval".into());
    }
    let mut active_output=ActiveOutput::open(card,con,crtc,plane,mode,fbs,new_blob,pump)?;
    let fbprop=active_output.fbprop;
    println!("GRAFITO_DIRECT_SCANOUT fb_match=true mode={}x{} hold_ms={hold_ms}",mode.size().0,mode.size().1);
    let deadline = (hold_ms!=0).then(||Instant::now()+Duration::from_millis(hold_ms));
    if deadline.is_none(){println!("GRAFITO_SESSION_UNTIMED exit=super_shift_m");}
    let mut ownership=Output::new();
    let mut front = 0usize;
    let mut flips = 0usize;
    let started=Instant::now();let mut last_flip=None;
    let mut active=Timing::default();let mut kms_wait=Timing::default();
    let mut post_query=Timing::default();let mut step_ready=Timing::default();
    let mut waited_rounds=0u64;let mut extra_yields=0u64;
    let mut idle_gaps=0u64;let mut late_active=0u64;
    let mut classified=Cadence::default();let mut classified_window=Cadence::default();let(mut idle_seen,mut dma_seen)=(false,false);
    let mut interval_window=Timing::default();let mut window_time=Instant::now();let mut window_flips=0u64;
    let mut window_late=0u64;let mut window_idle_or_slow=0u64;
    let exact_mhz=crate::mode_refresh_millihz(mode);
    let mut event_route=if fbs.len()==2&&present_mode!=PresentMode::Blocking{
        event_route::Route::open(card,crtc,exact_mhz,present_mode==PresentMode::RequireEvent)?
    }else{None};
    println!("GRAFITO_KMS_PRESENT_MODE mode={} requested={present_mode:?} single_pending=true",if event_route.is_some(){"event"}else{"blocking"});
    let mut event_confirmed=0u64;let mut blocking_confirmed=0u64;
    let period_us=1_000_000_000/u64::from(exact_mhz.max(1));
    while !STOP.load(Ordering::Relaxed) && deadline.is_none_or(|d|Instant::now()<d) {
        // No fixed 8ms sleep before a ready double-buffer frame; blocking
        // KMS atomic commit is the physical vblank governor. Idle path yields.
        pump(if fbs.len()==2{0}else{8})?;
        if STOP.load(Ordering::Relaxed) {
            break;
        }
        crate::guardian::mark(crate::guardian::Stage::Dispatch);
        let begin_step=Instant::now();
        let action=step(FramePhase::Prepare{front},&mut ownership)?;
        if !matches!(action,Step::Flip(_))&&!ownership.is_idle(){return Err("unretired render transaction".into());}
        match action {
            Step::Idle | Step::AlreadyWaited | Step::DmaWaited | Step::DmaDeferred => {
                crate::guardian::idle();
                if matches!(action,Step::AlreadyWaited|Step::DmaWaited){waited_rounds=waited_rounds.saturating_add(1);}
                idle_seen|=matches!(action,Step::Idle|Step::AlreadyWaited);dma_seen|=matches!(action,Step::DmaWaited|Step::DmaDeferred);
                if let Some(ms)=extra_idle_seat_wait(action,fbs.len()==2){pump(ms)?;extra_yields=extra_yields.saturating_add(1);}
            }
            Step::Stop => break,
            Step::Observed => return Err("observer result in prepare phase".into()),
            Step::Flip(tx) if fbs.len() == 2 => {
                let ready_elapsed=begin_step.elapsed();
                step_ready.record(ready_elapsed);
                let back = 1 - front;
                if ownership.visible()!=front{return Err("output ownership mismatch".into());}
                pump(0)?;
                ownership.queue(tx).map_err(|e|format!("frame admission: {e:?}"))?;
                // Single outstanding commit. A successful nonblocking ioctl
                // does not retire the old framebuffer; wait for matching event.
                let mut flip = AtomicModeReq::new();
                flip.add_raw_property(plane.into(), fbprop, u32::from(fbs[back]) as u64);
                crate::guardian::mark(crate::guardian::Stage::Kms);
                let begin_commit=Instant::now();
                let feedback=if let Some(route)=event_route.as_mut(){
                    match route.submit_wait(card,u32::from(plane),u32::from(fbprop),u32::from(fbs[back]),pump,&mut ||{
                        let previous=ownership;
                        if step(FramePhase::WaitingForFlip,&mut ownership)?!=Step::Observed||ownership!=previous{return Err("flip pending observer modified output".into());}
                        Ok(())
                    })?{
                        event_route::Outcome::Confirmed(f)=>Some(f),
                        event_route::Outcome::Unsupported=>{
                            route.report();event_route=None;
                            // Only explicit rejection can select blocking rescue.
                            card.atomic_commit(AtomicCommitFlags::empty(),flip)?;None
                        }
                    }
                }else{card.atomic_commit(AtomicCommitFlags::empty(),flip)?;None};
                kms_wait.record(begin_commit.elapsed());
                let begin_query=Instant::now();
                active_output.verify_fb(fbs[back])?;
                post_query.record(begin_query.elapsed());
                // Only the matched hardware framebuffer may retire the prior front.
                let retired=ownership.presented(tx,back).map_err(|e|format!("frame completion: {e:?}"))?;
                if retired!=front{return Err("frame retirement mismatch".into());}
                front = back;
                if let Some(f)=feedback{
                    event_route.as_mut().ok_or("feedback route missing")?.retire(u32::from(fbs[back]),f,
                        ready_elapsed.as_nanos().min(u64::MAX as u128) as u64,!idle_seen&&!dma_seen)?;
                    event_confirmed+=1;
                }else{blocking_confirmed+=1;}
                flips += 1;
                if flips==1{crate::telemetry::startup_mark("first_flip");}
                let now=Instant::now();
                if let Some(previous)=last_flip {
                    let us=now.duration_since(previous).as_micros().min(u64::MAX as u128) as u64;
                    classified.record(us,period_us,idle_seen,dma_seen);classified_window.record(us,period_us,idle_seen,dma_seen);
                    if us>3*period_us{idle_gaps+=1;window_idle_or_slow+=1;}else{
                        active.record_us(us);interval_window.record_us(us);
                        if us>period_us.saturating_mul(3)/2{late_active+=1;window_late+=1;}
                    }
                }
                idle_seen=false;dma_seen=false;last_flip=Some(now);window_flips+=1;
                if hold_ms==0&&window_time.elapsed()>=Duration::from_secs(5){
                    let wall=window_time.elapsed().as_secs_f64();
                    println!("GRAFITO_FRAME_WINDOW native_millihz={exact_mhz} flips={window_flips} wall_fps={:.2} active_p95_ms={:?} active_intervals={} active_late_intervals={window_late} idle_or_slow_gaps={window_idle_or_slow} interval_max_us={} scope=host_completed_flips",window_flips as f64/wall,interval_window.percentile_ms(95),interval_window.count,interval_window.max_us);
                    classified_window.report("window");classified_window=Cadence::default();
                    if let Some(route)=event_route.as_ref(){route.report();}
                    window_time=now;window_flips=0;interval_window=Timing::default();window_late=0;window_idle_or_slow=0;
                }
                // Notify even for the final flip before STOP/deadline. No
                // callbacks until token/event AND framebuffer identities agree.
                let previous=ownership;
                if step(FramePhase::Confirmed{tx},&mut ownership)?!=Step::Observed||ownership!=previous{return Err("confirmed observer modified output".into());}
            }
            Step::Flip(_) => return Err("flip requires two framebuffers".into()),
        }
    }
    if fbs.len() == 2 {
        if let Some(route)=event_route.as_ref(){route.report();}
        println!("GRAFITO_KMS_ROUTE_TOTAL event_confirmed={event_confirmed} blocking_confirmed={blocking_confirmed} active={}",if event_route.is_some(){"event"}else{"blocking"});
        if present_mode==PresentMode::RequireEvent&&(event_confirmed!=flips as u64||event_confirmed==0||blocking_confirmed!=0){
            return Err("strict event test did not confirm every flip".into());
        }
        println!("GRAFITO_LIVE_FLIPS count={flips} buffers=2 readback=0");
        classified.report("session");
        println!("GRAFITO_OUTPUT_TRANSACTIONS completed={flips} pending={} front={} scope={}",!ownership.is_idle(),ownership.visible(),if event_confirmed==0{"blocking_commit_verified"}else{"event_and_framebuffer_verified"});
        let active_fps=if active.sum_us>0{1_000_000.0*active.count as f64/active.sum_us as f64}else{0.};
        let wall_fps=flips as f64/started.elapsed().as_secs_f64().max(0.001);
        println!("GRAFITO_FRAME_TIMING measured_hz={} native_millihz={exact_mhz} active_intervals={} active_fps={active_fps:.2} p50_ms={} p95_ms={} idle_or_slow_gaps={idle_gaps} duration_ms={} wall_fps={wall_fps:.2} active_late_intervals={late_active} kms_commit_mean_us={} kms_commit_p95_ms={:?} scope=host_completed_flips",mode.vrefresh(),active.count,active.percentile_ms(50).unwrap_or(0),active.percentile_ms(95).unwrap_or(0),started.elapsed().as_millis(),kms_wait.mean_us(),kms_wait.percentile_ms(95));
        println!("GRAFITO_PRESENT_PHASES ready_steps={} step_mean_us={} step_p95_ms={:?} kms_query_mean_us={} kms_query_p95_ms={:?} event_waited_rounds={waited_rounds} extra_seat_yields={extra_yields} scope=host_completed_flips",step_ready.count,step_ready.mean_us(),step_ready.percentile_ms(95),post_query.mean_us(),post_query.percentile_ms(95));

    }
    active_output.restore()
}

/// Real three-slot KMS experiment. The producer only receives slots granted
/// by Mailbox. No CPU writes to visible/pending buffers and no second kernel
/// commit before matched event + CRTC/plane framebuffer verification.
/// QEMU-only public entry point; never enable the experimental path by default
/// on a physical output or claim GPU/KMS overlap from the virtual driver.
#[derive(Clone,Copy,Debug)]
pub enum MailboxLabPhase{
    Produce(ultra_compositor_core::frame_mailbox::Ticket),
    Discard(ultra_compositor_core::frame_mailbox::Ticket),
    Preflight(ultra_compositor_core::frame_mailbox::Ticket),
    Submitted(ultra_compositor_core::frame_mailbox::Ticket),
    Confirmed(ultra_compositor_core::frame_mailbox::Ticket),
    Wait,
}
pub fn mailbox_probe(
    card:&Card,con:control::connector::Handle,crtc:control::crtc::Handle,plane:control::plane::Handle,
    mode:control::Mode,fbs:[control::framebuffer::Handle;3],new_blob:u64,pump:&dyn Fn(i32)->Res<()>,
    wanted:u64,phase:&mut dyn FnMut(MailboxLabPhase)->Res<()>,
)->Res<()>{
    if !(8..=128).contains(&wanted){return Err("mailbox laboratory frame budget".into());}
    use ultra_compositor_core::frame_mailbox::{Mailbox,Stage,Error as MailError};
    let mut active=ActiveOutput::open(card,con,crtc,plane,mode,&fbs,new_blob,pump)?;
    let exact=crate::mode_refresh_millihz(mode);
    let mut route=event_route::Route::open(card,crtc,exact,true)?.ok_or("strict mailbox event capability missing")?;
    let mut mailbox=Mailbox::new(1).map_err(|e|format!("mailbox init {e:?}"))?;
    let(mut produced,mut discarded,mut confirmed,mut prepared_while_pending,mut busy_rejections,mut route_busy_rejections)=(0u64,0u64,0u64,0u64,0u64,0u64);
    let(mut premature_retire,mut wrong_fb,mut duplicate_collect)=(0u64,0u64,0u64);
    let mut writes=[0u64;3];
    // A successful producer phase proves completed writes. An integrated
    // Vulkan fixture must observe the actual fence before returning.
    let produce=|mb:&mut Mailbox,counts:&mut [u64;3],phase:&mut dyn FnMut(MailboxLabPhase)->Res<()>|->Res<()>{
        let old_visible=mb.visible();let old_pending=mb.pending();
        let ticket=mb.begin().map_err(|e|format!("mailbox begin {e:?}"))?;
        if ticket.slot()==old_visible||old_pending.is_some_and(|p|p.slot()==ticket.slot())
            ||mb.states()[ticket.slot()]!=Stage::Rendering(ticket){
            return Err("mailbox offered a non-free slot".into());
        }
        crate::guardian::mark(crate::guardian::Stage::Dispatch);
        phase(MailboxLabPhase::Produce(ticket))?;
        counts[ticket.slot()]+=1;
        mb.producer_ready(ticket).map_err(|e|format!("producer ready {e:?}"))?;
        Ok(())
    };
    while confirmed<wanted{
        pump(0)?;
        if STOP.load(Ordering::Relaxed){break;}
        // At most one pending and one next-ready. Before submitting, synthesize
        // a newer damaged frame in the free slot on alternating iterations to
        // exercise obsolete READY cancellation, not endless frame production.
        if mailbox.next().is_none(){
            produce(&mut mailbox,&mut writes,phase)?;produced+=1;
        }
        if confirmed%2==0&&mailbox.states().contains(&Stage::Free){
            produce(&mut mailbox,&mut writes,phase)?;produced+=1;
            let old=mailbox.discard_obsolete().ok_or("newest-ready did not discard older completed image")?;
            if old.slot()==mailbox.visible()||mailbox.states()[old.slot()]!=Stage::Free{return Err("obsolete retirement violated visible ownership".into());}
            phase(MailboxLabPhase::Discard(old))?;
            discarded+=1;
        }
        let ticket=mailbox.next().ok_or("missing ready ticket")?;
        let prior_visible=mailbox.visible();
        phase(MailboxLabPhase::Preflight(ticket))?;
        mailbox.submit(ticket).map_err(|e|format!("mailbox submit {e:?}"))?;
        crate::guardian::mark(crate::guardian::Stage::Kms);
        let started=Instant::now();
        match route.begin(card,u32::from(plane),u32::from(active.fbprop),u32::from(fbs[ticket.slot()]))?{
            event_route::Submission::Accepted=>phase(MailboxLabPhase::Submitted(ticket))?,
            event_route::Submission::Unsupported=>return Err("strict mailbox cannot fallback".into()),
        }
        if route.retire(u32::from(fbs[ticket.slot()]),None,0,false).is_ok(){return Err("route retired without event".into());}
        premature_retire+=1;
        // Even if virtual KMS has already signalled, userspace has not read
        // or verified its event: both prior visible and pending remain owned.
        if confirmed+1<wanted&&!STOP.load(Ordering::Relaxed){
            produce(&mut mailbox,&mut writes,phase)?;produced+=1;prepared_while_pending+=1;
            if mailbox.begin()!=Err(MailError::Capacity){return Err("pending mailbox offered a fourth slot".into());}
            if mailbox.next().is_some(){return Err("second ioctl eligible while first pending".into());}
            let next=mailbox.states().iter().find_map(|s|if let Stage::Ready(t)=*s{Some(t)}else{None}).ok_or("newest buffer not retained")?;
            if mailbox.submit(next)!=Err(MailError::Busy){return Err("second pending transaction not rejected".into());}
            busy_rejections+=1;
            // The private route itself also refuses a second begin before
            // issuing any ioctl, even if its caller's model were faulty.
            if route.begin(card,u32::from(plane),u32::from(active.fbprop),u32::from(fbs[next.slot()])).is_ok(){
                return Err("KMS route admitted a second commit".into());
            }
            route_busy_rejections+=1;
        }
        if mailbox.visible()!=prior_visible||mailbox.states()[ticket.slot()]!=Stage::Pending(ticket){return Err("premature retirement".into());}
        crate::guardian::mark(crate::guardian::Stage::Kms);
        let feedback=route.collect(card,pump,&mut||phase(MailboxLabPhase::Wait))?;
        if route.collect(card,pump,&mut||Ok(())).is_ok(){return Err("event collected twice".into());}
        duplicate_collect+=1;
        active.verify_fb(fbs[ticket.slot()])?;
        if route.retire(u32::from(fbs[prior_visible]),feedback,0,false).is_ok(){return Err("route retired wrong framebuffer".into());}
        wrong_fb+=1;
        let retired=mailbox.presented(ticket,ticket.slot()).map_err(|e|format!("mailbox present {e:?}"))?;
        if retired.slot!=prior_visible||mailbox.visible()!=ticket.slot()||mailbox.states()[retired.slot]!=Stage::Free{
            return Err("mailbox retired wrong framebuffer".into());
        }
        route.retire(u32::from(fbs[ticket.slot()]),feedback,started.elapsed().as_nanos().min(u64::MAX as u128) as u64,false)?;
        phase(MailboxLabPhase::Confirmed(ticket))?;
        confirmed+=1;
    }
    // No GPU work exists here after each complete producer call. A stopped
    // run may retain a completed, never-submitted image: cancel it explicitly.
    let ready:Vec<_>=mailbox.states().iter().filter_map(|s|if let Stage::Ready(t)=*s{Some(t)}else{None}).collect();
    for t in ready{mailbox.cancel_ready(t).map_err(|e|format!("cancel ready {e:?}"))?;phase(MailboxLabPhase::Discard(t))?;discarded+=1;}
    if mailbox.pending().is_some()||mailbox.states().iter().filter(|s|matches!(s,Stage::Visible(_))).count()!=1
        ||mailbox.states().iter().filter(|s|matches!(s,Stage::Free)).count()!=2{
        return Err("mailbox not drained at restore".into());
    }
    route.report();
    active.restore()?;
    if confirmed!=wanted||route.confirmed!=wanted||prepared_while_pending!=wanted-1||busy_rejections!=prepared_while_pending||route_busy_rejections!=prepared_while_pending
        ||premature_retire!=confirmed||wrong_fb!=confirmed||duplicate_collect!=confirmed
        ||discarded==0||produced!=confirmed+discarded||writes.iter().any(|n|*n==0){
        return Err("strict mailbox coverage incomplete".into());
    }
    println!("GRAFITO_VM_MAILBOX_PASS allocated=3 produced={produced} confirmed={confirmed} discarded_ready={discarded} prepared_with_unretired_event={prepared_while_pending} busy_model_rejections={busy_rejections} busy_route_rejections={route_busy_rejections} premature_retire_rejections={premature_retire} wrong_fb_rejections={wrong_fb} duplicate_collect_rejections={duplicate_collect} writes={writes:?} pending=false restore=true scope=qemu_mailbox_actual_kms");
    Ok(())
}

#[cfg(test)]
mod timing_tests{
    use super::*;
    #[test]fn presentation_preference_is_opt_in(){
        assert_eq!(PresentMode::parse_preference("event\n"),PresentMode::TryEvent);
        for bad in ["","auto","EVENT","require","blocking","event\nblocking"]{
            assert_eq!(PresentMode::parse_preference(bad),PresentMode::Blocking);
        }
    }
    #[test]fn exactly_one_idle_wait(){
        assert_eq!(extra_idle_seat_wait(Step::AlreadyWaited,true),None);
        assert_eq!(extra_idle_seat_wait(Step::DmaWaited,true),None);
        assert_eq!(extra_idle_seat_wait(Step::DmaDeferred,true),Some(1));
        assert_eq!(extra_idle_seat_wait(Step::Idle,true),Some(1)); // DMA retry
        assert_eq!(extra_idle_seat_wait(Step::Idle,false),None); // single buffer pre-wait
        let mut o=Output::new();let tx=o.begin(1).unwrap();
        assert_eq!(extra_idle_seat_wait(Step::Flip(tx),true),None);
        assert_eq!(extra_idle_seat_wait(Step::Stop,true),None);
    }
    #[test]fn bounded_host_intervals(){
        let mut t=Timing::default();assert_eq!(t.percentile_ms(95),None);
        for us in [13_333,13_333,26_666,250_000]{t.record_us(us);}
        assert_eq!(t.count,4);assert_eq!(t.percentile_ms(50),Some(13));
        assert_eq!(t.percentile_ms(95),Some(128));assert_eq!(t.max_us,250_000);
        assert_eq!(t.mean_us(),75_833);
    }
}

#[cfg(test)]
#[test]fn classify_long_gap_without_discarding_it(){
    let mut c=Cadence::default();
    c.record(13_333,13_333,false,false);
    c.record(120_000,13_333,false,true);
    c.record(600_000,13_333,true,false);
    c.record(300_000,13_333,true,true);
    assert_eq!(c.all.count,4);assert_eq!(c.all.max_us,600_000);
    assert_eq!(c.without_idle.count,2);assert_eq!(c.without_idle.max_us,120_000);
    assert_eq!(c.long_without_idle,1);assert_eq!((c.continuous,c.dma_only,c.idle_only,c.mixed),(1,1,1,1));
}

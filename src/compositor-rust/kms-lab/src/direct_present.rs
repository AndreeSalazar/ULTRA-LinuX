// SPDX-License-Identifier: GPL-2.0-only
//! One blocking atomic scanout, bounded hold, exact rollback, seat dispatch.
use crate::{gbm_path, Card, Props, Res};
use ultra_compositor_core::frame_transaction::{FrameId,Output};
use drm::control::{self, atomic::AtomicModeReq, AtomicCommitFlags, Device as _, ResourceHandle};
use std::{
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
                match self.card.atomic_commit(FLAGS, self.restore.clone()) {
                    Ok(()) => eprintln!("GRAFITO_EMERGENCY_RESTORE_COMMIT"),
                    Err(e) => eprintln!("GRAFITO_EMERGENCY_RESTORE_FAIL {e}"),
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
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Idle,
    /// The step has already blocked on a bounded readiness wait.
    /// Do not delay the event by waiting again on the seat socket.
    AlreadyWaited,
    DmaWaited,
    DmaDeferred,
    Flip(FrameId),
    Stop,
}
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
    pump: &dyn Fn(i32) -> Res<()>,
    step: &mut dyn FnMut(usize,&mut Output) -> Res<Step>,
) -> Res<()> {
    if (!(1000..=60000).contains(&hold_ms) && !(hold_ms==0 && fbs.len()==2))
        || !(1..=2).contains(&fbs.len())
        || (fbs.len() == 2 && fbs[0] == fbs[1])
    {
        return Err("hold outside bounded interval".into());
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
    let (mut req, mut restore, fbprop) =
        gbm_path::build_request(card, con, crtc, plane, mode, new_blob)?;
    let fb = fbs[0];
    req.add_raw_property(plane.into(), fbprop, u32::from(fb) as u64);
    let blob = prior
        .mode()
        .map(|m| card.create_property_blob(&m).map(Into::into))
        .transpose()?;
    if let Some(b) = blob {
        restore.add_raw_property(crtc.into(), Props::read(card, crtc)?.get("MODE_ID")?.0, b);
    }
    let mut saved = Saved {
        card,
        blob,
        restore,
        committed: false,
        pump,
    };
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
    println!("GRAFITO_DIRECT_PREFLIGHT_PASS both_requests=true");
    if STOP.load(Ordering::Relaxed) {
        return Err("cancelled before modeset".into());
    }
    pump(0)?;
    card.atomic_commit(FLAGS, req)?;
    saved.committed = true;
    let observed = card.get_crtc(crtc)?;
    let matches = observed.framebuffer() == Some(fb)
        && observed.mode().is_some_and(|m| timing(m) == timing(mode));
    println!(
        "GRAFITO_DIRECT_SCANOUT fb_match={matches} mode={}x{} hold_ms={hold_ms}",
        mode.size().0,
        mode.size().1
    );
    if matches{crate::telemetry::startup_mark("first_modeset");}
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
    let period_us=1_000_000_000/u64::from(exact_mhz.max(1));
    while matches && !STOP.load(Ordering::Relaxed) && deadline.is_none_or(|d|Instant::now()<d) {
        // No fixed 8ms sleep before a ready double-buffer frame; blocking
        // KMS atomic commit is the physical vblank governor. Idle path yields.
        pump(if fbs.len()==2{0}else{8})?;
        if STOP.load(Ordering::Relaxed) {
            break;
        }
        crate::guardian::mark(crate::guardian::Stage::Dispatch);
        let begin_step=Instant::now();
        let action=step(front,&mut ownership)?;
        if !matches!(action,Step::Flip(_))&&!ownership.is_idle(){return Err("unretired render transaction".into());}
        match action {
            Step::Idle | Step::AlreadyWaited | Step::DmaWaited | Step::DmaDeferred => {
                crate::guardian::idle();
                if matches!(action,Step::AlreadyWaited|Step::DmaWaited){waited_rounds=waited_rounds.saturating_add(1);}
                idle_seen|=matches!(action,Step::Idle|Step::AlreadyWaited);dma_seen|=matches!(action,Step::DmaWaited|Step::DmaDeferred);
                if let Some(ms)=extra_idle_seat_wait(action,fbs.len()==2){pump(ms)?;extra_yields=extra_yields.saturating_add(1);}
            }
            Step::Stop => break,
            Step::Flip(tx) if fbs.len() == 2 => {
                step_ready.record(begin_step.elapsed());
                let back = 1 - front;
                if ownership.visible()!=front{return Err("output ownership mismatch".into());}
                pump(0)?;
                ownership.queue(tx).map_err(|e|format!("frame admission: {e:?}"))?;
                // Blocking atomic commit retires the previous scanout before its buffer is reused.
                let mut flip = AtomicModeReq::new();
                flip.add_raw_property(plane.into(), fbprop, u32::from(fbs[back]) as u64);
                crate::guardian::mark(crate::guardian::Stage::Kms);
                let begin_commit=Instant::now();
                card.atomic_commit(AtomicCommitFlags::empty(), flip)?;
                kms_wait.record(begin_commit.elapsed());
                let begin_query=Instant::now();
                if card.get_crtc(crtc)?.framebuffer() != Some(fbs[back])
                    || card.get_plane(plane)?.framebuffer() != Some(fbs[back])
                {
                    return Err("page flip framebuffer mismatch".into());
                }
                post_query.record(begin_query.elapsed());
                // Only the matched hardware framebuffer may retire the prior front.
                let retired=ownership.presented(tx,back).map_err(|e|format!("frame completion: {e:?}"))?;
                if retired!=front{return Err("frame retirement mismatch".into());}
                front = back;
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
                    window_time=now;window_flips=0;interval_window=Timing::default();window_late=0;window_idle_or_slow=0;
                }
            }
            Step::Flip(_) => return Err("flip requires two framebuffers".into()),
        }
    }
    if fbs.len() == 2 {
        println!("GRAFITO_LIVE_FLIPS count={flips} buffers=2 readback=0");
        classified.report("session");
        println!("GRAFITO_OUTPUT_TRANSACTIONS completed={flips} pending={} front={} scope=blocking_commit_verified",!ownership.is_idle(),ownership.visible());
        let active_fps=if active.sum_us>0{1_000_000.0*active.count as f64/active.sum_us as f64}else{0.};
        let wall_fps=flips as f64/started.elapsed().as_secs_f64().max(0.001);
        println!("GRAFITO_FRAME_TIMING measured_hz={} native_millihz={exact_mhz} active_intervals={} active_fps={active_fps:.2} p50_ms={} p95_ms={} idle_or_slow_gaps={idle_gaps} duration_ms={} wall_fps={wall_fps:.2} active_late_intervals={late_active} kms_commit_mean_us={} kms_commit_p95_ms={:?} scope=host_completed_flips",mode.vrefresh(),active.count,active.percentile_ms(50).unwrap_or(0),active.percentile_ms(95).unwrap_or(0),started.elapsed().as_millis(),kms_wait.mean_us(),kms_wait.percentile_ms(95));
        println!("GRAFITO_PRESENT_PHASES ready_steps={} step_mean_us={} step_p95_ms={:?} kms_query_mean_us={} kms_query_p95_ms={:?} event_waited_rounds={waited_rounds} extra_seat_yields={extra_yields} scope=host_completed_flips",step_ready.count,step_ready.mean_us(),step_ready.percentile_ms(95),post_query.mean_us(),post_query.percentile_ms(95));

    }
    crate::guardian::mark(crate::guardian::Stage::Restore);
    pump(0)?;
    card.atomic_commit(FLAGS | AtomicCommitFlags::TEST_ONLY, saved.restore.clone())?;
    card.atomic_commit(FLAGS, saved.restore.clone())?;
    saved.committed = false;
    crate::guardian::mark(crate::guardian::Stage::Cleanup);
    let after = card.get_crtc(crtc)?;
    if after.mode().map(timing) != prior.mode().map(timing)
        || after.framebuffer() != prior.framebuffer()
        || values(card, con, &["CRTC_ID"])? != prior_con
        || values(card, crtc, &["ACTIVE"])? != prior_crtc
        || values(card, plane, PLANE)? != prior_plane
    {
        return Err("rollback properties mismatch".into());
    }
    println!(
        "GRAFITO_DIRECT_RESTORE_PASS interrupted={}",
        STOP.load(Ordering::Relaxed)
    );
    if !matches {
        return Err("scanout framebuffer/mode mismatch".into());
    }
    Ok(())
}

#[cfg(test)]
mod timing_tests{
    use super::*;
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

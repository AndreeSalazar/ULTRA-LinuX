// SPDX-License-Identifier: GPL-2.0-only
//! One blocking atomic scanout, bounded hold, exact rollback, seat dispatch.
use crate::{gbm_path, Card, Props, Res};
use drm::control::{self, atomic::AtomicModeReq, AtomicCommitFlags, Device as _, ResourceHandle};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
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
    if !(1000..=15000).contains(&hold_ms) {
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
    pump(0)?;
    card.atomic_commit(FLAGS | AtomicCommitFlags::TEST_ONLY, req.clone())?;
    card.atomic_commit(FLAGS | AtomicCommitFlags::TEST_ONLY, saved.restore.clone())?;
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
    let deadline = Instant::now() + Duration::from_millis(hold_ms);
    while matches && !STOP.load(Ordering::Relaxed) && Instant::now() < deadline {
        pump(20)?;
    }
    pump(0)?;
    card.atomic_commit(FLAGS | AtomicCommitFlags::TEST_ONLY, saved.restore.clone())?;
    card.atomic_commit(FLAGS, saved.restore.clone())?;
    saved.committed = false;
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

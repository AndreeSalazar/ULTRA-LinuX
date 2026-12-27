// SPDX-License-Identifier: GPL-2.0-only
//! Independent KMS bridge lab. Physical mode is strictly TEST_ONLY.
//! No compositor takeover, VT switching, input grabs or privileged process kills.
#![deny(unsafe_code)]
#[allow(unsafe_code)]
mod capture;
#[allow(unsafe_code)]
mod client_overlay;
#[allow(unsafe_code)]
mod dma_client;
#[allow(unsafe_code)]
mod direct_present;
#[allow(unsafe_code)]
mod gbm_path;
mod modifier_blob;
#[allow(unsafe_code)]
mod native_app;
mod telemetry;
mod guardian;
#[allow(unsafe_code)]
mod native_input;
#[allow(unsafe_code)]
mod prisma_render;
mod cursor;
#[allow(unsafe_code)]
mod seat;
#[allow(unsafe_code)]
mod vulkan_bridge;
#[allow(unsafe_code)]
mod wallpaper;
// Share the existing logical scene, window policy, fonts and shader sources.
#[allow(dead_code, unused_imports)]
#[path = "../../vulkan-lab/src/desktop_scene.rs"]
mod desktop_scene;
#[allow(dead_code)]
#[path = "../../vulkan-lab/src/motion.rs"]
mod motion;
#[allow(dead_code)]
#[path = "../../vulkan-lab/src/shell_state.rs"]
mod shell_state;
use drm::buffer::{Buffer, DrmFourcc};
use drm::control::{self, atomic::AtomicModeReq, AtomicCommitFlags, Device as _, ResourceHandle};
use drm::{ClientCapability, Device as _, DriverCapability};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    os::{
        fd::{AsFd, BorrowedFd},
        unix::fs::FileTypeExt,
    },
    path::Path,
    time::{Duration,Instant},
};
type Res<T> = Result<T, Box<dyn std::error::Error>>;
struct Card(File);
impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}
impl drm::Device for Card {}
impl control::Device for Card {}
struct Props(BTreeMap<String, (control::property::Handle, u64)>);
impl Props {
    fn read<H: ResourceHandle>(card: &Card, obj: H) -> Res<Self> {
        let mut m = BTreeMap::new();
        for (&p, &v) in card.get_properties(obj)?.iter() {
            let i = card.get_property(p)?;
            m.insert(i.name().to_str()?.to_owned(), (p, v));
        }
        Ok(Self(m))
    }
    fn get(&self, name: &str) -> Res<(control::property::Handle, u64)> {
        self.0
            .get(name)
            .copied()
            .ok_or_else(|| format!("missing KMS property {name}").into())
    }
    fn set<H: ResourceHandle>(
        &self,
        req: &mut AtomicModeReq,
        restore: &mut AtomicModeReq,
        obj: H,
        name: &str,
        value: u64,
    ) -> Res<()> {
        let (p, old) = self.get(name)?;
        req.add_raw_property(obj.into(), p, value);
        restore.add_raw_property(obj.into(), p, old);
        Ok(())
    }
}
fn fill(map: &mut [u8], pitch: usize, w: usize, h: usize) -> Res<()> {
    if w == 0
        || h == 0
        || w > 7680
        || h > 4320
        || pitch < w.checked_mul(4).ok_or("width overflow")?
        || pitch.checked_mul(h).ok_or("size overflow")? > map.len()
    {
        return Err("invalid framebuffer dimensions".into());
    }
    for y in 0..h {
        for x in 0..w {
            let rgb = if y < h / 16 {
                [0x39, 0xd1, 0xe5]
            } else if y > h - h / 16 {
                [0x9d, 0x75, 0xe5]
            } else if x < w / 2 {
                [0x16, 0x1b, 0x21]
            } else {
                [0x21, 0x27, 0x2d]
            };
            let i = y * pitch + x * 4;
            map[i..i + 4].copy_from_slice(&[rgb[2], rgb[1], rgb[0], 0xff]);
        }
    }
    Ok(())
}
// Diagnostic bridge ONLY. A captured 1280x720 Wayland frame is copied
// into a pitch-aware KMS buffer once, centered at native size. No scaling,
// no per-frame capture in the future production renderer.
fn copy_frame(map: &mut [u8], pitch: usize, w: usize, h: usize, ppm: &[u8]) -> Res<()> {
    const HEADER: &[u8] = b"P6\n1280 720\n255\n";
    let rgb = ppm.strip_prefix(HEADER).ok_or("unexpected PPM header")?;
    if rgb.len() != 1280 * 720 * 3
        || w < 1280
        || h < 720
        || pitch < w.checked_mul(4).ok_or("width")?
        || pitch.checked_mul(h).ok_or("height")? > map.len()
    {
        return Err("invalid frame or scanout geometry".into());
    }
    map.fill(0);
    let left = (w - 1280) / 2;
    let top = (h - 720) / 2;
    for y in 0..720 {
        for x in 0..1280 {
            let i = (y * 1280 + x) * 3;
            let j = (y + top) * pitch + (x + left) * 4;
            map[j..j + 4].copy_from_slice(&[rgb[i + 2], rgb[i + 1], rgb[i], 255]);
        }
    }
    Ok(())
}
fn safe_card(path: &Path) -> Res<()> {
    if path.parent() != Some(Path::new("/dev/dri"))
        || !path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix("card"))
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        || !fs::symlink_metadata(path)?.file_type().is_char_device()
    {
        return Err("expected exact /dev/dri/cardN character device".into());
    }
    Ok(())
}
fn run() -> Res<()> {
    let a: Vec<String> = std::env::args().collect();
    if !((a.len() == 3
        && matches!(
            a[1].as_str(),
            "--inspect"
                | "--format-modifiers"
                | "--test-only"
                | "--vm-present"
                | "--vm-gbm"
                | "--gbm-test-only"
                | "--seat-modifiers"
                | "--seat-test-only"
                | "--seat-vulkan-test"
                | "--seat-vulkan-present"
                | "--seat-vulkan-prisma"
                | "--seat-vulkan-live"
                | "--seat-vulkan-wayland" | "--seat-vulkan-session"
                | "--seat-vm-present"
                | "--seat-vm-flip" | "--seat-vm-flip-event" | "--seat-vm-mailbox" | "--seat-vm-mailbox-integrated" | "--seat-vm-dma-fence"
        ))
        || (a.len() == 4 && a[1] == "--vm-frame"))
    {
        return Err(
            "usage: grafito-kms-lab --inspect|--test-only|--vm-present /dev/dri/cardN".into(),
        );
    }
    let mediated = matches!(
        a[1].as_str(),
        "--seat-modifiers"
            | "--seat-test-only"
            | "--seat-vulkan-test"
            | "--seat-vulkan-present"
            | "--seat-vulkan-prisma"
            | "--seat-vulkan-live"
            | "--seat-vulkan-wayland" | "--seat-vulkan-session"
            | "--seat-vm-present"
            | "--seat-vm-flip" | "--seat-vm-flip-event" | "--seat-vm-mailbox" | "--seat-vm-mailbox-integrated" | "--seat-vm-dma-fence"
    );
    let modifiers = matches!(a[1].as_str(), "--format-modifiers" | "--seat-modifiers");
    let inspect = a[1] == "--inspect" || modifiers;
    let vm = matches!(
        a[1].as_str(),
        "--vm-present" | "--vm-frame" | "--vm-gbm" | "--seat-vm-present" | "--seat-vm-flip" | "--seat-vm-flip-event" | "--seat-vm-mailbox" | "--seat-vm-mailbox-integrated" | "--seat-vm-dma-fence"
    );
    if vm {
        let product = fs::read_to_string("/sys/class/dmi/id/product_name").unwrap_or_default();
        let vendor = fs::read_to_string("/sys/class/dmi/id/sys_vendor").unwrap_or_default();
        if !(product.contains("QEMU") || vendor.contains("QEMU")) {
            return Err("presentation is restricted to the QEMU lab".into());
        }
    }
    if (!inspect || mediated)
        && (std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some())
    {
        return Err("use an isolated console, not an existing graphics session".into());
    }
    let path = Path::new(&a[2]);
    safe_card(path)?;
    let _guardian=if !inspect&&mediated{let g=guardian::Guardian::start()?;guardian::mark(guardian::Stage::Setup);Some(g)}else{None};
    if mediated {
        let live = matches!(
            a[1].as_str(),
            "--seat-vulkan-live" | "--seat-vulkan-wayland" | "--seat-vulkan-session"
        );
        return seat::with_card(path, live, |file, pump, inputs| {
            let card = Card(file);
            run_card(
                &a,
                path,
                card,
                modifiers,
                inspect,
                vm,
                true,
                pump,
                live.then_some(inputs),
            )
        });
    }
    let card = Card(OpenOptions::new().read(true).write(!inspect).open(path)?);
    run_card(
        &a,
        path,
        card,
        modifiers,
        inspect,
        vm,
        false,
        &|_| Ok(()),
        None,
    )
}
// A persistent user preference is advisory: only exact modes advertised by
// this connector and within the native renderer's tested aspect ratio are eligible.
pub(crate) fn mode_refresh_millihz(m:control::Mode)->u32{
    let mut num=u64::from(m.clock())*1_000_000;
    let mut den=u64::from(m.hsync().2)*u64::from(m.vsync().2);
    if m.flags().contains(control::ModeFlags::INTERLACE){num*=2;}
    if m.flags().contains(control::ModeFlags::DBLSCAN){den*=2;}
    den*=u64::from(m.vscan().max(1));
    if den==0||num==0{return m.vrefresh()*1000;}
    ((num+den/2)/den).try_into().unwrap_or(m.vrefresh()*1000)
}
fn mode_label(m:control::Mode)->String { let (w,h)=m.size();format!("{w}x{h}@{}",m.vrefresh()) }
fn daily_mode(m:control::Mode)->bool {
    matches!(m.size(),(1280,720)|(1600,900)|(1920,1080)) && (50..=75).contains(&m.vrefresh())
}
fn choose_daily_mode(modes:&[control::Mode], requested:&str)->Option<control::Mode>{
    modes.iter().copied().find(|m|daily_mode(*m)&&mode_label(*m)==requested)
}
fn preferred_daily_mode(con:&control::connector::Info,current:control::Mode)->control::Mode {
    if let Some(home)=std::env::var_os("HOME") {
        let p=Path::new(&home).join(".config/grafito-display-mode");
        // Bounded read, no following arbitrarily large configuration contents.
        if let Ok(meta)=fs::symlink_metadata(&p){if meta.is_file()&&meta.len()<=64 {
            if let Ok(s)=fs::read_to_string(&p){if let Some(mode)=choose_daily_mode(con.modes(),s.trim()){return mode;}}
        }}
    }
    if daily_mode(current){con.modes().iter().copied().filter(|m|daily_mode(*m)&&m.size()==current.size()).max_by_key(|m|m.vrefresh()).unwrap_or(current)}
    else {con.modes().iter().copied().find(|m|daily_mode(*m)&&m.mode_type().contains(control::ModeTypeFlags::PREFERRED)).unwrap_or(current)}
}
fn choose_route(
    card: &Card,
    resources: &control::ResourceHandles,
    con: &control::connector::Info,
) -> Res<(control::crtc::Handle, control::Mode)> {
    let mode = *con
        .modes()
        .iter()
        .find(|m| m.mode_type().contains(control::ModeTypeFlags::PREFERRED))
        .unwrap_or(&con.modes()[0]);
    let compatible: Vec<_> = con
        .encoders()
        .iter()
        .filter_map(|e| card.get_encoder(*e).ok())
        .flat_map(|e| resources.filter_crtcs(e.possible_crtcs()))
        .collect();
    let current = con
        .current_encoder()
        .and_then(|e| card.get_encoder(e).ok())
        .and_then(|e| e.crtc());
    let crtc = current
        .filter(|c| compatible.contains(c))
        .or_else(|| {
            compatible
                .iter()
                .copied()
                .find(|c| card.get_crtc(*c).is_ok_and(|i| i.mode().is_none()))
        })
        .ok_or("no unambiguous compatible CRTC")?;

    let mode = card.get_crtc(crtc)?.mode().unwrap_or(mode);
    Ok((crtc, mode))
}

fn run_card(
    a: &[String],
    path: &Path,
    card: Card,
    modifiers: bool,
    inspect: bool,
    vm: bool,
    mediated: bool,
    pump: &dyn Fn(i32) -> Res<()>,
    live: Option<seat::SeatInputs<'_>>,
) -> Res<()> {
    println!(
        "KMS_CARD {} DRIVER {:?} DUMB={:?}",
        path.display(),
        card.get_driver()?.name(),
        card.get_driver_capability(DriverCapability::DumbBuffer)
    );
    let resources = card.resource_handles()?;
    let mut connected = Vec::new();
    for &c in resources.connectors() {
        let i = card.get_connector(c, false)?;
        println!(
            "CONNECTOR {:?} {:?} modes={}",
            c,
            i.state(),
            i.modes().len()
        );
        if i.state() == control::connector::State::Connected && !i.modes().is_empty() {
            for m in i.modes().iter().take(12) {
                println!(
                    "MODE {:?} {}x{} {}Hz",
                    c,
                    m.size().0,
                    m.size().1,
                    m.vrefresh()
                );
            }
            connected.push(i);
        }
    }
    if modifiers {
        // Client capabilities are per file descriptor, not a modeset.
        // Never acquire master or change any plane.
        card.set_client_capability(ClientCapability::UniversalPlanes, true)?;
        card.set_client_capability(ClientCapability::Atomic, true)?;
        let mut count = 0usize;
        for con in &connected {
            let (crtc, mode) = match choose_route(&card, &resources, con) {
                Ok(route) => route,
                Err(_) => continue,
            };
            println!(
                "KMS_ROUTE connector={} crtc={} mode={}x{} refresh={} scope=query_only",
                u32::from(con.handle()),
                u32::from(crtc),
                mode.size().0,
                mode.size().1,
                mode.vrefresh()
            );
            let (w, h) = mode.size();
            for plane in card.plane_handles()? {
                let info = card.get_plane(plane)?;
                if !resources
                    .filter_crtcs(info.possible_crtcs())
                    .contains(&crtc)
                    || info.crtc().is_some_and(|c| c != crtc)
                {
                    continue;
                }
                let props = Props::read(&card, plane)?;
                if props.get("type")?.1 != 1 {
                    continue;
                }
                let Ok((_, blob)) = props.get("IN_FORMATS") else {
                    continue;
                };
                if blob == 0 {
                    continue;
                }
                let bytes = card.get_property_blob(blob)?;
                let pairs = modifier_blob::parse(&bytes).ok_or("malformed IN_FORMATS")?;
                for (fourcc, modifier) in pairs {
                    if !info.formats().contains(&fourcc) {
                        continue;
                    }
                    let label = if fourcc == modifier_blob::XR24 {
                        "XR24"
                    } else {
                        "XB24"
                    };
                    println!(
                        "KMS_MODIFIER plane={} crtc={} fourcc={} modifier=0x{:016x} mode={}x{}",
                        u32::from(plane),
                        u32::from(crtc),
                        label,
                        modifier,
                        w,
                        h
                    );
                    count += 1;
                }
            }
        }
        if count == 0 {
            return Err("no compatible primary plane with explicit supported modifiers".into());
        }
        println!("KMS_MODIFIERS count={count} scope=query_only");
        return Ok(());
    }
    if inspect {
        println!("KMS_INSPECT_OK connected={}", connected.len());
        return Ok(());
    }
    if connected.len() != 1 {
        return Err("require exactly one connected output for this lab".into());
    }
    card.set_client_capability(ClientCapability::UniversalPlanes, true)?;
    card.set_client_capability(ClientCapability::Atomic, true)?;
    // Kernel arbitrates master. Never take it from another graphics session.
    if !mediated {
        card.acquire_master_lock()?;
    }
    let con = &connected[0];
    let (crtc, mode) = choose_route(&card, &resources, con)?;
    let mode=if a[1]=="--seat-vulkan-session"{preferred_daily_mode(con,mode)}else{mode};
    let mut primary = Vec::new();
    for p in card.plane_handles()? {
        let info = card.get_plane(p)?;
        if !resources
            .filter_crtcs(info.possible_crtcs())
            .contains(&crtc)
            || info.crtc().is_some_and(|c| c != crtc)
            || !info.formats().contains(&(DrmFourcc::Xrgb8888 as u32))
        {
            continue;
        }
        if Props::read(&card, p)?.get("type")?.1 == 1 {
            primary.push(p);
        }
    }
    if primary.len() != 1 {
        return Err("require exactly one XRGB8888 primary plane".into());
    }
    let plane = primary[0];
    let (w, h) = mode.size();
    if w == 0 || h == 0 || w > 7680 || h > 4320 {
        return Err("mode outside laboratory bounds".into());
    }
    if matches!(
        a[1].as_str(),
        "--seat-vulkan-test"
            | "--seat-vulkan-present"
            | "--seat-vulkan-prisma"
            | "--seat-vulkan-live"
            | "--seat-vulkan-wayland" | "--seat-vulkan-session"
    ) {
        let prisma = matches!(
            a[1].as_str(),
            "--seat-vulkan-prisma" | "--seat-vulkan-live" | "--seat-vulkan-wayland" | "--seat-vulkan-session"
        );
        let present = a[1] == "--seat-vulkan-present" || prisma;
        if present {
            let device = Path::new("/sys/class/drm")
                .join(path.file_name().unwrap())
                .join("device");
            let identity = fs::canonicalize(&device)?;
            if identity.file_name().and_then(|n| n.to_str()) != Some("0000:29:00.0")
                || fs::read_to_string(device.join("vendor"))?.trim() != "0x10de"
                || fs::read_to_string(device.join("device"))?.trim() != "0x2504"
                || fs::read_to_string("/sys/class/dmi/id/sys_vendor")
                    .unwrap_or_default()
                    .contains("QEMU")
                || if a[1]=="--seat-vulkan-session"{!daily_mode(mode)}else{(w,h)!=(1920,1080)}
            {
                return Err(
                    "physical presentation restricted to validated RTX 3060 and eligible monitor mode".into(),
                );
            }
            direct_present::install_signals()?;
        }
        return vulkan_bridge::test(
            &card,
            path,
            con.handle(),
            crtc,
            plane,
            mode,
            present,
            prisma,
            pump,
            live,
            matches!(a[1].as_str(),"--seat-vulkan-wayland"|"--seat-vulkan-session"),
            a[1]=="--seat-vulkan-session",
        );
    }
    if a[1]=="--seat-vm-dma-fence"{
        // DMI, seat and isolated-console checks above apply. Never modeset.
        let buf=card.create_dumb_buffer((64,64),DrmFourcc::Xrgb8888,32)?;
        let result=(||->Res<()>{
            let fd=card.buffer_to_prime_fd(buf.handle(),(libc::O_CLOEXEC|libc::O_RDWR) as u32)?;
            let same=card.prime_fd_to_buffer(fd.as_fd())?;
            if same!=buf.handle(){card.close_buffer(same)?;return Err("PRIME identity changed".into());}
            // PRIME duplicate returns the same handle in this DRM namespace;
            // do not close it independently, destroy the dumb buffer once.
            dma_client::probe_kernel_dma_fence(fd,buf.pitch())
        })();
        let clean=card.destroy_dumb_buffer(buf);
        result?;clean?;
        println!("GRAFITO_REAL_DMA_PRIME_CLEANUP_PASS same_gem=true no_modeset=true");
        return Ok(());
    }
    if matches!(a[1].as_str(),"--seat-vm-flip"|"--seat-vm-flip-event"|"--seat-vm-mailbox" | "--seat-vm-mailbox-integrated") {
        direct_present::install_signals()?;
        return vm_flip(&card, con.handle(), crtc, plane, mode, pump,a[1]=="--seat-vm-flip-event",matches!(a[1].as_str(),"--seat-vm-mailbox"|"--seat-vm-mailbox-integrated"),a[1]=="--seat-vm-mailbox-integrated");
    }
    if matches!(a[1].as_str(), "--vm-gbm" | "--gbm-test-only") {
        let result = gbm_path::run(&card, con.handle(), crtc, plane, mode, vm);
        let unlock = if mediated {
            Ok(())
        } else {
            card.release_master_lock()
        };
        result?;
        unlock?;
        println!("KMS_CLEANUP_PASS");
        return Ok(());
    }
    let mut buf = card.create_dumb_buffer((w.into(), h.into()), DrmFourcc::Xrgb8888, 32)?;
    let pitch = buf.pitch() as usize;
    {
        let mut m = card.map_dumb_buffer(&mut buf)?;
        if a[1] == "--vm-frame" {
            let f = Path::new(&a[3]);
            if !f.is_file() || f.metadata()?.len() != (1280 * 720 * 3 + 16) as u64 {
                return Err("invalid bounded frame file".into());
            }
            copy_frame(m.as_mut(), pitch, w as usize, h as usize, &fs::read(f)?)?;
            println!("KMS_WAYLAND_FRAME_COPIED 1280x720 (diagnostic only)");
        } else {
            fill(m.as_mut(), pitch, w as usize, h as usize)?;
        }
    }
    let fb = card.add_framebuffer(&buf, 24, 32)?;
    let blob: u64 = card.create_property_blob(&mode)?.into();
    // A prior mode blob may be released after the new commit. Pin a fresh
    // equivalent blob until rollback completes rather than reusing its ID.
    let previous = card.get_crtc(crtc)?;
    let saved_mode: Option<u64> = if vm && a[1] != "--seat-vm-present" {
        previous
            .mode()
            .map(|m| card.create_property_blob(&m).map(Into::into))
            .transpose()?
    } else {
        None
    };
    let result = (|| -> Res<()> {
        let cp = Props::read(&card, con.handle())?;
        let rp = Props::read(&card, crtc)?;
        let pp = Props::read(&card, plane)?;
        let mut req = AtomicModeReq::new();
        let mut restore = AtomicModeReq::new();
        let crtc_id = u32::from(crtc) as u64;
        cp.set(&mut req, &mut restore, con.handle(), "CRTC_ID", crtc_id)?;
        rp.set(&mut req, &mut restore, crtc, "MODE_ID", blob)?;
        rp.set(&mut req, &mut restore, crtc, "ACTIVE", 1)?;
        for (name, value) in [
            ("FB_ID", u32::from(fb) as u64),
            ("CRTC_ID", crtc_id),
            ("SRC_X", 0),
            ("SRC_Y", 0),
            ("SRC_W", (w as u64) << 16),
            ("SRC_H", (h as u64) << 16),
            ("CRTC_X", 0),
            ("CRTC_Y", 0),
            ("CRTC_W", w as u64),
            ("CRTC_H", h as u64),
        ] {
            pp.set(&mut req, &mut restore, plane, name, value)?;
        }
        card.atomic_commit(
            AtomicCommitFlags::TEST_ONLY | AtomicCommitFlags::ALLOW_MODESET,
            req.clone(),
        )?;
        println!(
            "KMS_ATOMIC_TEST_PASS {}x{} pitch={} fb={:?}; no display changed",
            w, h, pitch, fb
        );
        if a[1] == "--seat-vm-present" {
            direct_present::install_signals()?;
            direct_present::once(&card, con.handle(), crtc, plane, mode, fb, blob, 4000, pump)?;
        } else if vm {
            println!(
                "KMS_VM_ORIGINAL crtc={:?} mode={:?} fb={:?} blob={:?}",
                crtc,
                previous.mode().map(|m| m.size()),
                previous.framebuffer(),
                saved_mode
            );
            if let Some(saved) = saved_mode {
                restore.add_raw_property(crtc.into(), rp.get("MODE_ID")?.0, saved);
            }
            card.atomic_commit(AtomicCommitFlags::ALLOW_MODESET, req)?;
            let actual = card.get_crtc(crtc)?;
            let scanned = actual.framebuffer() == Some(fb);
            println!(
                "KMS_VM_PRESENT scanout_fb_match={scanned} mode={:?}",
                actual.mode().map(|m| m.size())
            );
            std::thread::sleep(Duration::from_secs(4));
            // Restore exact original object properties; if the old FB is gone,
            // fail visibly and let the disposable VM end. Never use on metal.
            card.atomic_commit(
                AtomicCommitFlags::TEST_ONLY | AtomicCommitFlags::ALLOW_MODESET,
                restore.clone(),
            )?;
            card.atomic_commit(AtomicCommitFlags::ALLOW_MODESET, restore)?;
            let restored = card.get_crtc(crtc)?;
            if restored.mode().map(|m| m.size()) != previous.mode().map(|m| m.size())
                || restored.framebuffer() != previous.framebuffer()
            {
                return Err("rollback changed CRTC state".into());
            }
            println!("KMS_VM_RESTORE_PASS");
            if !scanned {
                return Err("CRTC framebuffer mismatch".into());
            }
        }
        Ok(())
    })();
    let cleanup = card
        .destroy_framebuffer(fb)
        .and_then(|_| card.destroy_dumb_buffer(buf));
    let blob_cleanup = card.destroy_property_blob(blob);
    let old_cleanup = saved_mode
        .map(|b| card.destroy_property_blob(b))
        .transpose();
    let unlock = if mediated {
        Ok(())
    } else {
        card.release_master_lock()
    };
    result?;
    cleanup?;
    blob_cleanup?;
    old_cleanup?;
    unlock?;
    println!("KMS_CLEANUP_PASS");
    Ok(())
}
fn vm_flip(
    card: &Card,
    con: control::connector::Handle,
    crtc: control::crtc::Handle,
    plane: control::plane::Handle,
    mode: control::Mode,
    pump: &dyn Fn(i32) -> Res<()>,
    event:bool,
    mailbox:bool,
    integrated:bool,
) -> Res<()> {
    struct Dumb<'a> {
        card: &'a Card,
        buf: Option<drm::control::dumbbuffer::DumbBuffer>,
        fb: Option<control::framebuffer::Handle>,
    }
    impl Drop for Dumb<'_> {
        fn drop(&mut self) {
            if let Some(fb) = self.fb.take() {
                let _ = self.card.destroy_framebuffer(fb);
            }
            if let Some(buf) = self.buf.take() {
                let _ = self.card.destroy_dumb_buffer(buf);
            }
        }
    }
    let (w, h) = mode.size();
    let mut buffers = Vec::new();
    let colors:&[u8]=if mailbox{&[0x30,0x90,0xc0]}else{&[0x30,0x90]};
    for &col in colors {
        let mut b = Dumb {
            card,
            buf: Some(card.create_dumb_buffer((w.into(), h.into()), DrmFourcc::Xrgb8888, 32)?),
            fb: None,
        };
        card.map_dumb_buffer(b.buf.as_mut().unwrap())?
            .as_mut()
            .fill(col);
        b.fb = Some(card.add_framebuffer(b.buf.as_ref().unwrap(), 24, 32)?);
        buffers.push(b);
    }
    let blob: u64 = card.create_property_blob(&mode)?.into();
    if mailbox{
        let fbs=[buffers[0].fb.unwrap(),buffers[1].fb.unwrap(),buffers[2].fb.unwrap()];
        use direct_present::MailboxLabPhase as Phase;
        let result=if integrated{
            // Only reachable behind QEMU/isolated-seat checks in run().
            // CPU Vulkan fixture transfers a real client-derived sample,
            // not production compositing or zero-copy DMA.
            (||->Res<()>{
                let runtime=std::env::var_os("XDG_RUNTIME_DIR").ok_or("private lab runtime missing")?;
                let mut server=grafito_wayland_lab::native::NativeSession::new(Path::new(&runtime))?;
                server.switch(0);
                let deadline=Instant::now()+Duration::from_secs(8);
                while server.surfaces==0{
                    pump(2)?;server.pump()?;
                    if Instant::now()>=deadline{return Err("Wayland fixture did not map".into());}
                }
                let initial:[u8;4]=server.atlas().chunks_exact(4).find(|p|p[3]==255).ok_or("no opaque fixture pixel")?.try_into()?;
                if initial!=[0xcc,0x22,0,255]{return Err("unexpected client fixture color".into());}
                let mut gpu_done=0u64;
                let mut present_done=0u64;
                vulkan_bridge::with_mailbox_lab(pump,|draw,bytes|{
                    if bytes==0||bytes>4*1024*1024{return Err("Vulkan allocation budget exceeded".into());}
                    direct_present::mailbox_probe(card,con,crtc,plane,mode,fbs,blob,pump,8,&mut|phase|{
                        match phase{
                            Phase::Produce(t)=>{
                                server.pump_mailbox()?;
                                server.admit_mailbox_frame(t)?;
                                let mut color:[u8;4]=server.atlas().chunks_exact(4).find(|p|p[3]==255)
                                    .ok_or("client color missing")?.try_into()?;
                                // Unique per-ticket stamp; validate actual Vulkan
                                // readback THEN write XRGB8888 to the granted FB.
                                color[2]=color[2].wrapping_add(t.serial() as u8);
                                let actual=draw(t.slot(),color)?;
                                let xrgb=[actual[2],actual[1],actual[0],255];
                                let buf=buffers[t.slot()].buf.as_mut().ok_or("mailbox slot missing")?;
                                let pitch=buf.pitch() as usize;
                                let row=w as usize*4;
                                let mut map=card.map_dumb_buffer(buf)?;
                                if row>pitch||map.as_mut().len()<pitch*h as usize{return Err("mailbox pitch invalid".into());}
                                for line in map.as_mut().chunks_exact_mut(pitch).take(h as usize){
                                    for pixel in line[..row].chunks_exact_mut(4){pixel.copy_from_slice(&xrgb);}
                                }
                                if map.as_mut()[..4]!=xrgb{return Err("mailbox transfer mismatch".into());}
                                server.mailbox_gpu_ready(t)?;gpu_done+=1;
                            }
                            Phase::Discard(t)=>server.discard_mailbox_frame(t)?,
                            Phase::Preflight(t)=>server.mailbox_preflight_submit(t)?,
                            Phase::Submitted(t)=>server.mailbox_submitted(t)?,
                            Phase::Confirmed(t)=>{server.complete_mailbox_frame(t)?;present_done+=1;}
                            Phase::Wait=>{server.dispatch_pending_frame()?;}
                        }
                        Ok(())
                    })?;
                    let stats=server.frame_lease_stats();
                    if gpu_done!=stats.admitted||present_done!=8||stats.retired!=8||
                        stats.admitted!=stats.retired+stats.discarded||stats.callbacks==0||stats.requeued==0{
                        return Err(format!("integrated cohort coverage incomplete {stats:?}").into());
                    }
                    println!("GRAFITO_VM_INTEGRATED_MAILBOX_PASS gpu_fences={gpu_done} kms_confirmed={present_done} wayland_callbacks={} discarded={} requeued={} allocation_bytes={bytes} exact_tile_pixels=true cpu_readback=true scope=client_sample_lavapipe_dumb_kms_not_production",
                        stats.callbacks,stats.discarded,stats.requeued);
                    Ok(())
                })
            })()
        }else{
            direct_present::mailbox_probe(card,con,crtc,plane,mode,fbs,blob,pump,128,&mut|phase|{
                if let Phase::Produce(t)=phase{
                    let buf=buffers.get_mut(t.slot()).and_then(|b|b.buf.as_mut()).ok_or("mailbox producer slot missing")?;
                    let mut map=card.map_dumb_buffer(buf)?;
                    let shade=(t.serial()%211+16) as u8;map.as_mut().fill(shade);
                }
                Ok(())
            })
        };
        let clean=card.destroy_property_blob(blob);
        result?;clean?;return Ok(());
    }
    let fbs = [buffers[0].fb.unwrap(), buffers[1].fb.unwrap()];
    // Keep the original 8-frame blocking probe. Strict event mode exercises
    // token matching and framebuffer retirement across a longer bounded run.
    let wanted=if event{128}else{8};
    let mut count = 0u32;let mut confirmed=0u32;let mut pending_observations=0u32;
    let result = direct_present::loop_frames(
        card,
        con,
        crtc,
        plane,
        mode,
        &fbs,
        blob,
        0,
        if event{direct_present::PresentMode::RequireEvent}else{direct_present::PresentMode::Blocking},
        pump,
        &mut |phase,ownership| {
            let front=match phase{
                direct_present::FramePhase::Prepare{front}=>front,
                direct_present::FramePhase::WaitingForFlip=>{pending_observations+=1;return Ok(direct_present::Step::Observed);},
                direct_present::FramePhase::Confirmed{..}=>{
                    assert!(ownership.is_idle());
                    confirmed+=1;return Ok(direct_present::Step::Observed);
                }
            };
            count += 1;
            if count > wanted {
                Ok(direct_present::Step::Stop)
            } else {
                // Dumb VM buffers were CPU-filled before entering the loop.
                let tx=ownership.begin(1-front).map_err(|e|format!("vm begin: {e:?}"))?;
                ownership.gpu_ready(tx).map_err(|e|format!("vm ready: {e:?}"))?;
                Ok(direct_present::Step::Flip(tx))
            }
        },
    );
    let clean = card.destroy_property_blob(blob);
    result?;
    clean?;
    if count != wanted+1 || confirmed!=wanted {
        return Err("VM flip/confirmed observer incomplete".into());
    }
    println!("GRAFITO_VM_FRAME_OBSERVER_PASS confirmed={confirmed} pending_observations={pending_observations} final_confirmed=true");
    println!("GRAFITO_VM_FLIP_PASS frames={wanted}");
    if event{println!("GRAFITO_VM_EVENT_FLIP_PASS frames={wanted} strict=true");}
    Ok(())
}
fn main() {
    #[cfg(feature = "xwayland")]
    if let Some(result) = grafito_wayland_lab::maybe_xwayland_launcher() {
        if let Err(e) = result { eprintln!("XWayland launcher: {e}"); std::process::exit(1); }
        return;
    }
    if let Err(e) = run() {
        eprintln!("KMS FAIL: {e}");
        std::process::exit(1)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pitch_padding_untouched() {
        let mut a = [0x99; 64 * 32];
        fill(&mut a, 64, 10, 32).unwrap();
        assert_eq!(&a[..4], &[0xe5, 0xd1, 0x39, 255]);
        assert_eq!(a[40], 0x99);
        assert_eq!(&a[31 * 64..31 * 64 + 4], &[0xe5, 0x75, 0x9d, 255]);
    }
    #[test]
    fn frame_centering() {
        let mut ppm = b"P6\n1280 720\n255\n".to_vec();
        ppm.extend_from_slice(&vec![0x33; 1280 * 720 * 3]);
        let mut a = vec![0x99; 1280 * 4 * 800];
        copy_frame(&mut a, 1280 * 4, 1280, 800, &ppm).unwrap();
        assert_eq!(&a[..4], &[0; 4]);
        assert_eq!(
            &a[40 * 1280 * 4..40 * 1280 * 4 + 4],
            &[0x33, 0x33, 0x33, 255]
        );
        assert!(copy_frame(&mut a, 1280 * 4, 1280, 800, &ppm[..15]).is_err());
    }
    #[test]
    fn reject_dimensions() {
        let mut a = [0; 4];
        assert!(fill(&mut a, 3, 1, 1).is_err());
        assert!(fill(&mut a, 4, 1, 2).is_err());
        assert!(fill(&mut a, 4, 0, 1).is_err());
    }
}

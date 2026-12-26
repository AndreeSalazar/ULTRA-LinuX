// SPDX-License-Identifier: GPL-2.0-only
//! EGL/GBM scanout proof. No readback, mapping or copies of whole frames.
//! Unsafe calls confined to this module: EGL/GL native pointer lifetimes,
//! same-thread context and one front-buffer lock per successful EGL swap.
use super::{Card, Props, Res};
use drm::{
    buffer::{DrmFourcc, DrmModifier},
    control::{self, atomic::AtomicModeReq, AtomicCommitFlags, Device as _, FbCmd2Flags},
    Device as _, DriverCapability,
};
use gbm::{AsRaw, BufferObjectFlags};
use glow::HasContext;
use khronos_egl as egl;
use std::time::Duration;

struct Egl<'a> {
    api: &'a egl::DynamicInstance<egl::EGL1_5>,
    display: egl::Display,
    context: Option<egl::Context>,
    surface: Option<egl::Surface>,
}
impl Drop for Egl<'_> {
    fn drop(&mut self) {
        let _ = self.api.make_current(self.display, None, None, None);
        if let Some(s) = self.surface.take() {
            let _ = self.api.destroy_surface(self.display, s);
        }
        if let Some(c) = self.context.take() {
            let _ = self.api.destroy_context(self.display, c);
        }
        let _ = self.api.terminate(self.display);
    }
}
struct Frame<'a> {
    card: &'a Card,
    fb: control::framebuffer::Handle,
    // BO is released after remove_framebuffer, and only AFTER a subsequent
    // blocking atomic commit has made it inactive (or rollback).
    _bo: gbm::BufferObject<()>,
}
impl Drop for Frame<'_> {
    fn drop(&mut self) {
        if let Err(e) = self.card.destroy_framebuffer(self.fb) {
            eprintln!("GBM_FB_CLEANUP_FAIL {e}");
        }
    }
}
pub(super) fn build_request(
    card: &Card,
    con: control::connector::Handle,
    crtc: control::crtc::Handle,
    plane: control::plane::Handle,
    mode: control::Mode,
    blob: u64,
) -> Res<(AtomicModeReq, AtomicModeReq, control::property::Handle)> {
    let cp = Props::read(card, con)?;
    let rp = Props::read(card, crtc)?;
    let pp = Props::read(card, plane)?;
    let mut req = AtomicModeReq::new();
    let mut restore = AtomicModeReq::new();
    let crtc_id = u32::from(crtc) as u64;
    let (w, h) = mode.size();
    cp.set(&mut req, &mut restore, con, "CRTC_ID", crtc_id)?;
    rp.set(&mut req, &mut restore, crtc, "MODE_ID", blob)?;
    rp.set(&mut req, &mut restore, crtc, "ACTIVE", 1)?;
    for (n, v) in [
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
        pp.set(&mut req, &mut restore, plane, n, v)?;
    }
    pp.set(&mut req, &mut restore, plane, "FB_ID", 0)?;
    Ok((req, restore, pp.get("FB_ID")?.0))
}
fn draw(gl: &glow::Context, w: i32, h: i32, index: u8) -> Res<()> {
    // SAFETY: single current EGL GLES context; fixed viewport/scissor within
    // validated dimensions. No raw buffers or client pointers passed to GL.
    unsafe {
        gl.viewport(0, 0, w, h);
        gl.disable(glow::SCISSOR_TEST);
        gl.clear_color(
            0x21 as f32 / 255.,
            0x27 as f32 / 255.,
            0x2d as f32 / 255.,
            1.,
        );
        gl.clear(glow::COLOR_BUFFER_BIT);
        gl.enable(glow::SCISSOR_TEST);
        gl.scissor(0, 0, w / 2, h);
        gl.clear_color(
            0x16 as f32 / 255.,
            0x1b as f32 / 255.,
            0x21 as f32 / 255.,
            1.,
        );
        gl.clear(glow::COLOR_BUFFER_BIT);
        gl.scissor(0, h - h / 16, w, h / 16);
        let top = if index == 2 {
            [0x39, 0xd1, 0xe5]
        } else if index == 1 {
            [0xea, 0x6b, 0x78]
        } else {
            [0x11, 0x44, 0x88]
        };
        gl.clear_color(
            top[0] as f32 / 255.,
            top[1] as f32 / 255.,
            top[2] as f32 / 255.,
            1.,
        );
        gl.clear(glow::COLOR_BUFFER_BIT);
        gl.scissor(0, 0, w, h / 16);
        gl.clear_color(
            0x9d as f32 / 255.,
            0x75 as f32 / 255.,
            0xe5 as f32 / 255.,
            1.,
        );
        gl.clear(glow::COLOR_BUFFER_BIT);
        gl.disable(glow::SCISSOR_TEST);
        // Explicit completion for the lab. Production uses fences/events,
        // not glFinish. No readback or frame copy.
        gl.finish();
        let err = gl.get_error();
        if err != glow::NO_ERROR {
            return Err(format!("GLES error {err:#x}").into());
        }
    }
    Ok(())
}

pub fn run(
    card: &Card,
    con: control::connector::Handle,
    crtc: control::crtc::Handle,
    plane: control::plane::Handle,
    mode: control::Mode,
    vm: bool,
) -> Res<()> {
    let (w, h) = mode.size();
    // dup shares the original DRM file/handle namespace; KMS can use the BO
    // handles GBM creates without importing via a second DRM device.
    let dev = gbm::Device::new(card.0.try_clone()?)?;
    let usage = BufferObjectFlags::SCANOUT | BufferObjectFlags::RENDERING;
    if !dev.is_format_supported(DrmFourcc::Xrgb8888, usage) {
        return Err("GBM XRGB8888 render+scanout unsupported".into());
    }
    println!("GBM_DEVICE backend={}", dev.backend_name());
    let window: gbm::Surface<()> =
        dev.create_surface(w as u32, h as u32, DrmFourcc::Xrgb8888, usage)?;
    // SAFETY: load system EGL; GBM pointers remain valid until after EGL
    // surface/context/display cleanup. No foreign Wayland or X11 display.
    let api = unsafe { egl::DynamicInstance::<egl::EGL1_5>::load_required() }?;
    let display = unsafe {
        api.get_platform_display(0x31d7, dev.as_raw().cast_mut().cast(), &[egl::ATTRIB_NONE])
    }?;
    api.initialize(display)?;
    let mut session = Egl {
        api: &api,
        display,
        context: None,
        surface: None,
    };
    api.bind_api(egl::OPENGL_ES_API)?;
    let mut configs = Vec::with_capacity(256);
    api.choose_config(
        display,
        &[
            egl::SURFACE_TYPE,
            egl::WINDOW_BIT,
            egl::RENDERABLE_TYPE,
            egl::OPENGL_ES2_BIT,
            egl::RED_SIZE,
            8,
            egl::GREEN_SIZE,
            8,
            egl::BLUE_SIZE,
            8,
            egl::NONE,
        ],
        &mut configs,
    )?;
    let config = configs
        .into_iter()
        .find(|c| {
            api.get_config_attrib(display, *c, egl::NATIVE_VISUAL_ID)
                .ok()
                == Some(DrmFourcc::Xrgb8888 as i32)
        })
        .ok_or("no EGL XRGB8888 window config")?;
    let ctx = api.create_context(
        display,
        config,
        None,
        &[egl::CONTEXT_CLIENT_VERSION, 2, egl::NONE],
    )?;
    session.context = Some(ctx);
    let surf = unsafe {
        api.create_platform_window_surface(
            display,
            config,
            window.as_raw().cast_mut().cast(),
            &[egl::ATTRIB_NONE],
        )
    }?;
    session.surface = Some(surf);
    api.make_current(display, Some(surf), Some(surf), Some(ctx))?;
    let gl = unsafe {
        glow::Context::from_loader_function(|n| {
            api.get_proc_address(n)
                .map_or(std::ptr::null(), |p| p as *const _)
        })
    };
    let renderer = unsafe { gl.get_parameter_string(glow::RENDERER) };
    println!("GBM_EGL_RENDERER {renderer}");
    if !vm
        && ["llvmpipe", "softpipe", "swrast", "software", "unknown"]
            .iter()
            .any(|p| renderer.to_ascii_lowercase().contains(p))
    {
        return Err("physical GBM requires hardware renderer".into());
    }
    println!("GBM_EGL_READY");
    let old = card.get_crtc(crtc)?;
    let original_blob = if vm {
        old.mode()
            .map(|m| card.create_property_blob(&m).map(Into::<u64>::into))
            .transpose()?
    } else {
        None
    };
    let mode_blob: u64 = card.create_property_blob(&mode)?.into();
    let (req, mut restore, fb_prop) = build_request(card, con, crtc, plane, mode, mode_blob)?;
    if let Some(b) = original_blob {
        restore.add_raw_property(crtc.into(), Props::read(card, crtc)?.get("MODE_ID")?.0, b);
    }
    let mut current: Option<Frame<'_>> = None;
    let mut pending: Option<Frame<'_>> = None;
    let mut changed = false;
    let mut last = None;
    let result = (|| -> Res<()> {
        for i in 0..if vm { 3 } else { 1 } {
            if !window.has_free_buffers() {
                return Err("GBM buffer pool exhausted".into());
            }
            draw(&gl, w.into(), h.into(), i).map_err(|e| format!("draw: {e}"))?;
            api.swap_buffers(display, surf)
                .map_err(|e| format!("swap: {e}"))?;
            // SAFETY: exactly one lock after this successful swap. The
            // locked BO remains alive through the blocking atomic commit.
            let bo =
                unsafe { window.lock_front_buffer() }.map_err(|e| format!("lock front: {e}"))?;
            if bo.width() != w as u32
                || bo.height() != h as u32
                || bo.format() != DrmFourcc::Xrgb8888
                || bo.plane_count() == 0
                || bo.plane_count() > 4
            {
                return Err("invalid GBM front buffer".into());
            }
            let modifier = bo.modifier();
            let flags = if modifier == DrmModifier::Invalid {
                FbCmd2Flags::empty()
            } else {
                FbCmd2Flags::MODIFIERS
            };
            let mods = card
                .get_driver_capability(DriverCapability::AddFB2Modifiers)
                .unwrap_or(0);
            println!("GBM_BO seq={i} planes={} offset={} stride={} modifier={modifier:?} modifiers_cap={mods}",bo.plane_count(),bo.offset(0),bo.stride());
            // Legacy fb creation is valid only for a known single-plane,
            // zero-offset linear layout (or implicit modifier), never tiled.
            let linear = bo.plane_count() == 1
                && bo.offset(0) == 0
                && matches!(modifier, DrmModifier::Linear | DrmModifier::Invalid);
            let fb = if mods == 0 && linear {
                card.add_framebuffer(&bo, 24, 32)
                    .map_err(|e| format!("legacy addfb: {e}"))?
            } else {
                if mods == 0 && modifier != DrmModifier::Invalid {
                    return Err("driver cannot express GBM modifier".into());
                }
                match card.add_planar_framebuffer(&bo, flags) {
                    Ok(f) => f,
                    Err(e) if linear => {
                        println!("GBM_ADDFB2_LINEAR_RETRY {e}");
                        card.add_framebuffer(&bo, 24, 32)
                            .map_err(|e| format!("legacy addfb: {e}"))?
                    }
                    Err(e) => return Err(format!("planar addfb: {e}").into()),
                }
            };
            pending = Some(Frame { card, fb, _bo: bo });
            let mut update = req.clone();
            update.add_raw_property(plane.into(), fb_prop, u32::from(fb) as u64);
            card.atomic_commit(
                AtomicCommitFlags::TEST_ONLY | AtomicCommitFlags::ALLOW_MODESET,
                update.clone(),
            )
            .map_err(|e| format!("GBM atomic test: {e}"))?;
            println!("GBM_ATOMIC_TEST_PASS seq={i} fb={fb:?} modifier={modifier:?}");
            if vm {
                card.atomic_commit(AtomicCommitFlags::ALLOW_MODESET, update)
                    .map_err(|e| format!("GBM commit: {e}"))?;
                changed = true;
                if card.get_crtc(crtc)?.framebuffer() != Some(fb) || last == Some(fb) {
                    return Err("unexpected scanout framebuffer".into());
                }
                last = Some(fb);
                // Commit is synchronous; prior scanout no longer uses old BO.
                current = pending.take();
                println!("GBM_SCANOUT seq={i} fb={fb:?}");
                std::thread::sleep(Duration::from_millis(80));
            } else {
                drop(pending.take());
            }
        }
        if vm {
            println!("KMS_VM_PRESENT scanout_fb_match=true mode=Some(({w}, {h})) gbm_frames=3 no_readback=true");
            std::thread::sleep(Duration::from_secs(4));
        }
        Ok(())
    })();
    // Recovery even if a later frame fails. Never free an active BO first.
    let recovery = if changed {
        card.atomic_commit(
            AtomicCommitFlags::TEST_ONLY | AtomicCommitFlags::ALLOW_MODESET,
            restore.clone(),
        )
        .and_then(|_| card.atomic_commit(AtomicCommitFlags::ALLOW_MODESET, restore))
    } else {
        Ok(())
    };
    if recovery.is_ok() && changed {
        let actual = card.get_crtc(crtc)?;
        if actual.framebuffer() != old.framebuffer()
            || actual.mode().map(|m| m.size()) != old.mode().map(|m| m.size())
        {
            return Err("GBM rollback mismatch".into());
        }
        println!("KMS_VM_RESTORE_PASS");
    }
    drop(pending);
    drop(current);
    card.destroy_property_blob(mode_blob)?;
    if let Some(b) = original_blob {
        card.destroy_property_blob(b)?;
    }
    result?;
    recovery?;
    println!("GBM_CLEANUP_PASS");
    Ok(())
}

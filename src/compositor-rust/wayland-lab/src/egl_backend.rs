// SPDX-License-Identifier: GPL-2.0-only
//! EGL offscreen renderer, no native display or DRM master required.
//! All EGL initialization lives here; policy remains safe/no_std.
use super::{RenderBackend, Result, H, W};
use smithay::{
    backend::{
        allocator::Fourcc,
        egl::{native::EGLSurfacelessDisplay, EGLContext, EGLDevice, EGLDisplay},
        renderer::{
            damage::OutputDamageTracker,
            element::surface::WaylandSurfaceRenderElement,
            gles::{ffi, GlesRenderbuffer, GlesRenderer},
            Bind, ExportMem, Frame, Offscreen, Renderer,
        },
    },
    desktop::{Space, Window},
    output::Output,
    utils::{Rectangle, Transform},
};
use std::{ffi::CStr, io::Write, path::Path};

fn renderer() -> Result<GlesRenderer> {
    // Prefer a real device with a render node; no implicit change to Pixman.
    // An explicit device path is optional (e.g. /dev/dri/renderD128).
    let requested = std::env::var_os("GRAFITO_EGL_DEVICE");
    let device = match EGLDevice::enumerate() {
        Ok(mut devices) => devices.find(|d| {
            let render = d.render_device_path().ok();
            let drm = d.drm_device_path().ok();
            if let Some(path) = &requested {
                render.as_deref() == Some(Path::new(path))
                    || drm.as_deref() == Some(Path::new(path))
            } else {
                render.is_some() || drm.is_some()
            }
        }),
        Err(e) if requested.is_some() => return Err(e.into()),
        Err(_) => None,
    };
    // SAFETY: only Smithay owns/terminates the EGLDisplay; no foreign
    // EGL lifecycle or shared context exists in this laboratory.
    let has_device = device.is_some();
    let display = match device {
        Some(d) => {
            eprintln!(
                "GRAFITO_EGL_DEVICE {:?}",
                d.render_device_path().or_else(|_| d.drm_device_path())?
            );
            unsafe { EGLDisplay::new(d)? }
        }
        None if requested.is_some() => return Err("requested EGL device not enumerated".into()),
        None => unsafe { EGLDisplay::new(EGLSurfacelessDisplay)? },
    };
    let context = EGLContext::new(&display)?;
    // SAFETY: context freshly created on this single event-loop thread;
    // never shared or moved to other threads.
    let mut renderer = unsafe { GlesRenderer::new(context)? };
    let name = renderer.with_context(|gl| {
        // SAFETY: GL context current, GetString returns driver-owned
        // immutable NUL-terminated data copied before leaving context.
        let ptr = unsafe { gl.GetString(ffi::RENDERER) };
        if ptr.is_null() {
            "unknown".to_owned()
        } else {
            unsafe { CStr::from_ptr(ptr.cast()) }
                .to_string_lossy()
                .into_owned()
        }
    })?;
    eprintln!("GRAFITO_BACKEND egl renderer={name}");
    if std::env::var_os("GRAFITO_REQUIRE_GPU").is_some() {
        let n = name.to_ascii_lowercase();
        if !has_device
            || [
                "llvmpipe",
                "softpipe",
                "swrast",
                "software",
                "swiftshader",
                "unknown",
            ]
            .iter()
            .any(|word| n.contains(word))
        {
            return Err("hardware GPU required; software renderer rejected".into());
        }
    }
    Ok(renderer)
}

pub struct EglBackend {
    renderer: GlesRenderer,
    buffer: GlesRenderbuffer,
    damage: OutputDamageTracker,
    initialized: bool,
}
impl EglBackend {
    pub fn new(output: &Output) -> Result<Self> {
        let mut renderer = renderer()?;
        let buffer = renderer.create_buffer(Fourcc::Abgr8888, (W, H).into())?;
        Ok(Self {
            renderer,
            buffer,
            damage: OutputDamageTracker::from_output(output),
            initialized: false,
        })
    }
}
impl RenderBackend for EglBackend {
    fn render(&mut self, output: &Output, space: &Space<Window>) -> Result<Option<u64>> {
        let mut fb = self.renderer.bind(&mut self.buffer)?;
        let result = smithay::desktop::space::render_output::<
            _,
            WaylandSurfaceRenderElement<GlesRenderer>,
            _,
            _,
        >(
            output,
            &mut self.renderer,
            &mut fb,
            1.0,
            usize::from(self.initialized),
            [space],
            &[],
            &mut self.damage,
            [0.055, 0.065, 0.075, 1.0],
        )?;
        result.sync.wait()?;
        self.initialized = true;
        Ok(result.damage.map(|damage| {
            damage
                .iter()
                .map(|r| r.size.w.max(0) as u64 * r.size.h.max(0) as u64)
                .sum()
        }))
    }
    fn capture(&mut self, capture: &Path) -> Result<()> {
        if !self.initialized {
            return Err("capture before first valid render".into());
        }
        let bytes = read_rgba(&mut self.renderer, &mut self.buffer, W, H)?;
        let tmp = capture.with_extension("part");
        let mut file = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        write!(file, "P6\n{W} {H}\n255\n")?;
        for px in bytes.chunks_exact(4) {
            file.write_all(&px[..3])?;
        }
        file.flush()?;
        std::fs::rename(tmp, capture)?;
        Ok(())
    }
}
fn read_rgba(
    renderer: &mut GlesRenderer,
    buffer: &mut GlesRenderbuffer,
    w: i32,
    h: i32,
) -> Result<Vec<u8>> {
    let fb = renderer.bind(buffer)?;
    let mapped =
        renderer.copy_framebuffer(&fb, Rectangle::from_size((w, h).into()), Fourcc::Abgr8888)?;
    let bytes = renderer.map_texture(&mapped)?;
    let row = (w as usize) * 4;
    if bytes.len() != row * h as usize {
        return Err("unexpected framebuffer size".into());
    }
    // Smithay 0.7's offscreen Normal projection already places logical
    // top rows first in its readback; flipping here inverts the desktop.
    // The asymmetric smoke test verifies this against Pixman's output.
    Ok(bytes.to_vec())
}
pub fn smoke() -> Result<()> {
    let mut r = renderer()?;
    let mut buffer: GlesRenderbuffer = r.create_buffer(Fourcc::Abgr8888, (64, 32).into())?;
    {
        let mut fb = r.bind(&mut buffer)?;
        let mut frame = r.render(&mut fb, (64, 32).into(), Transform::Normal)?;
        frame.clear(
            [0.0, 0.0, 1.0, 1.0].into(),
            &[Rectangle::from_size((64, 32).into())],
        )?;
        frame.clear(
            [1.0, 0.0, 0.0, 1.0].into(),
            &[Rectangle::new((0, 0).into(), (64, 16).into())],
        )?;
        frame.finish()?.wait()?;
    }
    let bytes = read_rgba(&mut r, &mut buffer, 64, 32)?;
    let top = &bytes[..4];
    let bottom = &bytes[(31 * 64) * 4..(31 * 64) * 4 + 4];
    if top != [255, 0, 0, 255] || bottom != [0, 0, 255, 255] {
        return Err(format!("readback mismatch top={top:?} bottom={bottom:?}").into());
    }
    let mut cpu = smithay::backend::renderer::pixman::PixmanRenderer::new()?;
    let mut pix: pixman::Image<'static, 'static> =
        cpu.create_buffer(Fourcc::Abgr8888, (64, 32).into())?;
    {
        let mut fb = cpu.bind(&mut pix)?;
        let mut frame = cpu.render(&mut fb, (64, 32).into(), Transform::Normal)?;
        frame.clear(
            [0.0, 0.0, 1.0, 1.0].into(),
            &[Rectangle::from_size((64, 32).into())],
        )?;
        frame.clear(
            [1.0, 0.0, 0.0, 1.0].into(),
            &[Rectangle::new((0, 0).into(), (64, 16).into())],
        )?;
        frame.finish()?.wait()?;
    }
    let fb = cpu.bind(&mut pix)?;
    let mapped =
        cpu.copy_framebuffer(&fb, Rectangle::from_size((64, 32).into()), Fourcc::Abgr8888)?;
    let expected = cpu.map_texture(&mapped)?;
    if bytes != expected {
        return Err("GLES/Pixman pixel mismatch".into());
    }
    eprintln!(
        "GRAFITO_EGL_SMOKE_OK pixels=2048 exact_pixman_match=true top={top:?} bottom={bottom:?}"
    );
    Ok(())
}

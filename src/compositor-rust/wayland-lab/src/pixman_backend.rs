// SPDX-License-Identifier: GPL-2.0-only
//! Backend Pixman offscreen y contrato de laboratorio.
use super::*;

pub(super) trait RenderBackend {
    fn render(&mut self, output: &Output, space: &Space<Window>) -> Result<Option<u64>>;
    fn capture(&mut self, capture: &std::path::Path) -> Result<()>;
}
pub(super) struct CpuPixman {
    renderer: PixmanRenderer,
    damage: OutputDamageTracker,
    buffer: pixman::Image<'static, 'static>,
    initialized: bool,
}
impl CpuPixman {
    pub(super) fn new(output: &Output) -> Result<Self> {
        let mut renderer = PixmanRenderer::new()?;
        let buffer = renderer.create_buffer(Fourcc::Abgr8888, (W, H).into())?;
        Ok(Self {
            renderer,
            damage: OutputDamageTracker::from_output(output),
            buffer,
            initialized: false,
        })
    }
}
impl RenderBackend for CpuPixman {
    fn render(&mut self, output: &Output, space: &Space<Window>) -> Result<Option<u64>> {
        let mut fb = self.renderer.bind(&mut self.buffer)?;
        // The same buffer is retained. Age=1 only after a successful initial render.
        let result = smithay::desktop::space::render_output::<
            _,
            WaylandSurfaceRenderElement<PixmanRenderer>,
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
        let pixels = result.damage.map(|damage| {
            damage
                .iter()
                .map(|r| (r.size.w.max(0) as u64) * (r.size.h.max(0) as u64))
                .sum()
        });
        self.initialized = true;
        Ok(pixels)
    }
    fn capture(&mut self, capture: &std::path::Path) -> Result<()> {
        if !self.initialized {
            return Err("capture before first valid render".into());
        }
        let fb = self.renderer.bind(&mut self.buffer)?;
        let mapped = self.renderer.copy_framebuffer(
            &fb,
            Rectangle::from_size((W, H).into()),
            Fourcc::Abgr8888,
        )?;
        let bytes = self.renderer.map_texture(&mapped)?;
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

// SPDX-License-Identifier: GPL-2.0-only
use crate::scene::{Scene, H, W};
use std::error::Error;
// Core scene does not depend on a renderer implementation.
pub(crate) trait Backend {
    fn render(&mut self, scene: &Scene) -> Result<Vec<u8>, Box<dyn Error>>;
    fn name(&self) -> &'static str;
}
pub(crate) struct Software {
    buffer: Vec<u8>,
}
impl Software {
    pub(crate) fn new() -> Self {
        Self {
            buffer: vec![0; W as usize * H as usize * 4],
        }
    }
}
impl Backend for Software {
    fn name(&self) -> &'static str {
        "cpu-reference"
    }
    fn render(&mut self, scene: &Scene) -> Result<Vec<u8>, Box<dyn Error>> {
        self.buffer.fill(0);
        for d in &scene.commands {
            let r = d.rect;
            for y in r.y()..r.y() + r.height() {
                let start = ((y * W + r.x()) * 4) as usize;
                let end = start + r.width() as usize * 4;
                for pixel in self.buffer[start..end].chunks_exact_mut(4) {
                    pixel.copy_from_slice(&[d.color[0], d.color[1], d.color[2], 255]);
                }
            }
        }
        Ok(self.buffer.clone())
    }
}
#[cfg(feature = "pixman")]
pub(crate) mod smithay_backend {
    use super::*;
    use smithay::backend::allocator::Fourcc;
    use smithay::backend::renderer::{
        pixman::PixmanRenderer, Bind, Color32F, ExportMem, Frame, Offscreen, Renderer,
    };
    use smithay::utils::{Rectangle, Transform};
    pub struct Pixman {
        renderer: PixmanRenderer,
    }
    impl Pixman {
        pub fn new() -> Result<Self, Box<dyn Error>> {
            Ok(Self {
                renderer: PixmanRenderer::new()?,
            })
        }
    }
    impl Backend for Pixman {
        fn name(&self) -> &'static str {
            "smithay-pixman"
        }
        fn render(&mut self, scene: &Scene) -> Result<Vec<u8>, Box<dyn Error>> {
            let size = (W as i32, H as i32);
            let mut offscreen = self.renderer.create_buffer(Fourcc::Abgr8888, size.into())?;
            let mut fb = self.renderer.bind(&mut offscreen)?;
            let mut frame = self
                .renderer
                .render(&mut fb, size.into(), Transform::Normal)?;
            frame.clear(
                Color32F::new(0.0, 0.0, 0.0, 1.0),
                &[Rectangle::from_size(size.into())],
            )?;
            for d in &scene.commands {
                let r = d.rect;
                let target = Rectangle::new(
                    (r.x() as i32, r.y() as i32).into(),
                    (r.width() as i32, r.height() as i32).into(),
                );
                let color = Color32F::new(
                    d.color[0] as f32 / 255.,
                    d.color[1] as f32 / 255.,
                    d.color[2] as f32 / 255.,
                    1.,
                );
                frame.draw_solid(target, &[Rectangle::from_size(target.size)], color)?;
            }
            frame.finish()?.wait()?;
            let mapped = self.renderer.copy_framebuffer(
                &fb,
                Rectangle::from_size(size.into()),
                Fourcc::Abgr8888,
            )?;
            Ok(self.renderer.map_texture(&mapped)?.to_vec())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_frame_is_bounded_and_opaque() {
        let scene = crate::scene::scene().unwrap();
        let mut cpu = Software::new();
        let pixels = cpu.render(&scene).unwrap();
        assert_eq!(pixels.len(), (W * H * 4) as usize);
        assert!(pixels.chunks_exact(4).all(|p| p[3] == 255));
    }
    #[cfg(feature = "pixman")]
    #[test]
    fn independent_backends_render_identical_pixels() {
        let scene = crate::scene::scene().unwrap();
        let cpu = Software::new().render(&scene).unwrap();
        let pixman = smithay_backend::Pixman::new()
            .unwrap()
            .render(&scene)
            .unwrap();
        assert_eq!(cpu, pixman);
    }
}

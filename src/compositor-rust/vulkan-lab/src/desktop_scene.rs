// SPDX-License-Identifier: GPL-2.0-only
//! Static design scene. Geometry is backend-independent; Vulkan rasterizes it.
//! Sample labels are deliberately non-interactive and signal LAB, not telemetry.
use crate::motion::MotionFrame;
#[path = "prisma.rs"]
mod prisma;
#[path = "shell_scene.rs"]
mod shell_scene;
use fontdue::{Font, FontSettings, Metrics};
pub use shell_scene::{build_shell_transition, render_shell_into};
use std::f32::consts::PI;
use std::{collections::BTreeMap, rc::Rc};
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub color: [f32; 4],
    pub uv: [u16; 2],
}
type Col = [f32; 4];
fn c(rgb: u32) -> Col {
    [
        ((rgb >> 16) & 255) as f32 / 255.,
        ((rgb >> 8) & 255) as f32 / 255.,
        (rgb & 255) as f32 / 255.,
        1.,
    ]
}
fn a(mut c: Col, alpha: f32) -> Col {
    c[3] = alpha;
    c
}
const W: f32 = 1280.;
const H: f32 = 720.;
const GLYPH_CACHE_LIMIT: usize = 512;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GlyphRect {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    alpha: u8,
}
struct Glyph {
    metrics: Metrics,
    rects: Vec<GlyphRect>,
    horizontal_runs: usize,
}
#[derive(Default, Debug)]
pub struct GlyphStats {
    pub hits: usize,
    pub misses: usize,
    pub runs: usize,
    pub rects: usize,
}
/// Merge only equal quantized coverage in the same contiguous columns.
/// Rectangles are disjoint; every covered glyph pixel retains its alpha.
fn glyph_rectangles(bitmap: &[u8], width: usize, height: usize) -> (Vec<GlyphRect>, usize) {
    let mut out: Vec<GlyphRect> = Vec::new();
    let mut previous: Vec<usize> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut runs = 0;
    for y in 0..height {
        current.clear();
        let mut x = 0;
        while x < width {
            let alpha = bitmap[y * width + x] >> 4;
            let mut end = x + 1;
            while end < width && bitmap[y * width + end] >> 4 == alpha {
                end += 1;
            }
            if alpha != 0 {
                runs += 1;
                let w = end - x;
                let idx = if let Some(&i) = previous.iter().find(|&&i| {
                    let r = out[i];
                    r.x == x && r.w == w && r.alpha == alpha && r.y + r.h == y
                }) {
                    out[i].h += 1;
                    i
                } else {
                    let i = out.len();
                    out.push(GlyphRect {
                        x,
                        y,
                        w,
                        h: 1,
                        alpha,
                    });
                    i
                };
                current.push(idx);
            }
            x = end;
        }
        core::mem::swap(&mut current, &mut previous);
    }
    (out, runs)
}
pub struct Scene {
    pub vertices: Vec<Vertex>,
    pub top_range:(u32,u32),
    pub dock_range:(u32,u32),
    pub background_end:u32,
    pub empty_range:(u32,u32),
    raster_scale:f32,
    regular: Font,
    bold: Font,
    glass: bool,
    material: Option<[f32; 4]>,
    glyph_cache: BTreeMap<(char, u32, bool), Rc<Glyph>>,
    pub glyph_stats: GlyphStats,
}
impl Scene {
    fn new(glass: bool) -> Self {
        Self {
            vertices: Vec::new(),
            top_range:(0,0),dock_range:(0,0),background_end:0,empty_range:(0,0),raster_scale:1.,
            glass,
            material: None,
            glyph_cache: BTreeMap::new(),
            glyph_stats: GlyphStats::default(),
            regular: Font::from_bytes(
                include_bytes!("../assets/Inter-Regular.ttf") as &[u8],
                FontSettings::default(),
            )
            .unwrap(),
            bold: Font::from_bytes(
                include_bytes!("../assets/Inter-Bold.ttf") as &[u8],
                FontSettings::default(),
            )
            .unwrap(),
        }
    }
    pub fn set_raster_scale(&mut self,scale:f32){
        let scale=scale.clamp(1.,2.);
        if self.raster_scale!=scale{self.raster_scale=scale;self.glyph_cache.clear();}
    }
    fn reset(&mut self, glass: bool) {
        self.vertices.clear();
        self.top_range=(0,0);self.dock_range=(0,0);self.background_end=0;self.empty_range=(0,0);
        self.glass = glass;
        self.material = None;
        self.glyph_stats = GlyphStats::default();
    }
    fn v(&mut self, p: [f32; 2], color: Col) {
        // 4-byte material coordinate. 0xffff/0xffff is reserved for matte.
        // Glass UV values never reach sentinel, even at an antialiased rim.
        let uv = self.material.map_or([u16::MAX; 2], |[x, y, w, h]| {
            [
                (((p[0] - x) / w).clamp(0., 1.) * 65534.).round() as u16,
                (((p[1] - y) / h).clamp(0., 1.) * 65534.).round() as u16,
            ]
        });
        self.vertices.push(Vertex {
            pos: [p[0] / W * 2. - 1., p[1] / H * 2. - 1.],
            color,
            uv,
        });
    }
    fn glass_round(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Col) {
        if self.glass {
            self.material = Some([x, y, w, h]);
        }
        self.round(x, y, w, h, r, color);
        self.material = None;
    }
    fn tri(&mut self, p: [[f32; 2]; 3], colors: [Col; 3]) {
        for i in 0..3 {
            self.v(p[i], colors[i]);
        }
    }
    fn quad(&mut self, p: [[f32; 2]; 4], cols: [Col; 4]) {
        self.tri([p[0], p[1], p[2]], [cols[0], cols[1], cols[2]]);
        self.tri([p[0], p[2], p[3]], [cols[0], cols[2], cols[3]]);
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Col) {
        if w <= 0. || h <= 0. {
            return;
        }
        self.quad([[x, y], [x + w, y], [x + w, y + h], [x, y + h]], [color; 4]);
    }
    fn gradient(&mut self, x: f32, y: f32, w: f32, h: f32, t: Col, b: Col) {
        self.quad(
            [[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
            [t, t, b, b],
        );
    }
    fn round(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Col) {
        let r = r.min(w / 2.).min(h / 2.);
        if r < 0.5 {
            self.rect(x, y, w, h, color);
            return;
        }
        let centers = [
            [x + w - r, y + r],
            [x + w - r, y + h - r],
            [x + r, y + h - r],
            [x + r, y + r],
        ];
        let mut pts = Vec::with_capacity(36);
        let mut outer = Vec::with_capacity(36);
        for (j, center) in centers.into_iter().enumerate() {
            for i in 0..=8 {
                let angle = (-0.5 + j as f32 * 0.5 + i as f32 / 8. * 0.5) * PI;
                let (s, co) = angle.sin_cos();
                pts.push([center[0] + r * co, center[1] + r * s]);
                outer.push([center[0] + (r + 0.75) * co, center[1] + (r + 0.75) * s]);
            }
        }
        let mid = [x + w / 2., y + h / 2.];
        for i in 0..pts.len() {
            let j = (i + 1) % pts.len();
            self.tri([mid, pts[i], pts[j]], [color; 3]);
            self.quad(
                [pts[i], pts[j], outer[j], outer[i]],
                [color, color, a(color, 0.), a(color, 0.)],
            );
        }
    }
    fn circle(&mut self, x: f32, y: f32, r: f32, color: Col) {
        self.round(x - r, y - r, 2. * r, 2. * r, r, color)
    }
    fn line(&mut self, p: [f32; 2], q: [f32; 2], th: f32, col: Col) {
        let dx = q[0] - p[0];
        let dy = q[1] - p[1];
        let len = (dx * dx + dy * dy).sqrt();
        if len == 0. {
            return;
        }
        let n = [-dy / len * th / 2., dx / len * th / 2.];
        self.quad(
            [
                [p[0] + n[0], p[1] + n[1]],
                [q[0] + n[0], q[1] + n[1]],
                [q[0] - n[0], q[1] - n[1]],
                [p[0] - n[0], p[1] - n[1]],
            ],
            [col; 4],
        );
    }
    fn path(&mut self, p: &[[f32; 2]], th: f32, col: Col) {
        for s in p.windows(2) {
            self.line(s[0], s[1], th, col);
        }
    }
    fn text_width(&self, text: &str, size: f32, bold: bool) -> f32 {
        let f = if bold { &self.bold } else { &self.regular };
        text.chars()
            .map(|ch| f.metrics(ch, size*self.raster_scale).advance_width/self.raster_scale)
            .sum()
    }
    fn text(&mut self, mut x: f32, baseline: f32, text: &str, size: f32, bold: bool, color: Col) {
        let scale=self.raster_scale;let native_size=size*scale;
        for ch in text.chars() {
            let key = (ch, native_size.to_bits(), bold);
            let glyph = if let Some(g) = self.glyph_cache.get(&key) {
                self.glyph_stats.hits += 1;
                Rc::clone(g)
            } else {
                self.glyph_stats.misses += 1;
                let (m, b) = if bold {
                    self.bold.rasterize(ch, native_size)
                } else {
                    self.regular.rasterize(ch, native_size)
                };
                let (rects, horizontal_runs) = glyph_rectangles(&b, m.width, m.height);
                let g = Rc::new(Glyph {
                    metrics: m,
                    rects,
                    horizontal_runs,
                });
                if self.glyph_cache.len() < GLYPH_CACHE_LIMIT {
                    self.glyph_cache.insert(key, Rc::clone(&g));
                }
                g
            };
            let m = &glyph.metrics;
            let left = (x*scale + m.xmin as f32).round()/scale;
            let top = (baseline*scale - m.ymin as f32 - m.height as f32).round()/scale;
            self.glyph_stats.runs += glyph.horizontal_runs;
            self.glyph_stats.rects += glyph.rects.len();
            for r in &glyph.rects {
                self.rect(
                    left + r.x as f32/scale,
                    top + r.y as f32/scale,
                    r.w as f32/scale,
                    r.h as f32/scale,
                    a(color, color[3] * r.alpha as f32 / 15.),
                );
            }
            x += m.advance_width/scale;
        }
    }
    fn center(&mut self, x: f32, base: f32, text: &str, size: f32, bold: bool, col: Col) {
        let w = self.text_width(text, size, bold);
        self.text(x - w / 2., base, text, size, bold, col)
    }
    /// Render a server-negotiated frame in native pixel geometry. No preview widgets.
    pub fn append_window_frame(&mut self,frame:ultra_compositor_core::decoration::Frame,focused:bool,maximized:bool,title:&str,w:u32,h:u32)->(u32,u32){
        if w==0||h==0{return (0,0);}
        let beginning=self.vertices.len() as u32;
        let sx=W/w as f32;let sy=H/h as f32;
        let rect=|r:ultra_compositor_core::Rect|(r.x() as f32*sx,r.y() as f32*sy,r.width() as f32*sx,r.height() as f32*sy);
        let (x,y,ww,hh)=rect(frame.outer);let (tx,ty,tw,th)=rect(frame.titlebar);
        let b=frame.border as f32;
        let edge=if focused{c(0x658e9d)}else{c(0x3a4654)};
        // Only paint frame edges, never the client body.
        self.rect(x,y,ww,b*sy,edge);self.rect(x,y+hh-b*sy,ww,b*sy,edge);
        self.rect(x,y,b*sx,hh,edge);self.rect(x+ww-b*sx,y,b*sx,hh,edge);
        // Opaque satin header, no sampling behind the window and no new rectangles
        // inside the client body. Same 36 physical pixels and same hit regions.
        self.gradient(tx,ty,tw,th,c(if focused{0x303b4a}else{0x252d38}),c(if focused{0x202a36}else{0x1b222c}));
        self.rect(tx,ty,tw,sy,c(if focused{0x4e6273}else{0x3a4654}));
        self.rect(tx,ty+th-sy,tw,sy,c(0x121923));
        let name_x=tx+12.*sx;let size=14.*sy;
        let available=frame.buttons[0].x() as f32*sx-name_x-8.*sx;
        let mut display=String::new();
        for ch in title.chars().take(60){
            display.push(ch);
            if self.text_width(&display,size,false)>available{display.pop();break;}
        }
        if !display.is_empty(){self.text(name_x,ty+23.*sy,&display,size,false,c(0xdce3ed));}
        for (i,r) in frame.buttons.into_iter().enumerate(){
            let (bx,by,bw,bh)=rect(r);
            let mx=bx+bw/2.;let my=by+bh/2.;
            // Keep Windows-like right-hand controls by position, but visually calm.
            let face=if !focused{[0x485462,0x485462,0x59434b][i]}else{[0x495c71,0x49685e,0x99515c][i]};
            self.round(bx+3.*sx,by+3.*sy,bw-6.*sx,bh-6.*sy,7.*sy,c(face));
            let fg=c(if i==2{0xffdde1}else{0xe0e7ee});
            if i==0{self.line([mx-5.*sx,my+4.*sy],[mx+5.*sx,my+4.*sy],1.6*sy,fg);}
            else if i==1{
                let off=if maximized{2.*sx}else{0.};
                let (a,b)=(mx-5.*sx,my-4.*sy);
                self.path(&[[a+off,b],[a+10.*sx+off,b],[a+10.*sx+off,b+9.*sy],[a+off,b+9.*sy],[a+off,b]],1.35*sy,fg);
                if maximized{self.path(&[[a,b+2.*sy],[a,b+11.*sy],[a+8.*sx,b+11.*sy]],1.35*sy,fg);}
            }else{
                self.line([mx-4.*sx,my-4.*sy],[mx+4.*sx,my+4.*sy],1.6*sy,fg);
                self.line([mx+4.*sx,my-4.*sy],[mx-4.*sx,my+4.*sy],1.6*sy,fg);
            }
        }
        (beginning,self.vertices.len() as u32-beginning)
    }
    fn card(&mut self, x: f32, y: f32, w: f32, h: f32) {
        for i in (1..=8).rev() {
            let d = i as f32 * 2.;
            self.round(
                x - d,
                y - d + 8.,
                w + d * 2.,
                h + d * 2.,
                16. + d,
                a(c(0), 0.024),
            );
        }
        self.glass_round(
            x,
            y,
            w,
            h,
            15.,
            c(if self.glass { 0x35424e } else { 0x2a2f37 }),
        );
        self.glass_round(
            x + 1.,
            y + 1.,
            w - 2.,
            h - 2.,
            14.,
            c(if self.glass { 0x121820 } else { 0x14171c }),
        );
    }
    fn folder(&mut self, x: f32, y: f32, col: Col) {
        self.glass_round(x, y, 25., 11., 4., col);
        self.glass_round(x, y + 7., 48., 33., 5., col);
        self.round(x + 2., y + 11., 44., 27., 4., a(c(0xffffff), 0.10));
        self.rect(x + 5., y + 11., 36., 1., a(c(0xffffff), 0.24));
    }
    fn nav_icon(&mut self, x: f32, y: f32, kind: usize, col: Col) {
        match kind {
            0 => {
                self.path(&[[x, y + 7.], [x + 7.5, y], [x + 15., y + 7.]], 1.6, col);
                self.path(
                    &[
                        [x + 2., y + 6.],
                        [x + 2., y + 15.],
                        [x + 6., y + 15.],
                        [x + 6., y + 10.],
                        [x + 10., y + 10.],
                        [x + 10., y + 15.],
                        [x + 13., y + 15.],
                        [x + 13., y + 6.],
                    ],
                    1.6,
                    col,
                )
            }
            1 => {
                self.path(
                    &[
                        [x + 2., y + 1.],
                        [x + 10., y + 1.],
                        [x + 14., y + 5.],
                        [x + 14., y + 15.],
                        [x + 2., y + 15.],
                        [x + 2., y + 1.],
                    ],
                    1.5,
                    col,
                );
                for yy in [7., 11.] {
                    self.line([x + 5., y + yy], [x + 11., y + yy], 1.2, col);
                }
            }
            2 => self.path(
                &[
                    [x + 1., y + 5.],
                    [x + 1., y + 2.],
                    [x + 6., y + 2.],
                    [x + 8., y + 5.],
                    [x + 15., y + 5.],
                    [x + 15., y + 14.],
                    [x + 1., y + 14.],
                    [x + 1., y + 5.],
                ],
                1.5,
                col,
            ),
            3 => {
                self.path(
                    &[
                        [x + 7.5, y + 1.],
                        [x + 7.5, y + 11.],
                        [x + 3., y + 7.],
                        [x + 7.5, y + 11.],
                        [x + 12., y + 7.],
                    ],
                    1.6,
                    col,
                );
                self.path(
                    &[
                        [x + 1., y + 11.],
                        [x + 1., y + 15.],
                        [x + 14., y + 15.],
                        [x + 14., y + 11.],
                    ],
                    1.5,
                    col,
                )
            }
            4 => {
                self.round(x, y + 4., 15., 10., 4., col);
                self.line([x + 3., y + 9.], [x + 7., y + 9.], 1.6, c(0x202329));
                self.line([x + 5., y + 7.], [x + 5., y + 11.], 1.6, c(0x202329));
                self.circle(x + 11., y + 8., 1., c(0x202329));
                self.circle(x + 13., y + 10., 1., c(0x202329));
            }
            _ => {}
        }
    }
    fn icon(&mut self, x: f32, y: f32, kind: u8, base: u32) {
        let fg = c([0x8cddd8,0xc3d4e6,0x93c5f2,0xddbde8,0xc1afe9,0x82d1ad,0xc3cedc][kind.min(6) as usize]);
        self.round(x, y, 43., 43., 11., c(0x343c48));
        self.round(x+1., y+1., 41., 41., 10., c(base));
        let cx = x + 21.5;
        let cy = y + 21.5;
        match kind {
            0 => {
                for i in 0..2 {
                    for j in 0..2 {
                        self.round(
                            x + 11. + i as f32 * 12.,
                            y + 11. + j as f32 * 12.,
                            8.,
                            8.,
                            2.,
                            fg,
                        )
                    }
                }
            }
            1 => {
                self.round(x + 8., y + 10., 27., 23., 5., c(0x111820));
                self.path(
                    &[[x + 12., y + 15.], [x + 18., y + 21.], [x + 12., y + 27.]],
                    2.,
                    c(0x74e0d4),
                );
                self.line([x + 21., y + 27.], [x + 30., y + 27.], 2., fg);
            }
            2 => {
                self.round(x + 8., y + 13., 13., 7., 3., fg);
                self.round(x + 8., y + 17., 27., 17., 4., fg);
                self.round(x + 10., y + 20., 23., 12., 3., c(0x517da3));
            }
            3 => {
                self.circle(cx, cy, 13., fg);
                self.circle(cx, cy, 10., c(base));
                self.tri(
                    [[cx + 7., cy - 8.], [cx + 1., cy + 2.], [cx - 7., cy + 9.]],
                    [fg, c(0xf3c6ae), c(0xef7358)],
                );
            }
            4 => {
                self.round(x + 12., y + 8., 20., 27., 3., fg);
                for yy in [16.,21.,26.] {
                    self.line([x + 16., y + yy], [x + 28., y + yy], 1.5, c(base));
                }
            }
            5 => {
                self.path(
                    &[
                        [x + 7., cy],
                        [x + 14., cy],
                        [x + 17., y + 11.],
                        [x + 23., y + 31.],
                        [x + 27., cy],
                        [x + 36., cy],
                    ],
                    2.,
                    fg,
                );
            }
            6 => {
                for i in 0..8 {
                    let t = i as f32 * PI / 4.;
                    self.line(
                        [cx + t.cos() * 9., cy + t.sin() * 9.],
                        [cx + t.cos() * 14., cy + t.sin() * 14.],
                        5.,
                        fg,
                    )
                }
                self.circle(cx, cy, 10., fg);
                self.circle(cx, cy, 5., c(base));
            }
            _ => {}
        }
    }
}
#[cfg(test)]
pub fn build(glass: bool) -> Scene {
    build_frame(glass, None)
}
pub fn build_frame(glass: bool, motion: Option<MotionFrame>) -> Scene {
    let mut s = Scene::new(glass);
    let white = c(0xe9eaed);
    let muted = c(0xa0a5ad);
    let dim = c(0x9aa2ad);
    let mint = c(0x75ddce);
    // Quiet, original wallpaper: broad diagonal graphite folds, not a photo.
    s.gradient(0., 0., W, H, c(0x191c21), c(0x090b0f));
    s.quad(
        [[0., 130.], [520., 0.], [1280., 430.], [1280., 720.]],
        [c(0x171e25), c(0x272c33), c(0x111820), c(0x0d1117)],
    );
    s.quad(
        [[0., 620.], [540., 140.], [1280., 400.], [1280., 720.]],
        [c(0x11151b), c(0x262b31), c(0x171a21), c(0x0e1117)],
    );
    s.line([0., 620.], [540., 140.], 1., a(c(0x45545a), 0.4));
    s.line([540., 140.], [1280., 400.], 1., a(c(0x596065), 0.25));
    if glass {
        // Abstract original environmental light. Broad layered polygons,
        // no texture, blur or sampling the desktop behind the windows.
        s.quad(
            [[0., 0.], [740., 0.], [1280., 280.], [0., 480.]],
            [c(0x152a3b), c(0x243c54), c(0x181b33), c(0x101d29)],
        );
        s.quad(
            [[0., 510.], [420., 170.], [1280., 410.], [1280., 720.]],
            [c(0x112b34), c(0x2d4b59), c(0x182439), c(0x111420)],
        );
        s.quad(
            [[0., 590.], [1140., 130.], [1280., 245.], [1280., 720.]],
            [
                a(c(0x8a68d7), 0.19),
                a(c(0x59c9cb), 0.12),
                a(c(0xb18af0), 0.21),
                a(c(0x405792), 0.09),
            ],
        );
        s.line([0., 590.], [1140., 130.], 1.2, a(c(0x8abdd2), 0.36));
        s.line([430., 170.], [1280., 410.], 1.2, a(c(0x61c6c4), 0.34));
    }
    // Global menu / workspaces, flat calm silhouette.
    if glass {
        s.glass_round(0., 0., W, 40., 0., c(0x192430));
    } else {
        s.rect(0., 0., W, 40., c(0x14161a));
    }
    s.rect(0., 39., W, 1., c(0x32363d));
    s.round(20., 9., 22., 22., 6., c(0x375b58));
    s.path(
        &[
            [35., 15.],
            [29., 15.],
            [26., 18.],
            [26., 23.],
            [30., 25.],
            [35., 25.],
            [35., 21.],
            [31., 21.],
        ],
        2.,
        mint,
    );
    s.text(52., 26., "Grafito", 16., true, white);
    s.text(128., 26., "Escritorio", 13., false, muted);
    s.text(204., 26., "Ventanas", 13., false, muted);
    s.round(427., 5., 340., 30., 9., c(0x1d2025));
    for i in 0..9 {
        let x = 436. + i as f32 * 36.;
        if i == 0 {
            s.round(x, 8., 31., 24., 7., c(0x304943));
        }
        s.center(
            x + 15.5,
            24.,
            &format!("{:02}", i + 1),
            11.,
            true,
            if i == 0 { mint } else { dim },
        );
    }
    s.round(994., 9., 77., 22., 6., c(0x252930));
    s.center(1032., 24., "VULKAN", 10., true, mint);
    s.text(1090., 26., "LAB", 12., true, muted);
    s.circle(1140., 20., 3., mint);
    s.text(1153., 26., "ULTRA", 13., true, white);
    // Library sample window, inspired by a desktop file manager.
    let (x, y, w, h) = (93., 89., 737., 465.);
    s.card(x, y, w, h);
    s.glass_round(
        x + 1.,
        y + 1.,
        w - 2.,
        49.,
        14.,
        c(if glass { 0x25313e } else { 0x25282d }),
    );
    s.rect(
        x + 1.,
        y + 36.,
        w - 2.,
        14.,
        c(if glass { 0x25313e } else { 0x25282d }),
    );
    s.rect(x + 1., y + 49., w - 2., 1., c(0x373a40));
    for (i, col) in [0xf27475, 0xeeb65f, 0x65c98a].into_iter().enumerate() {
        s.circle(x + 19. + i as f32 * 17., y + 24., 5.5, c(col));
    }
    s.round(x + 83., y + 12., 60., 25., 7., c(0x30343a));
    s.path(
        &[[x + 103., y + 18.], [x + 97., y + 24.], [x + 103., y + 30.]],
        1.8,
        white,
    );
    s.rect(x + 113., y + 16., 1., 16., c(0x454951));
    s.path(
        &[
            [x + 124., y + 18.],
            [x + 130., y + 24.],
            [x + 124., y + 30.],
        ],
        1.8,
        c(0x858b94),
    );
    s.text(x + 158., y + 29., "Biblioteca", 15., true, white);
    // View switcher with grid selected, list unselected; quiet monochrome tools.
    let gx = x + w - 248.;
    s.round(gx, y + 12., 76., 25., 7., c(0x30343a));
    s.round(gx + 2., y + 14., 35., 21., 5., c(0x46524f));
    for i in 0..2 {
        for j in 0..2 {
            s.round(
                gx + 11. + i as f32 * 8.,
                y + 19. + j as f32 * 8.,
                5.,
                5.,
                1.,
                mint,
            )
        }
    }
    for i in 0..3 {
        s.line(
            [gx + 46., y + 18. + i as f32 * 6.],
            [gx + 66., y + 18. + i as f32 * 6.],
            1.5,
            muted,
        )
    }
    s.round(x + w - 154., y + 12., 135., 25., 7., c(0x171a20));
    s.circle(x + w - 141., y + 23., 3.6, dim);
    s.line([x + w - 139., y + 26.], [x + w - 135., y + 30.], 1.5, dim);
    s.text(x + w - 129., y + 29., "Buscar", 12., false, dim);
    s.round(
        x + 1.,
        y + 50.,
        174.,
        h - 51.,
        13.,
        c(if glass { 0x202a35 } else { 0x202329 }),
    );
    s.rect(
        x + 1.,
        y + 50.,
        174.,
        h - 64.,
        c(if glass { 0x202a35 } else { 0x202329 }),
    );
    s.rect(x + 174., y + 50., 1., h - 51., c(0x34373d));
    s.text(x + 19., y + 77., "FAVORITOS", 10., true, dim);
    let nav = ["Inicio", "Documentos", "Proyectos", "Descargas", "Juegos"];
    for (i, name) in nav.iter().enumerate() {
        let yy = y + 93. + i as f32 * 40.;
        if i == 0 {
            s.round(x + 10., yy - 8., 153., 33., 7., c(0x31413f));
            s.round(x + 10., yy - 6., 3., 29., 1.5, mint);
        }
        s.nav_icon(x + 20., yy, i, if i == 0 { mint } else { muted });
        s.text(
            x + 47.,
            yy + 13.,
            name,
            13.,
            i == 0,
            if i == 0 { white } else { muted },
        );
    }
    s.text(x + 19., y + 336., "UBICACIONES", 10., true, dim);
    s.round(x + 20., y + 354., 15., 13., 3., c(0x6d7987));
    s.text(x + 47., y + 365., "ULTRA LinuX", 13., false, muted);
    let mx = x + 200.;
    s.text(mx, y + 91., "Inicio", 26., true, white);
    s.text(mx, y + 115., "Tus espacios, en orden.", 13., false, muted);
    s.text(mx + 362., y + 115., "4 bibliotecas", 11., false, dim);
    s.text(mx, y + 157., "Bibliotecas", 13., true, white);
    let tiles = [
        ("Documentos", "Archivos personales", 0x76b4e9),
        ("Proyectos", "Entorno de trabajo", 0xab91e6),
        ("Juegos", "Biblioteca local", 0x7bd3ba),
        ("Recursos", "Material y activos", 0xe5b979),
    ];
    for (i, (name, sub, col)) in tiles.iter().enumerate() {
        let xx = mx + (i % 2) as f32 * 244.;
        let yy = y + 174. + (i / 2) as f32 * 106.;
        s.glass_round(
            xx,
            yy,
            229.,
            94.,
            11.,
            c(if glass { 0x526371 } else { 0x363b44 }),
        );
        s.glass_round(
            xx + 1.,
            yy + 1.,
            227.,
            92.,
            10.,
            c(if glass { 0x263240 } else { 0x252a31 }),
        );
        s.folder(xx + 15., yy + 16., c(*col));
        s.text(xx + 77., yy + 37., name, 15., true, white);
        s.text(xx + 77., yy + 60., sub, 11., false, muted);
    }
    s.rect(mx, y + h - 38., w - 220., 1., c(0x30343b));
    s.text(
        mx,
        y + h - 18.,
        "Inicio  /  Bibliotecas  ·  Vista de diseño",
        11.,
        false,
        dim,
    );
    // Secondary card: honest status of the prototype, not invented telemetry.
    let panel_start = s.vertices.len();
    let (px, py, pw, ph) = (861., 89., 327., 354.);
    s.card(px, py, pw, ph);
    s.text(px + 20., py + 35., "Centro de control", 17., true, white);
    s.text(
        px + 20.,
        py + 57.,
        "Apariencia y sistema · LAB",
        12.,
        false,
        muted,
    );
    s.rect(px + 20., py + 72., pw - 40., 1., c(0x353940));
    let states = [
        ("Renderizador", "Vulkan", 0x75ddce),
        ("Presentación", "KMS por integrar", 0x8bbee8),
        (
            "Estilo",
            if glass {
                "Grafito cristal"
            } else {
                "Grafito oscuro"
            },
            0xb7a0e8,
        ),
    ];
    for (i, (k, v, accent)) in states.iter().enumerate() {
        let yy = py + 90. + i as f32 * 61.;
        s.round(px + 20., yy, 36., 36., 9., c(0x2b3038));
        s.circle(px + 38., yy + 18., 7., c(*accent));
        s.text(px + 68., yy + 13., k, 11., false, muted);
        s.text(px + 68., yy + 30., v, 14., true, white);
        if i < 2 {
            s.rect(px + 68., yy + 46., pw - 88., 1., c(0x30343a));
        }
    }
    s.text(px + 20., py + 293., "ACENTOS DEL TEMA", 11., true, dim);
    for (i, col) in [0x171a20, 0x75ddce, 0x8bbee8, 0xb7a0e8, 0xe5b979, 0xf27475]
        .into_iter()
        .enumerate()
    {
        let xx = px + 20. + i as f32 * 47.;
        s.round(xx, py + 307., 35., 27., 7., c(0x3a3e46));
        s.round(xx + 1., py + 308., 33., 25., 6., c(col));
        if i == 1 {
            s.path(
                &[
                    [xx + 12., py + 320.],
                    [xx + 16., py + 324.],
                    [xx + 24., py + 315.],
                ],
                1.7,
                c(0x172523),
            );
        }
    }
    if let Some(f) = motion {
        for v in &mut s.vertices[panel_start..] {
            v.pos[1] += f.panel_y / H * 2.;
            v.color[3] *= f.opacity;
        }
    }
    // Dock: compact, centered, native geometry, no fake running apps.
    let dx = 436.;
    let dy = 640.;
    let dw = 408.;
    let dh = 65.;
    for i in (1..=7).rev() {
        let z = i as f32 * 2.;
        s.round(
            dx - z,
            dy - z + 6.,
            dw + z * 2.,
            dh + z * 2.,
            19. + z,
            a(c(0), 0.025),
        );
    }
    s.glass_round(
        dx,
        dy,
        dw,
        dh,
        20.,
        c(if glass { 0x536a77 } else { 0x42474d }),
    );
    s.glass_round(
        dx + 1.,
        dy + 1.,
        dw - 2.,
        dh - 2.,
        19.,
        c(if glass { 0x243444 } else { 0x24282e }),
    );
    for (i, base) in (if glass {
        [
            0x268d84, 0x31566c, 0x3b8ad3, 0x665cb5, 0x9366c7, 0x248d7a, 0x68788d,
        ]
    } else {
        [
            0x3e7773, 0x34494e, 0x4675a2, 0x556b9e, 0x806eab, 0x377a73, 0x616772,
        ]
    })
    .into_iter()
    .enumerate()
    {
        let extra = if i == 0 {
            0.
        } else if i >= 5 {
            36.
        } else {
            18.
        };
        let lift = if i == 5 {
            motion.map_or(0., |f| f.dock_lift)
        } else {
            0.
        };
        s.icon(
            dx + 14. + i as f32 * 50. + extra,
            dy + 9. - lift,
            i as u8,
            base,
        );
    }
    s.rect(dx + 69., dy + 15., 1., 33., c(0x596068));
    s.rect(
        dx + 14. + 4. * 50. + 18. + 43. + 12.,
        dy + 15.,
        1.,
        33.,
        c(0x596068),
    );
    s.circle(dx + 14. + 2. * 50. + 18. + 21.5, dy + 58., 2., mint);
    if motion.is_some_and(|f| f.selected) {
        s.circle(dx + 14. + 5. * 50. + 36. + 21.5, dy + 58., 2., mint);
    }
    s
}
#[cfg(test)]
fn contrast(a: Col, b: Col) -> f32 {
    fn l(c: Col) -> f32 {
        let f = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    }
    let (a, b) = (l(a), l(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn glyph_merge_preserves_every_quantized_pixel_and_caches() {
        let mut s = Scene::new(false);
        for &(ch, size, bold) in &[
            ('A', 28., true),
            ('i', 15., false),
            ('á', 12., false),
            ('W', 36., true),
            (' ', 13., false),
        ] {
            let (m, b) = if bold {
                s.bold.rasterize(ch, size)
            } else {
                s.regular.rasterize(ch, size)
            };
            let (rects, runs) = glyph_rectangles(&b, m.width, m.height);
            assert!(rects.len() <= runs);
            let mut decoded = vec![0u8; b.len()];
            for r in rects {
                for y in r.y..r.y + r.h {
                    for x in r.x..r.x + r.w {
                        assert_eq!(decoded[y * m.width + x], 0);
                        decoded[y * m.width + x] = r.alpha;
                    }
                }
            }
            assert_eq!(decoded, b.iter().map(|v| v >> 4).collect::<Vec<_>>());
        }
        s.text(10., 40., "AAAA", 20., true, c(0xffffff));
        assert_eq!((s.glyph_stats.misses, s.glyph_stats.hits), (1, 3));
        assert!(s.glyph_stats.rects < s.glyph_stats.runs);
    }

    #[test]
    fn text_contrast() {
        for bg in [0x14161a, 0x191b20, 0x202329, 0x252a31] {
            assert!(contrast(c(0x9aa2ad), c(bg)) >= 4.5);
            assert!(contrast(c(0xe9eaed), c(bg)) >= 4.5);
        }
    }
    #[test]
    fn obsidian_readable_foregrounds() {
        for (fg,bg) in [(0xe0e7ee,0x252d37),(0xffbdc2,0x38242c),
            (0xdce3ed,0x191f27),(0xaeb7c3,0x10151d),
            (0x92a2b4,0x0d1118),(0x75ddce,0x24343e)] {
            assert!(contrast(c(fg), c(bg)) >= 4.5, "{fg:06x} on {bg:06x}");
        }
    }
    #[test]
    fn material_isolated() {
        let matte = build(false);
        let glass = build(true);
        assert!(matte.vertices.iter().all(|v| v.uv == [u16::MAX; 2]));
        assert!(glass.vertices.iter().any(|v| v.uv != [u16::MAX; 2]));
        assert!(glass.vertices.iter().any(|v| v.uv == [u16::MAX; 2]));
        assert_eq!(std::mem::size_of::<Vertex>(), 28);
    }
    #[test]
    fn scene_bounded() {
        let s = build(false);
        assert!(s.vertices.len() > 1000 && s.vertices.len() < 300_000);
        assert!(s
            .vertices
            .iter()
            .all(|v| v.pos.iter().all(|p| p.is_finite())
                && v.color
                    .iter()
                    .all(|p| p.is_finite() && *p >= 0. && *p <= 1.)));
    }
}

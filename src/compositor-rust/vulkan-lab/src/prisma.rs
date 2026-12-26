// SPDX-License-Identifier: GPL-2.0-only
//! Low-cost procedural Grafito Prisma identity. Triangles only; no texture,
//! blur, compute pass, timer, or external asset. Changes by shell event.
use super::*;
use crate::shell_state::Shell;
const PALETTE: [u32; 9] = [
    0x64d8cb, 0x91b2f2, 0xb8a0ef, 0xe4ad75, 0x72c6a3, 0x92a5b8, 0xd28db9, 0x79becf, 0x9cafd9,
];
fn mix(a: Col, b: Col, t: f32) -> Col {
    core::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
pub fn hue(state: &Shell) -> Col {
    c(PALETTE[state.active as usize])
}
fn center(state: &Shell) -> [f32; 2] {
    state
        .window()
        .filter(|w| w.shown)
        .map(|w| {
            let r = state.rect_for(w);
            [r.x as f32 + r.w as f32 * 0.5, r.y as f32 + r.h as f32 * 0.5]
        })
        .unwrap_or([850., 350.])
}
fn glow(s: &mut Scene, p: [f32; 2], rx: f32, ry: f32, col: Col, strength: f32) {
    for i in 0..48 {
        let a0 = i as f32 * 2. * PI / 48.;
        let a1 = (i + 1) as f32 * 2. * PI / 48.;
        let point = |a: f32| [p[0] + rx * a.cos(), p[1] + ry * a.sin()];
        s.tri(
            [p, point(a0), point(a1)],
            [a(col, strength), a(col, 0.), a(col, 0.)],
        );
    }
}
pub fn wallpaper(
    s: &mut Scene,
    state: &Shell,
    previous: Option<&Shell>,
    motion: Option<MotionFrame>,
) {
    let base = c(0x070a0e);
    let slate = c(0x151b25);
    s.gradient(0., 0., W, H, slate, base);
    if state.gaming {
        return;
    }
    let t = motion.map_or(1., |f| f.opacity);
    let current = hue(state);
    let old = previous.map_or(current, hue);
    let tint = mix(old, current, t);
    let p = center(state);
    let q = previous.map_or(p, center);
    let pos = [q[0] + (p[0] - q[0]) * t, q[1] + (p[1] - q[1]) * t];
    glow(s, [900., 350.], 550., 470., tint, 0.12);
    glow(s, pos, 620., 425., tint, 0.14);
    glow(s, [1110., 565.], 420., 305., c(0x8c79d9), 0.075);
    // Broad architectural planes and a quiet horizon.
    s.quad(
        [[0., 0.], [500., 0.], [1030., 720.], [0., 720.]],
        [c(0x121820), c(0x1a202b), c(0x0b1017), c(0x0c1016)],
    );
    s.quad(
        [[0., 505.], [770., 224.], [1280., 435.], [1280., 720.]],
        [
            a(c(0x05080d), 0.15),
            a(tint, 0.055),
            a(c(0x172133), 0.40),
            a(c(0x070a0e), 0.65),
        ],
    );
    s.line([0., 505.], [770., 224.], 0.85, a(tint, 0.15));
    s.line([770., 224.], [1280., 435.], 0.85, a(c(0xb7c4d4), 0.11));
    // Folded obsidian ribbon, not a flat icon; different per-face light.
    let cx = 858.;
    let cy = 352.;
    let outer = [
        [cx - 5., cy - 243.],
        [cx + 211., cy - 122.],
        [cx + 216., cy + 122.],
        [cx + 3., cy + 244.],
        [cx - 211., cy + 120.],
        [cx - 216., cy - 122.],
    ];
    let inner = [
        [cx - 45., cy - 146.],
        [cx + 118., cy - 108.],
        [cx + 136., cy + 78.],
        [cx + 34., cy + 147.],
        [cx - 126., cy + 71.],
        [cx - 133., cy - 72.],
    ];
    let face = [0x24444a, 0x1e3037, 0x131b29, 0x1a222e, 0x0e151f, 0x242e39];
    let shadow = [0x111820, 0x0d151c, 0x070c12, 0x0b1016, 0x10171f, 0x172029];
    for i in 0..6 {
        let j = (i + 1) % 6;
        let dark = mix(c(shadow[i]), tint, 0.03);
        let light = mix(
            c(face[i]),
            tint,
            if i == 0 || i == 5 { 0.22 } else { 0.085 },
        );
        // Offset rear layer suggests thickness and depth.
        let rear = |p: [f32; 2]| [p[0] + 16., p[1] + 20.];
        s.quad(
            [
                rear(outer[i]),
                rear(outer[j]),
                rear(inner[j]),
                rear(inner[i]),
            ],
            [dark, c(0x080d13), c(0x0b1118), dark],
        );
        s.tri(
            [outer[i], outer[j], inner[i]],
            [light, dark, mix(dark, light, 0.35)],
        );
        s.tri(
            [outer[j], inner[j], inner[i]],
            [dark, mix(dark, light, 0.55), mix(dark, light, 0.35)],
        );
        // Narrow iridescent bevel across the outer face.
        let lerp =
            |a: [f32; 2], b: [f32; 2], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        let bevel = if i == 0 || i == 5 { 0.065 } else { 0.026 };
        let edge = mix(tint, c(0xb8a8ee), if i == 2 || i == 3 { 0.5 } else { 0.08 });
        s.quad(
            [
                outer[i],
                outer[j],
                lerp(outer[j], inner[j], bevel),
                lerp(outer[i], inner[i], bevel),
            ],
            [a(edge, 0.36), a(edge, 0.53), a(edge, 0.), a(edge, 0.)],
        );
        s.line(
            outer[i],
            outer[j],
            1.15,
            a(tint, if i == 0 || i == 5 { 0.65 } else { 0.16 }),
        );
        s.line(inner[i], inner[j], 0.9, a(c(0xa9bcc9), 0.16));
        s.line(outer[i], inner[i], 0.75, a(tint, 0.14));
    }
    s.line(
        [cx - 5., cy - 243.],
        [cx - 45., cy - 146.],
        1.6,
        a(tint, 0.7),
    );
    // Technical but sparse: four alignment marks, not visual noise.
    for [x, y] in [[610., 112.], [1107., 112.], [610., 592.], [1107., 592.]] {
        s.line([x - 9., y], [x + 9., y], 0.75, a(tint, 0.24));
        s.line([x, y - 9.], [x, y + 9.], 0.75, a(tint, 0.24));
    }
}
pub fn icon_color(i: usize) -> u32 {
    [
        0x21484a, 0x243844, 0x284965, 0x39364f, 0x48395f, 0x214941, 0x3a424f,
    ][i]
}
pub fn brand(s: &mut Scene, tint: Col) {
    s.round(17., 8., 24., 24., 7., c(0x26343b));
    s.path(
        &[[29., 11.], [38., 20.], [29., 29.], [20., 20.], [29., 11.]],
        1.5,
        tint,
    );
    s.path(
        &[[24., 20.], [29., 15.], [34., 20.], [29., 25.]],
        1.,
        a(tint, 0.55),
    );
}
pub fn empty(s: &mut Scene, state: &Shell, accent: Col) {
    let tint = hue(state);
    s.text(84., 190., "GRAFITO / PRISMA", 12., true, tint);
    s.text(
        80.,
        309.,
        &format!("{:02}", state.active + 1),
        128.,
        true,
        c(0xe3e7ee),
    );
    s.rect(85., 330., 68., 2., accent);
    s.text(84., 375., "Espacio abierto", 30., true, c(0xe6ebf1));
    s.text(
        86.,
        405.,
        "Tu escritorio, a tu manera.",
        15.,
        false,
        c(0xa6b1be),
    );
    s.text(
        86.,
        439.,
        "SUPER + NÚMERO  ·  CAMBIAR ESPACIO",
        11.,
        true,
        c(0x8895a5),
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simple_bounded_geometry() {
        let mut st = Shell::default();
        st.prisma = true;
        let mut s = Scene::new(false);
        wallpaper(&mut s, &st, None, None);
        assert!(s.vertices.len() > 100 && s.vertices.len() < 2500);
        assert!(s
            .vertices
            .iter()
            .all(|v| v.pos.iter().all(|x| x.is_finite())));
        st.gaming = true;
        s.reset(false);
        wallpaper(&mut s, &st, None, None);
        assert_eq!(s.vertices.len(), 6);
    }
}

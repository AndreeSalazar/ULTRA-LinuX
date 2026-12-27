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
    if state.gaming {
        s.gradient(0.,0.,W,H,c(0x151b25),c(0x070a0e));
        return;
    }
    // Dusk over a sequence of overlapping ridges. The accents change only
    // with the workspace. All positions are in the shared 1280x720 space.
    let tint=mix(previous.map_or(hue(state),hue),hue(state),motion.map_or(1.,|f|f.opacity));
    s.quad([[0.,0.],[W,0.],[W,H],[0.,H]],
        [c(0x100e48),c(0xaa386b),c(0xff8071),c(0x813f88)]);
    glow(s,[1030.,340.],660.,350.,c(0xffab90),0.97);
    glow(s,[160.,200.],680.,490.,tint,0.29);
    // Cubic silhouettes. Each ribbon has a separate light-facing edge and
    // a dark foot. A fixed tessellation keeps the wallpaper under 2500 vertices.
    let layers=[
        ([245.,35.,520.,120.],0x9a9aef,0xffc7ae,0x5137a8,0xcd5389),
        ([155.,155.,720.,276.],0x8345d5,0xff689c,0x170855,0x8e137a),
        ([540.,580.,240.,327.],0x684af0,0xe096ff,0x160d57,0x4e28be),
        ([285.,308.,670.,413.],0x359ddd,0x9477ff,0x061740,0x131974),
        ([668.,586.,562.,340.],0x116bc5,0x53c2fa,0x0b1435,0x122287),
        ([421.,461.,820.,502.],0x21639f,0x285fe3,0x070e25,0x0f1249),
    ];
    for (idx,(ys,lt,rt,lb,rb)) in layers.into_iter().enumerate() {
        let point=|i:usize| {
            let t=i as f32/30.;
            let u=1.-t;
            let y=u*u*u*ys[0]+3.*u*u*t*ys[1]+3.*u*t*t*ys[2]+t*t*t*ys[3];
            let foot=y+(H-y)*(if idx<4 {0.59} else {1.});
            let edge=mix(c(lt),c(rt),t);
            let edge=mix(edge,tint,if idx==4{0.20}else{0.035});
            (t*W,y,foot,edge,mix(c(lb),c(rb),t))
        };
        let mut p=point(0);
        for i in 1..=30 {
            let q=point(i);
            s.quad([[p.0,p.1-1.2],[q.0,q.1-1.2],[q.0,q.1],[p.0,p.1]],
                [a(p.3,0.),a(q.3,0.),q.3,p.3]);
            s.quad([[p.0,p.1],[q.0,q.1],[q.0,q.2],[p.0,p.2]],[p.3,q.3,q.4,p.4]);
            p=q;
        }
    }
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

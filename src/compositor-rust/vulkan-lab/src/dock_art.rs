// SPDX-License-Identifier: GPL-2.0-only
//! Original dock artwork. The small rounded shapes use four segments per
//! corner and a coverage fringe. No texture lookups, timers or icon I/O.
use super::*;

fn enamel(s: &mut Scene, x: f32, y: f32, w: f32, h: f32, r: f32, hi: Col, lo: Col) {
    let mid = [x + w * 0.5, y + h * 0.5];
    let r = r.min(w * 0.5).min(h * 0.5);
    const ARC: [[f32; 2]; 5] = [
        [0., -1.],
        [0.382683, -0.923880],
        [0.707107, -0.707107],
        [0.923880, -0.382683],
        [1., 0.],
    ];
    let corner = |i: usize| {
        let [u, v] = ARC[i % 5];
        let (cx, cy, dx, dy) = match i / 5 {
            0 => (x + w - r, y + r, u, v),
            1 => (x + w - r, y + h - r, -v, u),
            2 => (x + r, y + h - r, -u, -v),
            _ => (x + r, y + r, v, -u),
        };
        let p = [cx + r * dx, cy + r * dy];
        let edge = [p[0] + 0.68 * dx, p[1] + 0.68 * dy];
        let t = ((p[1] - y) / h).clamp(0., 1.);
        (
            p,
            edge,
            core::array::from_fn::<_, 4, _>(|k| hi[k] + (lo[k] - hi[k]) * t),
        )
    };
    let center = core::array::from_fn(|k| (hi[k] + lo[k]) * 0.5);
    let mut last = corner(19);
    for i in 0..20 {
        let next = corner(i);
        let (p, e, t) = last;
        let (q, f, b) = next;
        if p != q {
            s.tri([mid, p, q], [center, t, b]);
            s.quad([p, q, f, e], [t, b, a(b, 0.), a(t, 0.)]);
        }
        last = next;
    }
}

fn disc(s: &mut Scene, x: f32, y: f32, r: f32, col: Col) {
    enamel(s, x - r, y - r, 2. * r, 2. * r, r, col, col)
}

pub(super) fn icon(s: &mut Scene, x: f32, y: f32, i: usize, satin: bool, hot: bool) {
    let (hi, lo) = [
        (0x585e89, 0x25243d),
        (0x41485c, 0x111420),
        (0x66d6ff, 0x1676df),
        (0x5ad6fc, 0x1646ae),
        (0xffd667, 0xf48025),
        (0x364450, 0x0b1523),
        (0xdadfea, 0x7787a0),
        (0xbb8bff, 0x6733d9),
    ][i];
    let (cx, cy) = (x + 21.5, y + 21.5);
    let white = c(0xffffff);
    if satin {
        enamel(
            s,
            x + 1.,
            y + 3.,
            41.,
            41.,
            11.,
            a(c(0), 0.16),
            a(c(0), 0.36),
        );
    }
    enamel(
        s,
        x + 1.,
        y + 1.,
        41.,
        41.,
        11.,
        a(white, if hot { 0.95 } else { 0.65 }),
        a(white, 0.1),
    );
    enamel(s, x + 1.8, y + 1.8, 39.4, 39.4, 10.2, c(hi), c(lo));
    match i {
        0 => {
            for (n, tone) in [0xff7979, 0xffcd66, 0x5ae3cb, 0x77aaff]
                .into_iter()
                .enumerate()
            {
                let (dx, dy) = ((n % 2) as f32 * 13., (n / 2) as f32 * 13.);
                enamel(
                    s,
                    x + 10. + dx,
                    y + 10. + dy,
                    10.,
                    10.,
                    3.,
                    c(tone),
                    c(tone),
                );
            }
        }
        1 => {
            s.path(
                &[[x + 10., y + 14.], [x + 18., cy], [x + 10., y + 29.]],
                2.6,
                white,
            );
            s.rect(x + 21., y + 27., 11., 2.6, c(0x64f5bf));
        }
        2 => {
            enamel(s, x + 6., y + 10., 14., 9., 2.5, c(0xe8faff), c(0xa9dcff));
            enamel(s, x + 6., y + 13., 31., 19., 3., c(0xe0f5ff), c(0x9cdcff));
            s.rect(x + 8., y + 16., 27., 5., c(0x2788cb));
            enamel(s, x + 6., y + 17., 31., 16., 3., c(0x9cedeF), c(0x4bb8fa));
        }
        3 => {
            // Earth over the Atlantic. Fan triangles share an interior anchor
            // per land mass and stay inside the ocean's illuminated rim.
            disc(s, cx, cy, 16., c(0xbbeaff));
            enamel(s, cx-15., cy-15., 30., 30., 15., c(0x0db4fa), c(0x0739a8));
            let mut land = |center: (f32,f32), edge: &[(f32,f32)], tint: Col| {
                let point = |(a,b)| [cx+a,cy+b];
                for j in 0..edge.len() {
                    s.tri([point(center),point(edge[j]),point(edge[(j+1)%edge.len()])],
                        [tint,c(0x7bdf92),c(0x92e893)]);
                }
            };
            land((-9.,-6.), &[(-14.,-3.),(-12.,-8.),(-7.,-12.),(-5.,-9.),(-2.,-9.),
                (-3.,-6.),(-7.,-4.),(-9.,0.),(-6.,2.),(-11.,0.)],c(0xc4ed72));
            land((-5.,5.), &[(-8.,1.),(-5.,1.),(0.,4.),(-2.,7.),(-6.,12.),
                (-6.,8.),(-9.,5.)],c(0x44bf75));
            land((8.,1.), &[(2.,-2.),(6.,-5.),(13.,-2.),(11.,1.),(12.,3.),
                (7.,11.),(6.,9.),(6.,4.),(2.,3.)],c(0xffde80));
            land((8.,-8.), &[(3.,-6.),(6.,-12.),(10.,-10.),(13.,-5.),(9.,-6.),
                (6.,-7.)],c(0xb5ed80));
            s.tri([[cx-4.,cy-13.],[cx+2.,cy-14.],[cx-2.,cy-9.]], [white;3]);
            s.line([cx-2.,cy+11.],[cx+3.,cy+10.],1.,a(white,0.7));
        }
        4 => {
            enamel(s, x + 10., y + 7., 23., 29., 3., white, c(0xfff4e1));
            for n in 0..4 {
                s.rect(
                    x + 13.,
                    y + 13. + 4. * n as f32,
                    if n == 3 { 8. } else { 16. },
                    1.4,
                    c(0x969bb6),
                );
            }
            s.line([x + 19., y + 31.], [x + 33., y + 15.], 4.2, c(0x314c86));
            s.line([x + 20., y + 30.], [x + 32., y + 16.], 1.4, c(0x769ffc));
        }
        5 => {
            for n in 0..4 {
                let d = 10. + n as f32 * 7.5;
                s.rect(x + d, y + 9., 0.75, 25., a(white, 0.14));
                s.rect(x + 9., y + d, 25., 0.75, a(white, 0.14));
            }
            s.path(
                &[
                    [x + 6., cy],
                    [x + 12., cy],
                    [x + 16., y + 14.],
                    [x + 21., y + 31.],
                    [x + 26., y + 10.],
                    [x + 29., cy],
                    [x + 37., cy],
                ],
                2.3,
                c(0x70f5ae),
            );
        }
        6 => {
            disc(s, cx, cy, 15., c(0x414d61));
            for n in 0..12 {
                let t = n as f32 * PI / 6.;
                let p = |r: f32| [cx + t.cos() * r, cy + t.sin() * r];
                s.line(p(9.), p(13.), 3., c(0xe9efff));
            }
            disc(s, cx, cy, 10., c(0xe5eaf6));
            disc(s, cx, cy, 6.4, c(0x485469));
            disc(s, cx, cy, 4.6, c(0xa9bbcd));
        }
        _ => {
            let ink = c(0x5939b7);
            for d in [0., 16.] {
                enamel(s, x + 6. + d, y + 13., 15., 18., 7.5, white, c(0xe5ddff));
            }
            s.rect(x + 13., y + 13., 17., 13., white);
            s.rect(x + 10., y + 19., 9., 2.6, ink);
            s.rect(x + 13.2, y + 15.8, 2.6, 9., ink);
            disc(s, x + 27., y + 22., 2., ink);
            disc(s, x + 31., y + 18., 2., c(0xff518b));
        }
    }
}

pub(super) fn mark(s:&mut Scene,x:f32,y:f32,w:f32,ink:Col) {
    enamel(s,x-w/2.,y-1.6,w,3.2,1.6,ink,ink);
}

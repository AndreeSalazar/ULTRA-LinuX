// SPDX-License-Identifier: GPL-2.0-only
//! Private RGBA atlas geometry and exact premultiplied BGRA conversion.
//! No client pointers, allocations, IO or unsafe operations in this module.
use crate::Rect;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub src_x: usize,
    pub src_y: usize,
    pub dst_x: usize,
    pub dst_y: usize,
    pub width: usize,
    pub height: usize,
}
pub fn clip_span(
    w: usize,
    h: usize,
    aw: usize,
    ah: usize,
    clip: Rect,
    offset: (i32, i32),
) -> Option<Span> {
    let (w, h, aw, ah) = (
        i64::try_from(w).ok()?,
        i64::try_from(h).ok()?,
        i64::try_from(aw).ok()?,
        i64::try_from(ah).ok()?,
    );
    let (x, y) = (i64::from(offset.0), i64::from(offset.1));
    let l = x.max(i64::from(clip.x())).max(0);
    let t = y.max(i64::from(clip.y())).max(0);
    let r = x
        .checked_add(w)?
        .min(i64::from(clip.x()) + i64::from(clip.width()))
        .min(aw);
    let b = y
        .checked_add(h)?
        .min(i64::from(clip.y()) + i64::from(clip.height()))
        .min(ah);
    if r <= l || b <= t {
        return None;
    }
    Some(Span {
        src_x: usize::try_from(l - x).ok()?,
        src_y: usize::try_from(t - y).ok()?,
        dst_x: usize::try_from(l).ok()?,
        dst_y: usize::try_from(t).ok()?,
        width: usize::try_from(r - l).ok()?,
        height: usize::try_from(b - t).ok()?,
    })
}
pub fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x().min(b.x());
    let y = a.y().min(b.y());
    let r = (a.x() + a.width()).max(b.x() + b.width());
    let bottom = (a.y() + a.height()).max(b.y() + b.height());
    Rect::new(x, y, r - x, bottom - y).expect("union of valid rectangles")
}
pub fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x = a.x().max(b.x());
    let y = a.y().max(b.y());
    let r = (a.x() + a.width()).min(b.x() + b.width());
    let bottom = (a.y() + a.height()).min(b.y() + b.height());
    Rect::new(x, y, r.checked_sub(x)?, bottom.checked_sub(y)?).ok()
}
pub fn blend_row(dst: &mut [u8], src: &[u8], alpha: bool) -> bool {
    if dst.len() != src.len() || src.len() % 4 != 0 {
        return false;
    }
    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        let a = if alpha { s[3] } else { 255 };
        if a == 255 {
            d.copy_from_slice(&[s[2], s[1], s[0], 255]);
        } else if a != 0 {
            let inv = 255 - u32::from(a);
            for (k, v) in [s[2], s[1], s[0]].into_iter().enumerate() {
                d[k] = (u32::from(v.min(a)) + u32::from(d[k]) * inv / 255).min(255) as u8;
            }
            d[3] = (u32::from(a) + u32::from(d[3]) * inv / 255).min(255) as u8;
        }
    }
    true
}
/// If GPU skipped any generation (hidden window, deferred redraw), full upload.
/// The first texture generation must always be initialized in full.
pub fn upload_rect(
    atlas: Rect,
    previous: Option<u64>,
    generation: u64,
    damage: Option<(u64, Rect)>,
) -> Rect {
    match (previous, damage) {
        (Some(old), Some((base, rect)))
            if old == base && generation > old && atlas.contains(rect) =>
        {
            rect
        }
        _ => atlas,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn reference(dst: &mut [u8], src: &[u8], alpha: bool) {
        for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
            let a = if alpha { s[3] } else { 255 };
            let inv = 255 - u32::from(a);
            for (k, v) in [s[2], s[1], s[0]].into_iter().enumerate() {
                d[k] = (u32::from(v.min(a)) + u32::from(d[k]) * inv / 255).min(255) as u8;
            }
            d[3] = (u32::from(a) + u32::from(d[3]) * inv / 255).min(255) as u8;
        }
    }
    #[test]
    fn alpha_and_opaque_exact() {
        for a in 0..=255u8 {
            for alpha in [false, true] {
                let src = [3, 200, 249, a, 250, 9, 17, 255];
                let mut actual = [123, 40, 31, 200, 8, 9, 12, 40];
                let mut expected = actual;
                reference(&mut expected, &src, alpha);
                assert!(blend_row(&mut actual, &src, alpha));
                assert_eq!(actual, expected);
            }
        }
        assert!(!blend_row(&mut [0; 3], &[0; 3], false));
    }
    #[test]
    fn clipping_negative_edges_and_empty() {
        let clip = Rect::new(0, 0, 100, 100).unwrap();
        assert_eq!(
            clip_span(80, 80, 100, 100, clip, (-20, -10)),
            Some(Span {
                src_x: 20,
                src_y: 10,
                dst_x: 0,
                dst_y: 0,
                width: 60,
                height: 70
            })
        );
        assert_eq!(
            clip_span(80, 80, 100, 100, clip, (90, 95)),
            Some(Span {
                src_x: 0,
                src_y: 0,
                dst_x: 90,
                dst_y: 95,
                width: 10,
                height: 5
            })
        );
        assert_eq!(
            clip_span(80, 80, 100, 100, clip, (i32::MAX, i32::MIN)),
            None
        );
    }
    #[test]
    fn region_includes_old_and_new_geometry_and_clips() {
        let old = Rect::new(3, 2, 5, 6).unwrap();
        let new = Rect::new(7, 7, 3, 4).unwrap();
        let r = union(old, new);
        assert!(r.contains(old) && r.contains(new));
        assert_eq!(
            intersect(r, Rect::new(0, 0, 8, 8).unwrap()),
            Rect::new(3, 2, 5, 6).ok()
        );
    }
    #[test]
    fn partial_only_if_predecessor_and_bounds_match() {
        let atlas = Rect::new(0, 0, 1920, 1080).unwrap();
        let rect = Rect::new(50, 100, 300, 250).unwrap();
        assert_eq!(upload_rect(atlas, Some(5), 6, Some((5, rect))), rect);
        assert_eq!(upload_rect(atlas, Some(4), 6, Some((5, rect))), atlas);
        assert_eq!(upload_rect(atlas, None, 6, Some((5, rect))), atlas);
        assert_eq!(
            upload_rect(
                atlas,
                Some(5),
                6,
                Some((5, Rect::new(1910, 0, 20, 20).unwrap()))
            ),
            atlas
        );
    }
}

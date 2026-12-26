// SPDX-License-Identifier: GPL-2.0-only
//! Deterministic grid allocation; no allocation or OS dependencies.
use crate::{Error, Rect};
pub const MIN_W: u32 = 480;
pub const MIN_H: u32 = 280;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    area: Rect,
    gap: u32,
    cols: usize,
    rows: usize,
    visible: usize,
    total: usize,
}
impl Grid {
    pub fn plan(area: Rect, count: usize, gap: u32) -> Result<Self, Error> {
        if count > crate::MAX_WINDOWS {
            return Err(Error::Capacity);
        }
        if count == 0 {
            return Ok(Self {
                area,
                gap,
                cols: 0,
                rows: 0,
                visible: 0,
                total: 0,
            });
        }
        let area = area.inset(gap)?;
        let cols = ((u64::from(area.width()) + u64::from(gap))
            / (u64::from(MIN_W) + u64::from(gap)))
        .max(1) as usize;
        let rows = ((u64::from(area.height()) + u64::from(gap))
            / (u64::from(MIN_H) + u64::from(gap)))
        .max(1) as usize;
        let visible = count.min(cols.saturating_mul(rows));
        let mut best = None;
        for c in 1..=cols.min(visible) {
            let r = visible.div_ceil(c);
            if r > rows {
                continue;
            }
            // Aim for approximately 1.6:1 cells; compare normalized rational
            // score without floating point or architecture-specific code.
            let aw = u64::from(area.width()) * r as u64 * 10;
            let ah = u64::from(area.height()) * c as u64 * 16;
            let score = aw.abs_diff(ah) * 1024 / ah.max(1);
            let key = (score, c * r - visible, c);
            if best.is_none_or(|(k, _, _)| key < k) {
                best = Some((key, c, r));
            }
        }
        let (_, cols, rows) = best.ok_or(Error::Geometry)?;
        Ok(Self {
            area,
            gap,
            cols,
            rows,
            visible,
            total: count,
        })
    }
    pub fn visible(self) -> usize {
        self.visible
    }
    pub fn overflow(self) -> usize {
        self.total - self.visible
    }
    pub fn rect(self, index: usize) -> Result<Rect, Error> {
        if index >= self.visible {
            return Err(Error::Geometry);
        }
        let row = index / self.cols;
        let col = index % self.cols;
        let in_row = (self.visible - row * self.cols).min(self.cols);
        let (offx, w) = axis(self.area.width(), self.gap, in_row, col)?;
        let (offy, h) = axis(self.area.height(), self.gap, self.rows, row)?;
        Rect::new(self.area.x() + offx, self.area.y() + offy, w, h)
    }
}
fn axis(span: u32, gap: u32, n: usize, i: usize) -> Result<(u32, u32), Error> {
    if n == 0 || i >= n {
        return Err(Error::Geometry);
    }
    let n = n as u32;
    let i = i as u32;
    let usable = span
        .checked_sub(gap.checked_mul(n - 1).ok_or(Error::Geometry)?)
        .ok_or(Error::Geometry)?;
    let a = (u64::from(usable) * u64::from(i) / u64::from(n)) as u32;
    let b = (u64::from(usable) * u64::from(i + 1) / u64::from(n)) as u32;
    Ok((a + gap * i, b - a))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crowded_workspace_caps_tiles() {
        let area = Rect::new(0, 40, 1280, 600).unwrap();
        let g = Grid::plan(area, 16, 5).unwrap();
        assert_eq!(g.visible(), 4);
        assert_eq!(g.overflow(), 12);
        for i in 0..g.visible() {
            let r = g.rect(i).unwrap();
            assert!(area.contains(r));
            assert!(r.width() >= MIN_W && r.height() >= MIN_H);
            for j in 0..i {
                assert!(!r.overlaps(g.rect(j).unwrap()));
            }
        }
    }
    #[test]
    fn adapts_to_resized_and_portrait() {
        for (w, h) in [(720, 1280), (1920, 1080), (3840, 2160), (320, 200)] {
            let a = Rect::new(0, 0, w, h).unwrap();
            let g = Grid::plan(a, 256, 5).unwrap();
            assert!(g.visible() > 0);
            for i in 0..g.visible() {
                assert!(a.contains(g.rect(i).unwrap()));
            }
            assert_eq!(g.overflow() + g.visible(), 256);
        }
    }
}

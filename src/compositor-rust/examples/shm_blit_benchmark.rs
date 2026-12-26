// SPDX-License-Identifier: GPL-2.0-only
//! Deterministic CPU-only comparison of the old pixel loop and clipped row path.
//! Not a compositor benchmark or physical Vulkan/DRM result.
use std::{hint::black_box, time::Instant};
use ultra_compositor_core::{
    shm_blit::{blend_row, clip_span},
    Rect,
};
const W: usize = 1920;
const H: usize = 1080;
fn old(dst: &mut [u8], src: &[u8], clip: Rect, alpha: bool) {
    for y in 0..H {
        if y < clip.y() as usize || y >= (clip.y() + clip.height()) as usize {
            continue;
        }
        let row = &src[y * W * 4..(y + 1) * W * 4];
        for (x, s) in row.chunks_exact(4).enumerate() {
            if x < clip.x() as usize || x >= (clip.x() + clip.width()) as usize {
                continue;
            }
            let a = if alpha { s[3] } else { 255 };
            let inv = 255 - u32::from(a);
            let d = &mut dst[(y * W + x) * 4..(y * W + x) * 4 + 4];
            for (k, v) in [s[2], s[1], s[0]].into_iter().enumerate() {
                d[k] = (u32::from(v.min(a)) + u32::from(d[k]) * inv / 255).min(255) as u8;
            }
            d[3] = (u32::from(a) + u32::from(d[3]) * inv / 255).min(255) as u8;
        }
    }
}
fn new(dst: &mut [u8], src: &[u8], clip: Rect, alpha: bool) {
    let span = clip_span(W, H, W, H, clip, (0, 0)).unwrap();
    for y in 0..span.height {
        let s = ((span.src_y + y) * W + span.src_x) * 4;
        let d = ((span.dst_y + y) * W + span.dst_x) * 4;
        assert!(blend_row(
            &mut dst[d..d + span.width * 4],
            &src[s..s + span.width * 4],
            alpha
        ));
    }
}
fn main() {
    let source: Vec<u8> = (0..W * H * 4)
        .map(|i| ((i.wrapping_mul(73) ^ i.rotate_left(7)) & 255) as u8)
        .collect();
    for (name, rect, alpha) in [
        (
            "opaque_full",
            Rect::new(0, 0, W as u32, H as u32).unwrap(),
            false,
        ),
        (
            "opaque_clipped",
            Rect::new(120, 80, 400, 250).unwrap(),
            false,
        ),
        ("alpha_clipped", Rect::new(120, 80, 400, 250).unwrap(), true),
    ] {
        let mut a = vec![19; source.len()];
        let mut b = a.clone();
        old(&mut a, &source, rect, alpha);
        new(&mut b, &source, rect, alpha);
        assert_eq!(a, b);
        let mut samples_old = Vec::new();
        let mut samples_new = Vec::new();
        for _ in 0..7 {
            a.fill(19);
            let start = Instant::now();
            old(
                black_box(&mut a),
                black_box(&source),
                black_box(rect),
                black_box(alpha),
            );
            samples_old.push(start.elapsed().as_micros());
            b.fill(19);
            let start = Instant::now();
            new(
                black_box(&mut b),
                black_box(&source),
                black_box(rect),
                black_box(alpha),
            );
            samples_new.push(start.elapsed().as_micros());
            assert_eq!(a, b);
            black_box(&b);
        }
        samples_old.sort_unstable();
        samples_new.sort_unstable();
        println!("GRAFITO_SHM_CPU_BENCH case={name} exact=true old_p50_us={} new_p50_us={} iterations=7 scope=windows_synthetic",samples_old[3],samples_new[3]);
    }
}

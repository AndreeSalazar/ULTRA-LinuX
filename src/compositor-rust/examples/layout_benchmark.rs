// SPDX-License-Identifier: GPL-2.0-only
//! Compare retained scratch to the allocator-compatible path and cached geometry.
use std::{hint::black_box, time::Instant};
use ultra_compositor_core::{
    input::{InputEvent, InputRouter},
    Desktop, LayoutBuffer, Rect, Workspace,
};
fn measure(d: &Desktop, r: Rect, events: &[InputEvent], mode: usize) -> (u128, u64) {
    let mut layout = LayoutBuffer::default();
    d.layout_into(r, &mut layout).unwrap();
    let mut router = InputRouter::default();
    let mut checksum = 0u64;
    let started = Instant::now();
    for &event in events {
        let event = black_box(event);
        let result = match mode {
            0 => router.route(event, d, r),
            1 => router.route_into(event, d, r, &mut layout),
            _ => router.route_cached(event, black_box(layout.as_slice()), d.focused(), r),
        }
        .unwrap();
        checksum = checksum.wrapping_add(result.target.unwrap_or(0));
    }
    (started.elapsed().as_nanos(), black_box(checksum))
}
fn main() {
    let mut d = Desktop::default();
    let r = Rect::new(0, 0, 1920, 1080).unwrap();
    for id in 1..=8 {
        d.map(id, Workspace::new(1).unwrap()).unwrap()
    }
    let events: Vec<_> = (0..500_000)
        .map(|n| InputEvent::Move {
            x: n * 37 % 1920,
            y: n * 53 % 1080,
        })
        .collect();
    let mut totals = [Vec::new(), Vec::new(), Vec::new()];
    println!(
        "desktop_bytes={} layout_bytes={} input_bytes={}",
        std::mem::size_of::<Desktop>(),
        std::mem::size_of::<LayoutBuffer>(),
        std::mem::size_of::<InputRouter>()
    );
    for round in 0..7 {
        let mut results = [(0, 0); 3];
        for offset in 0..3 {
            let m = (round + offset) % 3;
            results[m] = measure(&d, r, &events, m)
        }
        assert_eq!(results[0].1, results[1].1);
        assert_eq!(results[1].1, results[2].1);
        for m in 0..3 {
            totals[m].push(results[m].0)
        }
        println!(
            "run={} alloc_ns={} fixed_ns={} cached_ns={} checksum={}",
            round + 1,
            results[0].0,
            results[1].0,
            results[2].0,
            results[0].1
        );
    }
    for v in &mut totals {
        v.sort_unstable()
    }
    println!(
        "events={} median_alloc_ns={} median_fixed_ns={} median_cached_ns={}",
        events.len(),
        totals[0][3],
        totals[1][3],
        totals[2][3]
    );
}

// SPDX-License-Identifier: GPL-2.0-only
use std::{hint::black_box, time::Instant};
use ultra_compositor_core::{
    input::{InputEvent, InputRouter},
    Desktop, Rect, Workspace,
};
fn run(d: &Desktop, r: Rect, events: &[InputEvent], cached: bool) -> (u128, u64) {
    let layout = d.placements(r).unwrap();
    let mut input = InputRouter::default();
    let started = Instant::now();
    let mut checksum = 0u64;
    for &e in events {
        let event = black_box(e);
        let result = if cached {
            input.route_cached(event, black_box(&layout), d.focused(), r)
        } else {
            input.route(event, d, r)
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
        d.map(id, Workspace::new(1).unwrap()).unwrap();
    }
    let events: Vec<_> = (0..500_000)
        .map(|n| InputEvent::Move {
            x: n * 37 % 1920,
            y: n * 53 % 1080,
        })
        .collect();
    let mut before = Vec::new();
    let mut after = Vec::new();
    for round in 0..7 {
        let (a, b) = if round % 2 == 0 {
            (run(&d, r, &events, false), run(&d, r, &events, true))
        } else {
            let b = run(&d, r, &events, true);
            (run(&d, r, &events, false), b)
        };
        assert_eq!(a.1, b.1);
        println!(
            "run={} baseline_ns={} cached_ns={} checksum={}",
            round + 1,
            a.0,
            b.0,
            a.1
        );
        before.push(a.0);
        after.push(b.0);
    }
    before.sort_unstable();
    after.sort_unstable();
    println!(
        "events={} median_before_ns={} median_after_ns={}",
        events.len(),
        before[3],
        after[3]
    );
}

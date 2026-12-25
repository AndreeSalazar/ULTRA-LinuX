// SPDX-License-Identifier: GPL-2.0-only
use ultra_compositor_core::{Desktop, LayoutBuffer, Rect, Workspace};
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.as_slice() != ["--demo"] {
        eprintln!("ULTRA compositor policy lab: --demo (no graphics backend)");
        std::process::exit(2);
    }
    let mut d = Desktop::default();
    let ws = Workspace::new(1).unwrap();
    for id in 1..=3 {
        d.map(id, ws).unwrap();
    }
    let view = Rect::new(0, 0, 1920, 1080).unwrap();
    println!(
        "mode=policy-only workspace={} windows={}",
        d.active().number(),
        d.len()
    );
    let mut layout = LayoutBuffer::default();
    d.layout_into(view, &mut layout).unwrap();
    for w in layout.iter() {
        println!(
            "id={} x={} y={} width={} height={} focused={}",
            w.id,
            w.rect.x(),
            w.rect.y(),
            w.rect.width(),
            w.rect.height(),
            w.focused
        );
    }
    println!(
        "first_frame={:?} idle_frame={:?}",
        d.take_frame(),
        d.take_frame()
    );
}

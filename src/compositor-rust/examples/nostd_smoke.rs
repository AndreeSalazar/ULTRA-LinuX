// SPDX-License-Identifier: GPL-2.0-only
//! Freestanding link proof for the portable compositor policy, not a bootable OS.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]
#![deny(unsafe_code)]
use ultra_compositor_core::{
    controls::{apply_window, AudioAction, AudioChange, AudioState, WindowAction},
    input::{InputEvent, InputRouter},
    Desktop, LayoutBuffer, Rect, Workspace,
};
fn smoke() -> u64 {
    let mut d = Desktop::default();
    let mut layout = LayoutBuffer::default();
    let mut router = InputRouter::default();
    let ws = Workspace::new(1).unwrap();
    let output = Rect::new(0, 0, 1280, 720).unwrap();
    for id in core::hint::black_box(1)..=core::hint::black_box(8) {
        d.map(id, ws).unwrap();
    }
    d.layout_into(output, &mut layout).unwrap();
    assert_eq!(layout.len(), 8);
    let event = InputEvent::Move {
        x: core::hint::black_box(100),
        y: 50,
    };
    let r = router
        .route_cached(event, layout.as_slice(), d.focused(), output)
        .unwrap();
    apply_window(&mut d, WindowAction::Switch(Workspace::new(2).unwrap())).unwrap();
    d.layout_into(output, &mut layout).unwrap();
    assert!(layout.is_empty());
    assert_eq!(
        AudioState::new(100, false)
            .unwrap()
            .plan(AudioAction::Raise),
        Ok(AudioChange::Volume(105))
    );
    r.target.unwrap_or(0)
}
#[cfg(target_os = "none")]
// SAFETY: a freestanding link owns the unique _start symbol.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    core::hint::black_box(smoke());
    loop {
        core::hint::spin_loop();
    }
}
#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
#[cfg(not(target_os = "none"))]
fn main() {
    println!("NOSTD_CORE_SMOKE checksum={}", smoke());
}

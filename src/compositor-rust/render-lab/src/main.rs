// SPDX-License-Identifier: GPL-2.0-only
//! Offscreen render lab with swappable backend; no Wayland clients.
#![forbid(unsafe_code)]
mod backend;
mod scene;
#[cfg(feature = "pixman")]
use backend::smithay_backend;
use backend::{Backend, Software};
use scene::{scene, H, W};
use std::{
    error::Error,
    fs::File,
    io::{BufWriter, Write},
    time::Instant,
};
fn mem() -> (Option<u64>, Option<u64>) {
    let s = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
    let val = |key: &str| {
        s.lines()
            .find_map(|l| l.strip_prefix(key)?.split_whitespace().next()?.parse().ok())
    };
    (val("Pss:"), val("Rss:"))
}
fn main() -> Result<(), Box<dyn Error>> {
    let a: Vec<_> = std::env::args().skip(1).collect();
    if a.len() != 2 {
        return Err("usage: ultra-compositor-render cpu|pixman output.ppm".into());
    }
    let before = mem();
    let mut backend: Box<dyn Backend> = match a[0].as_str() {
        "cpu" => Box::new(Software::new()),
        #[cfg(feature = "pixman")]
        "pixman" => Box::new(smithay_backend::Pixman::new()?),
        _ => return Err("backend not enabled".into()),
    };
    let sc = scene()?;
    let start = Instant::now();
    let pixels = backend.render(&sc)?;
    let frame_us = start.elapsed().as_micros();
    if pixels.len() != W as usize * H as usize * 4 {
        return Err("unexpected pixel count".into());
    }
    let f = File::options().write(true).create_new(true).open(&a[1])?;
    let mut w = BufWriter::new(f);
    write!(w, "P6\n{} {}\n255\n", W, H)?;
    for p in pixels.chunks_exact(4) {
        w.write_all(&p[..3])?;
    }
    w.flush()?;
    let after = mem();
    println!("backend={} commands={} surface={}x{} frame_us={} before_pss_kib={:?} before_rss_kib={:?} after_pss_kib={:?} after_rss_kib={:?}",backend.name(),sc.commands.len(),W,H,frame_us,before.0,before.1,after.0,after.1);
    Ok(())
}

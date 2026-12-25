// SPDX-License-Identifier: GPL-2.0-only
//! Explicit one-shot mixer CLI. No daemon and no shell. Requires a user audio session.
#![forbid(unsafe_code)]
use std::process::Command;
use ultra_compositor_core::controls::{AudioAction, AudioBackend, AudioChange, AudioState};
struct Wpctl {
    target: String,
}
impl Wpctl {
    fn run(&self, args: &[&str]) -> Result<String, String> {
        if !cfg!(target_os = "linux") {
            return Err("PipeWire adapter is Linux-only".into());
        }
        let out = Command::new("/usr/bin/timeout")
            .args(["3s", "/usr/bin/wpctl"])
            .args(args)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!("wpctl failed: {}", out.status));
        }
        String::from_utf8(out.stdout).map_err(|_| "non-UTF8 response".into())
    }
}
fn parse_volume(input: &str) -> Result<AudioState, String> {
    let mut parts = input.split_whitespace();
    if parts.next() != Some("Volume:") {
        return Err("unrecognized wpctl output".into());
    }
    let value = parts
        .next()
        .ok_or("missing volume")?
        .parse::<f64>()
        .map_err(|_| "invalid number")?;
    if !value.is_finite() || !(0.0..=5.0).contains(&value) {
        return Err("volume out of range".into());
    }
    let muted = match parts.next() {
        None => false,
        Some("[MUTED]") => true,
        _ => return Err("unknown mute state".into()),
    };
    if parts.next().is_some() {
        return Err("unexpected wpctl response".into());
    }
    AudioState::new((value * 100.0).round() as u16, muted).map_err(|_| "invalid volume".into())
}
impl AudioBackend for Wpctl {
    type Error = String;
    fn observe(&mut self) -> Result<AudioState, String> {
        parse_volume(&self.run(&["get-volume", &self.target])?)
    }
    fn change(&mut self, change: AudioChange) -> Result<(), String> {
        match change {
            AudioChange::None => Ok(()),
            AudioChange::Volume(p) => {
                if p > 500 {
                    return Err("volume out of range".into());
                }
                self.run(&[
                    "set-volume",
                    "--limit",
                    "5.0",
                    &self.target,
                    &format!("{p}%"),
                ])
                .map(|_| ())
            }
            AudioChange::Mute(on) => self
                .run(&["set-mute", &self.target, if on { "1" } else { "0" }])
                .map(|_| ()),
        }
    }
}
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut command = args.next();
    let mut backend = Wpctl {
        target: "@DEFAULT_AUDIO_SINK@".into(),
    };
    if command.as_deref() == Some("--test-sink") {
        let id = args
            .next()
            .ok_or("missing test sink")?
            .parse::<u32>()
            .map_err(|_| "invalid test sink")?;
        if id == 0 {
            return Err("invalid test sink".into());
        }
        let target = id.to_string();
        let inspect = backend.run(&["inspect", &target])?;
        if !inspect
            .lines()
            .any(|l| l.trim().trim_start_matches('*').trim() == r#"node.name = "grafito_test""#)
            || !inspect
                .lines()
                .any(|l| l.trim().trim_start_matches('*').trim() == r#"media.class = "Audio/Sink""#)
        {
            return Err("test target is not the Grafito virtual sink".into());
        }
        backend.target = target;
        command = args.next();
    }
    let a =
        match command.as_deref() {
            Some("status") => None,
            Some("raise") => Some(AudioAction::Raise),
            Some("lower") => Some(AudioAction::Lower),
            Some("mute") => Some(AudioAction::ToggleMute),
            Some("normal") => Some(AudioAction::Normal),
            Some("boost") => Some(AudioAction::Boost(
                args.next()
                    .ok_or("missing explicit boost")?
                    .parse()
                    .map_err(|_| "invalid boost")?,
            )),
            _ => return Err(
                "usage: grafito-audio status|raise|lower|mute|normal|boost 125|150|200|300|400|500"
                    .into(),
            ),
        };
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let before = backend.observe()?;
    if let Some(a) = a {
        let change = before.plan(a).map_err(|_| "invalid gain")?;
        backend.change(change)?;
        // WirePlumber may apply asynchronously. Bounded observation, no busy loop.
        let expected = match change {
            AudioChange::None => before,
            AudioChange::Volume(p) => AudioState {
                percent: p,
                muted: before.muted,
            },
            AudioChange::Mute(m) => AudioState {
                percent: before.percent,
                muted: m,
            },
        };
        for _ in 0..10 {
            let current = backend.observe()?;
            if current == expected {
                println!("volume={} muted={}", current.percent, current.muted);
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        return Err("audio backend did not confirm requested state".into());
    }
    println!("volume={} muted={}", before.percent, before.muted);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_strictly() {
        assert_eq!(
            parse_volume("Volume: 1.50 [MUTED]\n"),
            Ok(AudioState {
                percent: 150,
                muted: true
            })
        );
        assert_eq!(
            parse_volume("Volume: 5.00\n"),
            Ok(AudioState {
                percent: 500,
                muted: false
            })
        );
        for bad in [
            "NaN",
            "Volume: NaN",
            "Volume: 5.01",
            "Volume: -1.0",
            "Volume: 1.0 ?",
        ] {
            assert!(parse_volume(bad).is_err());
        }
    }
}

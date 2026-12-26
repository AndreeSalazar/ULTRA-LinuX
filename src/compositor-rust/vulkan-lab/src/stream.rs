// SPDX-License-Identifier: GPL-2.0-only
//! Event stream protocol: one bounded ASCII line, no paths or shell commands.
use crate::shell_state::{parse_key, parse_point, Event};
use std::io::{self, BufRead, Read};
const MAX_LINE: u64 = 128;
pub const MAX_EVENTS: usize = 4096;
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Event(Event),
    Animate(Event),
    Tick(u32),
    Quit,
    Invalid,
}
pub fn read_request(reader: &mut impl BufRead) -> io::Result<Request> {
    let mut line = Vec::with_capacity(MAX_LINE as usize);
    let n = reader.take(MAX_LINE + 1).read_until(b'\n', &mut line)?;
    if n == 0 {
        return Ok(Request::Quit);
    }
    if line.len() > MAX_LINE as usize || !line.ends_with(b"\n") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "stream line too long or incomplete",
        ));
    }
    let Ok(line) = std::str::from_utf8(&line) else {
        return Ok(Request::Invalid);
    };
    let line = line.trim_end_matches(['\r', '\n']);
    if line == "quit" {
        return Ok(Request::Quit);
    }
    if let Some(v) = line.strip_prefix("tick=") {
        return Ok(v
            .parse::<u32>()
            .ok()
            .filter(|n| *n <= crate::motion::PANEL_MS)
            .map(Request::Tick)
            .unwrap_or(Request::Invalid));
    }
    let (animate, line) = line
        .strip_prefix("animate ")
        .map_or((false, line), |v| (true, v));
    let event = if let Some(v) = line.strip_prefix("--click=") {
        parse_point(v).map(|(x, y)| Event::Click(x, y))
    } else if let Some(v) = line.strip_prefix("--move=") {
        parse_point(v).map(|(x, y)| Event::Move(x, y))
    } else if let Some(v) = line.strip_prefix("--key=") {
        parse_key(v)
    } else {
        Err("unknown request")
    };
    Ok(event
        .map(|e| {
            if animate {
                Request::Animate(e)
            } else {
                Request::Event(e)
            }
        })
        .unwrap_or(Request::Invalid))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_paths_and_oversize() {
        assert_eq!(
            read_request(&mut &b"--click=42,12\n"[..]).unwrap(),
            Request::Event(Event::Click(42, 12))
        );
        assert_eq!(
            read_request(&mut &b"--key=super+kp5\r\n"[..]).unwrap(),
            Request::Event(Event::Snap(5))
        );
        assert_eq!(
            read_request(&mut &b"animate --key=super+w\n"[..]).unwrap(),
            Request::Animate(Event::ToggleWindows)
        );
        assert_eq!(
            read_request(&mut &b"tick=80\n"[..]).unwrap(),
            Request::Tick(80)
        );
        assert_eq!(
            read_request(&mut &b"tick=241\n"[..]).unwrap(),
            Request::Invalid
        );
        assert_eq!(read_request(&mut &b"quit\n"[..]).unwrap(), Request::Quit);
        assert_eq!(
            read_request(&mut &b"../../file\n"[..]).unwrap(),
            Request::Invalid
        );
        assert_eq!(read_request(&mut &b""[..]).unwrap(), Request::Quit);
        assert!(read_request(&mut &[b'a'; 129][..]).is_err());
    }
}

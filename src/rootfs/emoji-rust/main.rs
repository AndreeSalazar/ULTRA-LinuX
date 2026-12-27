// SPDX-License-Identifier: GPL-2.0-only
//! ULTRA emoji picker. No daemon, shell, simulated keystrokes or persistent DB.
use std::io::{self, Write};
use std::process::{Command, Stdio};

const CATALOG: &str = include_str!("catalogo.tsv");
fn rows() -> Vec<(&'static str, &'static str)> {
    CATALOG.lines().map(|line| line.split_once('\t').expect("catalog format")).collect()
}
fn selection_index(text: &[u8], count: usize) -> Option<usize> {
    let s = std::str::from_utf8(text).ok()?.trim_end_matches(['\r', '\n']);
    if s.is_empty() || s.len() > 8 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<usize>().ok().filter(|&i| i < count)
}
fn select(rows: &[(&str, &str)]) -> io::Result<Option<usize>> {
    let mut child = Command::new("fuzzel")
        .args(["--dmenu", "--only-match", "--index", "--no-sort",
            "--match-mode=exact", "--with-nth=1", "--match-nth=2",
            "--namespace=ultra-emoji", "--prompt=Emoji / ",
            "--font=JetBrains Mono:size=12,Noto Color Emoji:size=12,Noto Sans Symbols 2:size=12",
            "--width=74", "--lines=14", "--background-color=101713ff",
            "--text-color=e8f3ecff", "--selection-color=244b37ff",
            "--selection-text-color=ffffffff", "--border-color=42d991ff",
            "--prompt-color=55e6a0ff", "--match-color=8af2b7ff"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let write = {
        let mut inpipe = child.stdin.take().expect("piped");
        rows.iter().try_for_each(|(glyph, label)| {
            let short = label.split(" | ").next().unwrap_or(label);
            writeln!(inpipe, "{glyph}  {short}\t{glyph} {label}")
        })
    };
    let output = child.wait_with_output()?;
    // Cancellation (Escape) does not touch the clipboard, including when fuzzel
    // closes before reading all catalogue rows.
    if matches!(output.status.code(), Some(1 | 2)) { return Ok(None); }
    if !output.status.success() { return Err(io::Error::other("fuzzel failed")); }
    write?;
    selection_index(&output.stdout, rows.len()).map(Some)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid selection"))
}
fn copy(glyph: &str) -> io::Result<()> {
    let mut child = Command::new("wl-copy").args(["--type", "text/plain;charset=utf-8"])
        .stdin(Stdio::piped()).spawn()?;
    let result = child.stdin.take().expect("piped").write_all(glyph.as_bytes());
    let status = child.wait()?;
    result?;
    if !status.success() { return Err(io::Error::other("clipboard failed")); }
    Ok(())
}
fn run() -> io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let rows = rows();
    match args.as_slice() {
        [] => { if let Some(i) = select(&rows)? { copy(rows[i].0)?; } }
        [flag] if flag == "--check" => println!("ULTRA_EMOJI_CATALOG_PASS rows={}", rows.len()),
        [flag] if flag == "--list" => for (glyph,label) in rows { println!("{glyph}\t{label}"); },
        _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, "uso: ultra-emoji [--check|--list]")),
    }
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("ULTRA Emoji: {error}");
        std::process::exit(1);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test] fn catalog_complete_unique() {
        let rows = rows();
        assert_eq!(rows.len(), 3978);
        let unique: HashSet<_> = rows.iter().map(|x|x.0).collect();
        assert_eq!(unique.len(), rows.len());
        for (glyph, label) in rows {
            assert!(!glyph.is_empty() && !label.is_empty());
            assert!(!glyph.chars().any(char::is_control));
            assert!(!label.chars().any(char::is_control));
        }
    }
    #[test] fn sequences_preserved() {
        for glyph in ["😀", "🇵🇪", "👩‍💻", "👍🏽", "❤️", "π", "€"] {
            assert!(rows().iter().any(|x|x.0==glyph), "missing {glyph}");
        }
    }
    #[test] fn spanish_annotations() {
        assert!(rows().iter().any(|(g,l)| *g=="🇵🇪" && l.contains("Perú")));
        assert!(rows().iter().any(|(g,l)| *g=="😀" && l.contains("sonr")));
    }
    #[test] fn strict_index() {
        assert_eq!(selection_index(b"0\n", 3), Some(0));
        assert_eq!(selection_index(b"2\r\n", 3), Some(2));
        for input in [b"3".as_slice(),b"-1",b"0;ls",b"0\n1",b" 0",b"bad",b"",b"999999999"] {
            assert_eq!(selection_index(input,3), None);
        }
    }
}

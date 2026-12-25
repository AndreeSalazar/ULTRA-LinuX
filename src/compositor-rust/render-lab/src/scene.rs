// SPDX-License-Identifier: GPL-2.0-only
use ultra_compositor_core::{Desktop, Rect, Workspace};
pub(crate) const W: u32 = 1280;
pub(crate) const H: u32 = 720;
type Rgb = [u8; 3];
const BG: Rgb = [14, 16, 20];
const PANEL: Rgb = [21, 24, 30];
const INNER: Rgb = [17, 20, 25];
const LINE: Rgb = [46, 54, 67];
const CYAN: Rgb = [90, 216, 255];
const TEXT: Rgb = [219, 229, 239];
const MUTED: Rgb = [128, 147, 167];
const VIOLET: Rgb = [142, 111, 219];
const GREEN: Rgb = [103, 214, 161];
#[derive(Clone, Copy)]
pub(crate) struct Draw {
    pub(crate) rect: Rect,
    pub(crate) color: Rgb,
}
pub(crate) struct Scene {
    pub(crate) commands: Vec<Draw>,
}
impl Scene {
    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32, color: Rgb) {
        if let Ok(rect) = Rect::new(x, y, w, h) {
            if Rect::new(0, 0, W, H).unwrap().contains(rect) {
                self.commands.push(Draw { rect, color });
            }
        }
    }
    fn text(&mut self, mut x: u32, y: u32, text: &str, color: Rgb, scale: u32) {
        for c in text.chars() {
            let g = glyph(c);
            for (row, bits) in g.into_iter().enumerate() {
                for col in 0..5 {
                    if bits & (1 << (4 - col)) != 0 {
                        self.fill(x + col * scale, y + row as u32 * scale, scale, scale, color);
                    }
                }
            }
            x += 6 * scale;
        }
    }
}
// A tiny 5x7 lab font; only synthetic labels, not toolkit/app screenshots.
fn glyph(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 14],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 18, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        ':' => [0, 12, 12, 0, 12, 12, 0],
        '/' => [1, 2, 2, 4, 8, 8, 16],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '>' => [16, 8, 4, 2, 4, 8, 16],
        '=' => [0, 0, 31, 0, 31, 0, 0],
        '[' => [14, 8, 8, 8, 8, 8, 14],
        ']' => [14, 2, 2, 2, 2, 2, 14],
        '|' => [4, 4, 4, 4, 4, 4, 4],
        _ => [0; 7],
    }
}
pub(crate) fn scene() -> Result<Scene, Box<dyn std::error::Error>> {
    let mut desktop = Desktop::default();
    let ws = Workspace::new(1).unwrap();
    for id in 1..=3 {
        desktop.map(id, ws).unwrap();
    }
    let place = desktop
        .placements(Rect::new(0, 42, W, H - 42).unwrap())
        .unwrap();
    let mut s = Scene {
        commands: Vec::new(),
    };
    s.fill(0, 0, W, H, BG);
    s.fill(0, 0, W, 40, PANEL);
    s.fill(0, 39, W, 1, LINE);
    s.text(14, 12, "ULTRA / GRAFITO LAB", CYAN, 2);
    for i in 1..=9 {
        let x = 315 + (i - 1) * 30;
        s.fill(
            x,
            7,
            26,
            25,
            if i == 1 { [32, 56, 68] } else { [28, 32, 40] },
        );
        if i == 1 {
            s.fill(x, 30, 26, 2, CYAN);
        }
        s.text(
            x + 8,
            14,
            &i.to_string(),
            if i == 1 { CYAN } else { MUTED },
            1,
        );
    }
    s.text(760, 12, "OFFSCREEN RENDER / SYNTHETIC SURFACES", MUTED, 1);
    for p in place {
        let r = p.rect;
        let (x, y, w, h) = (r.x(), r.y(), r.width(), r.height());
        s.fill(x, y, w, h, if p.focused { CYAN } else { LINE });
        s.fill(x + 2, y + 2, w - 4, h - 4, PANEL);
        s.fill(x + 2, y + 2, w - 4, 34, [25, 29, 37]);
        s.fill(x + 2, y + 36, w - 4, h - 38, INNER);
        let title = match p.id {
            1 => "ULTRA TERMINAL / FIXTURE",
            2 => "ARCHIVOS / FIXTURE",
            _ => "CABINA / FIXTURE",
        };
        s.text(
            x + 14,
            y + 13,
            title,
            if p.focused { CYAN } else { TEXT },
            1,
        );
        s.fill(
            x + w - 26,
            y + 12,
            12,
            12,
            if p.focused { VIOLET } else { LINE },
        );
        match p.id {
            1 => {
                let a = x + 22;
                let b = y + 62;
                s.text(a, b, "GRAFITO COMPOSITOR 0.1", CYAN, 2);
                s.text(a, b + 38, "RING 3 / POLICY ENGINE", MUTED, 1);
                s.text(a, b + 75, "> MAP 3 FIXTURE SURFACES", GREEN, 1);
                s.text(a, b + 97, "> WORKSPACE 1 / 9", TEXT, 1);
                s.text(a, b + 119, "> FRAME COALESCING ENABLED", TEXT, 1);
                s.fill(a, b + 155, w - 48, 1, LINE);
                for (i, label) in [
                    "LAYOUT CORE [INDEPENDENT]",
                    "RENDER BACKEND [SWAPPABLE]",
                    "WAYLAND IO [PENDING]",
                    "DRM / NVIDIA [PENDING]",
                ]
                .iter()
                .enumerate()
                {
                    s.text(
                        a,
                        b + 177 + i as u32 * 26,
                        label,
                        if i < 2 { CYAN } else { MUTED },
                        1,
                    );
                }
                s.text(a, b + 320, "ULTRA > ", GREEN, 1);
                s.fill(a + 65, b + 318, 8, 12, CYAN);
            }
            2 => {
                let a = x + 16;
                let b = y + 57;
                s.text(a, b, "PROJECT / COMPOSITOR-RUST", CYAN, 1);
                for (i, label) in ["SRC /", "RENDER /", "CONTRACTS /", "TESTS /"]
                    .iter()
                    .enumerate()
                {
                    let yy = b + 27 + i as u32 * 26;
                    s.fill(a, yy, 18, 13, VIOLET);
                    s.fill(a, yy, 9, 4, [166, 143, 232]);
                    s.text(a + 30, yy + 2, label, TEXT, 1);
                }
            }
            _ => {
                let a = x + 16;
                let b = y + 57;
                s.text(a, b, "RENDER CORE / LAB", CYAN, 1);
                s.text(a, b + 30, "FIXTURE WINDOWS", MUTED, 1);
                s.text(x + w - 40, b + 30, "3", TEXT, 2);
                s.text(a, b + 66, "VIRTUAL WORKSPACES", MUTED, 1);
                s.text(x + w - 40, b + 66, "9", TEXT, 2);
                s.text(a, b + 102, "IDLE FRAME REQUESTS", MUTED, 1);
                s.text(x + w - 40, b + 102, "0", GREEN, 2);
                s.fill(a, b + 140, w - 32, 1, LINE);
                s.text(a, b + 163, "NO LIVE GPU OR GAME METRICS", MUTED, 1);
                s.text(a, b + 184, "SYNTHETIC SURFACE TEST", VIOLET, 1);
            }
        }
    }
    Ok(s)
}

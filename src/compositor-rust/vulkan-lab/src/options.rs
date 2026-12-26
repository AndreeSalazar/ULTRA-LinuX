// SPDX-License-Identifier: GPL-2.0-only
//! The chosen shell appearance is an explicit, testable product default.
//! Parsing is independent of graphics initialization.
use crate::motion::SHEEN_MS;
use crate::shell_state::{parse_key, parse_point, Event};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Cristal,
    Mate,
    Prisma,
}
impl Default for Theme {
    fn default() -> Self {
        Self::Cristal
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Probe,
    InteropProbe,
    Smoke,
    Desktop(Theme),
    Shell(Theme),
    Help,
    Version,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub mode: Mode,
    pub require_gpu: bool,
    pub motion_ms: Option<u32>,
    pub reduced_motion: bool,
    pub events: Vec<Event>,
    pub clock: Option<String>,
    pub stream: bool,
    pub stream_pipe: bool,
    pub present_frames: Option<u32>,
    pub present_hold_ms: u32,
}
pub const HELP:&str="Grafito Vulkan lab 0.32\n\n--shell             Vista reactiva Grafito Vivo (LAB)\n--shell-matte       Vista reactiva sin cristal\n--shell-prisma      Identidad Grafito Prisma\n--present-frames=N  Presentacion Vulkan Wayland nativa, 1..8 cuadros (Linux feature)\n--present-hold-ms=N Retener ventana de laboratorio 0..15000 ms\n--stream            Mantener Vulkan activo (con --shell; eventos stdin)\n--stream-pipe       Enviar RGB crudo por stdout, sin archivos (con --stream)\n                     Animacion: animate --key=...; tick=1..240 por stdin\n--click=x,y         Evento de puntero hasta 64\n--move=x,y          Posición de puntero\n--key=super+kpN     Acomodar ventana en posición numérica\n--key=super+N       Cambiar escritorio de muestra\n--key=alt+tab       Ventana siguiente/grupo\n--key=super+w       Gestor de ventanas\n--clock=HH:MM       Hora de vista, opcional\n--desktop           Vista Cristal (predeterminada)\n--desktop-glass     Alias de --desktop\n--desktop-matte     Vista Mate, sin reflejos\n--motion-ms=0..320  Muestra de transición (solo escritorio)\n--reduced-motion    Estado final sin movimiento (con --motion-ms)\n--probe             GPU y capacidades de interoperabilidad\n--interop-probe     Formatos DMA-BUF (consulta; no KMS)\n--smoke             Validación de píxeles Vulkan\n--require-gpu       Rechaza dispositivo software\n--help | --version  Información sin inicializar GPU\n\nLa vista es experimental, no modifica la sesión ni KMS.";
pub fn parse(args: &[String]) -> Result<Options, &'static str> {
    let mut mode = None;
    let mut require = false;
    let mut motion_ms = None;
    let mut reduced = false;
    let mut events = Vec::new();
    let mut clock = None;
    let mut stream = false;
    let mut stream_pipe = false;
    let mut present_frames = None;
    let mut hold = None;
    for arg in args {
        let next = match arg.as_str() {
            "--desktop" | "--desktop-glass" => Some(Mode::Desktop(Theme::default())),
            "--desktop-matte" => Some(Mode::Desktop(Theme::Mate)),
            "--shell" => Some(Mode::Shell(Theme::Cristal)),
            "--shell-matte" => Some(Mode::Shell(Theme::Mate)),
            "--shell-prisma" => Some(Mode::Shell(Theme::Prisma)),
            "--probe" => Some(Mode::Probe),
            "--interop-probe" => Some(Mode::InteropProbe),
            "--smoke" => Some(Mode::Smoke),
            "--help" | "-h" => Some(Mode::Help),
            "--version" => Some(Mode::Version),
            "--stream-pipe" => {
                if stream_pipe {
                    return Err("duplicate --stream-pipe");
                }
                stream_pipe = true;
                None
            }
            "--stream" => {
                if stream {
                    return Err("duplicate --stream");
                }
                stream = true;
                None
            }
            "--require-gpu" => {
                if require {
                    return Err("duplicate --require-gpu");
                }
                require = true;
                None
            }
            "--reduced-motion" => {
                if reduced {
                    return Err("duplicate --reduced-motion");
                }
                reduced = true;
                None
            }
            _ if arg.starts_with("--present-frames=") => {
                if present_frames.is_some() {
                    return Err("duplicate present frames");
                }
                present_frames = Some(
                    arg[17..]
                        .parse::<u32>()
                        .ok()
                        .filter(|v| (1..=8).contains(v))
                        .ok_or("present frames must be 1..8")?,
                );
                None
            }
            _ if arg.starts_with("--present-hold-ms=") => {
                if hold.is_some() {
                    return Err("duplicate hold time");
                }
                hold = Some(
                    arg[18..]
                        .parse::<u32>()
                        .ok()
                        .filter(|v| *v <= 15000)
                        .ok_or("hold must be 0..15000 ms")?,
                );
                None
            }
            _ if arg.starts_with("--click=")
                || arg.starts_with("--move=")
                || arg.starts_with("--key=") =>
            {
                if events.len() >= 64 {
                    return Err("too many events");
                }
                let event = if let Some(v) = arg.strip_prefix("--click=") {
                    let (x, y) = parse_point(v)?;
                    Event::Click(x, y)
                } else if let Some(v) = arg.strip_prefix("--move=") {
                    let (x, y) = parse_point(v)?;
                    Event::Move(x, y)
                } else {
                    parse_key(arg.strip_prefix("--key=").unwrap())?
                };
                events.push(event);
                None
            }
            _ if arg.starts_with("--clock=") => {
                let v = &arg[8..];
                let (h, m) = v.split_once(':').ok_or("clock requires HH:MM")?;
                if clock.is_some()
                    || h.len() != 2
                    || m.len() != 2
                    || !h.bytes().all(|b| b.is_ascii_digit())
                    || !m.bytes().all(|b| b.is_ascii_digit())
                    || h.parse::<u8>().unwrap_or(99) > 23
                    || m.parse::<u8>().unwrap_or(99) > 59
                {
                    return Err("invalid clock");
                }
                clock = Some(v.to_owned());
                None
            }
            _ if arg.starts_with("--motion-ms=") => {
                if motion_ms.is_some() {
                    return Err("duplicate motion time");
                }
                let ms = arg[12..]
                    .parse::<u32>()
                    .map_err(|_| "invalid motion time")?;
                if ms > SHEEN_MS {
                    return Err("motion time must be 0..320ms");
                }
                motion_ms = Some(ms);
                None
            }
            _ => return Err("unknown argument; use --help"),
        };
        if let Some(next) = next {
            if mode.replace(next).is_some() {
                return Err("choose exactly one mode");
            }
        }
    }
    let mode = mode.ok_or("choose a mode; use --help")?;
    if (motion_ms.is_some() || reduced) && !matches!(mode, Mode::Desktop(_) | Mode::Shell(_)) {
        return Err("motion options require desktop mode");
    }
    if (!events.is_empty() || clock.is_some()) && !matches!(mode, Mode::Shell(_)) {
        return Err("events and clock require --shell");
    }
    if hold.is_some() && present_frames.is_none() {
        return Err("hold time requires present frames");
    }
    if present_frames.is_some()
        && (!matches!(mode, Mode::Shell(_))
            || stream
            || stream_pipe
            || motion_ms.is_some()
            || reduced)
    {
        return Err("native presentation requires shell without stream or diagnostic motion");
    }
    if stream_pipe && !stream {
        return Err("--stream-pipe requires --stream");
    }
    if stream && (!matches!(mode, Mode::Shell(_)) || motion_ms.is_some() || reduced) {
        return Err("--stream requires shell without diagnostic motion options");
    }
    if reduced && motion_ms.is_none() {
        return Err("--reduced-motion requires --motion-ms");
    }
    if matches!(mode, Mode::Help | Mode::Version) && args.len() != 1 {
        return Err("help/version must be used alone");
    }
    Ok(Options {
        mode,
        require_gpu: require,
        motion_ms,
        reduced_motion: reduced,
        events,
        clock,
        stream,
        stream_pipe,
        present_frames,
        present_hold_ms: hold.unwrap_or(1500),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn p(a: &[&str]) -> Result<Options, &'static str> {
        parse(&a.iter().map(|x| x.to_string()).collect::<Vec<_>>())
    }
    #[test]
    fn crystal_default_and_matte_explicit() {
        assert_eq!(
            p(&["--desktop"]).unwrap().mode,
            Mode::Desktop(Theme::Cristal)
        );
        assert_eq!(
            p(&["--desktop-glass"]).unwrap().mode,
            Mode::Desktop(Theme::Cristal)
        );
        assert_eq!(
            p(&["--desktop-matte"]).unwrap().mode,
            Mode::Desktop(Theme::Mate)
        );
    }
    #[test]
    fn motion_and_reduced() {
        let a = p(&["--desktop", "--motion-ms=160", "--reduced-motion"]).unwrap();
        assert_eq!(a.motion_ms, Some(160));
        assert!(a.reduced_motion);
        assert!(p(&["--desktop-matte", "--motion-ms=320"]).is_ok());
    }
    #[test]
    fn shell_event_parser() {
        let o = p(&[
            "--shell",
            "--click=450,650",
            "--key=super+kp3",
            "--move=590,660",
            "--clock=19:04",
        ])
        .unwrap();
        assert_eq!(o.events.len(), 3);
        assert_eq!(o.clock.as_deref(), Some("19:04"));
        assert!(p(&["--desktop", "--click=1,1"]).is_err());
        assert!(p(&["--shell", "--clock=99:00"]).is_err());
        let a = std::iter::once("--shell")
            .chain(std::iter::repeat("--click=0,0").take(65))
            .collect::<Vec<_>>();
        assert!(p(&a).is_err());
    }
    #[test]
    fn native_present_bounded() {
        let o = p(&[
            "--shell-prisma",
            "--present-frames=3",
            "--present-hold-ms=0",
        ])
        .unwrap();
        assert_eq!((o.present_frames, o.present_hold_ms), (Some(3), 0));
        assert!(p(&["--shell", "--present-frames=0"]).is_err());
        assert!(p(&["--shell", "--present-frames=9"]).is_err());
        assert!(p(&["--shell", "--present-frames=1", "--stream"]).is_err());
        assert!(p(&["--shell", "--present-hold-ms=100"]).is_err());
    }
    #[test]
    fn stream_only_shell() {
        assert!(p(&["--shell", "--stream"]).unwrap().stream);
        assert_eq!(
            p(&["--shell-prisma"]).unwrap().mode,
            Mode::Shell(Theme::Prisma)
        );
        assert!(
            p(&["--shell", "--stream", "--stream-pipe"])
                .unwrap()
                .stream_pipe
        );
        assert!(p(&["--shell", "--stream-pipe"]).is_err());
        assert!(p(&["--shell", "--stream", "--motion-ms=80"]).is_err());
        assert!(p(&["--desktop", "--stream"]).is_err());
        assert!(p(&["--shell", "--stream", "--stream"]).is_err());
    }
    #[test]
    fn reject_invalid() {
        for a in [
            &["--desktop", "--smoke"][..],
            &["--desktop", "--motion-ms=321"],
            &["--desktop", "--motion-ms=abc"],
            &["--probe", "--motion-ms=0"],
            &["--desktop", "--reduced-motion"],
            &["--desktop", "--require-gpu", "--require-gpu"],
            &["--help", "--probe"],
            &["--desktop", "--motion-ms=0", "--motion-ms=1"],
        ] {
            assert!(p(a).is_err(), "{a:?}")
        }
    }
}

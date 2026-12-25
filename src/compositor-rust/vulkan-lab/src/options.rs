// SPDX-License-Identifier: GPL-2.0-only
//! The chosen shell appearance is an explicit, testable product default.
//! Parsing is independent of graphics initialization.
use crate::motion::SHEEN_MS;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Cristal,
    Mate,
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
    Help,
    Version,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub mode: Mode,
    pub require_gpu: bool,
    pub motion_ms: Option<u32>,
    pub reduced_motion: bool,
}
pub const HELP:&str="Grafito Vulkan lab 0.24\n\n--desktop           Vista Cristal (predeterminada)\n--desktop-glass     Alias de --desktop\n--desktop-matte     Vista Mate, sin reflejos\n--motion-ms=0..320  Muestra de transición (solo escritorio)\n--reduced-motion    Estado final sin movimiento (con --motion-ms)\n--probe             GPU y capacidades de interoperabilidad\n--interop-probe     Formatos DMA-BUF (consulta; no KMS)\n--smoke             Validación de píxeles Vulkan\n--require-gpu       Rechaza dispositivo software\n--help | --version  Información sin inicializar GPU\n\nLa vista es experimental, no modifica la sesión ni KMS.";
pub fn parse(args: &[String]) -> Result<Options, &'static str> {
    let mut mode = None;
    let mut require = false;
    let mut motion_ms = None;
    let mut reduced = false;
    for arg in args {
        let next = match arg.as_str() {
            "--desktop" | "--desktop-glass" => Some(Mode::Desktop(Theme::default())),
            "--desktop-matte" => Some(Mode::Desktop(Theme::Mate)),
            "--probe" => Some(Mode::Probe),
            "--interop-probe" => Some(Mode::InteropProbe),
            "--smoke" => Some(Mode::Smoke),
            "--help" | "-h" => Some(Mode::Help),
            "--version" => Some(Mode::Version),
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
    if (motion_ms.is_some() || reduced) && !matches!(mode, Mode::Desktop(_)) {
        return Err("motion options require desktop mode");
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

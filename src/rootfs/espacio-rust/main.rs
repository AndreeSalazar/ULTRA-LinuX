// SPDX-License-Identifier: GPL-2.0-only
//! Vigilancia ULTRA: un proceso residente, sin dependencias externas Rust.
//! GNU df proporciona bloques disponibles para usuarios no privilegiados.
//! El panel, la limpieza y el control de inicio de juegos siguen en ultra-espacio.
use std::{env, io, path::Path, process::{Command, ExitCode, Stdio}, thread, time::Duration};

const LIMIT: i128 = 4 * 1024 * 1024 * 1024;
const INTERVAL: Duration = Duration::from_secs(60);
const ALERT: &str =
    "Quedan menos de 4 GiB en la carpeta de usuario. Revisa Almacenamiento con Super+F7.";

fn parse_available(text: &[u8]) -> io::Result<i128> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "df: salida de espacio inválida");
    let text = std::str::from_utf8(text).map_err(|_| invalid())?;
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("Avail") {
        return Err(invalid());
    }
    let value = lines.next().ok_or_else(invalid)?.trim().parse().map_err(|_| invalid())?;
    if lines.any(|line| !line.trim().is_empty()) {
        return Err(invalid());
    }
    Ok(value)
}

fn available(home: &Path) -> io::Result<i128> {
    let output = Command::new("/usr/bin/df")
        .env("LC_ALL", "C")
        .env_remove("POSIXLY_CORRECT")
        .args(["--block-size=1", "--output=avail", "--"])
        .arg(home)
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("df: no se pudo consultar la carpeta de usuario"));
    }
    parse_available(&output.stdout)
}

fn crossing(previous: &mut Option<bool>, bytes: i128) -> bool {
    let low = bytes < LIMIT;
    let alert = low && *previous != Some(true);
    *previous = Some(low);
    alert
}

fn notify() -> io::Result<()> {
    // GNU timeout limita errores D-Bus; no queda un proceso notify-send permanente.
    let status = Command::new("/usr/bin/timeout")
        .args(["--foreground", "-k", "1", "5", "/usr/bin/notify-send",
            "--urgency=critical", "ULTRA / espacio", ALERT])
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        eprintln!("ULTRA / espacio: aviso no confirmado ({status})");
    }
    Ok(())
}

fn run() -> io::Result<()> {
    let uid = Command::new("/usr/bin/id").arg("-u").output()?;
    if !uid.status.success() || uid.stdout != b"1000\n" {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "Requiere usuario ultra"));
    }
    let home = env::var_os("HOME").ok_or_else(|| io::Error::other("HOME ausente"))?;
    let home = Path::new(&home);
    if !home.is_absolute() {
        return Err(io::Error::other("HOME debe ser una ruta absoluta"));
    }
    match env::args_os().skip(1).collect::<Vec<_>>().as_slice() {
        [] => {}
        [arg] if arg == "--comprobar" => {
            println!("{}", available(home)?);
            return Ok(());
        }
        _ => return Err(io::Error::other("Uso: ultra-espacio-vigilar [--comprobar]")),
    }
    let mut previous = None;
    loop {
        match available(home) {
            Ok(bytes) => {
                if crossing(&mut previous, bytes) {
                    if let Err(error) = notify() {
                        eprintln!("ULTRA / espacio: {error}");
                    }
                }
            }
            Err(error) => {
                // Un error de consulta nunca se interpreta como espacio libre o lleno.
                eprintln!("ULTRA / espacio: {error}");
            }
        }
        thread::sleep(INTERVAL);
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ULTRA / espacio: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_exact_units_and_negative_values() {
        assert_eq!(parse_available(b" Avail\n 4294967296\n").unwrap(), LIMIT);
        assert_eq!(parse_available(b"Avail\n-512\n").unwrap(), -512);
    }

    #[test]
    fn rejects_missing_or_ambiguous_measurement() {
        for text in [&b""[..], b"Avail\n", b"Avail\n-\n", b"Avail\n6\n7\n", b"Other\n6\n"] {
            assert!(parse_available(text).is_err());
        }
    }

    #[test]
    fn warns_at_first_low_sample() {
        assert!(crossing(&mut None, LIMIT - 1));
    }

    #[test]
    fn exact_threshold_is_not_low() {
        assert!(!crossing(&mut None, LIMIT));
    }

    #[test]
    fn warns_once_per_low_space_episode_and_rearms() {
        let mut previous = None;
        assert!(!crossing(&mut previous, LIMIT + 1));
        assert!(crossing(&mut previous, LIMIT - 1));
        assert!(!crossing(&mut previous, 0));
        assert!(!crossing(&mut previous, LIMIT));
        assert!(crossing(&mut previous, LIMIT - 1));
    }
}

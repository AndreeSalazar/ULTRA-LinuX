// SPDX-License-Identifier: GPL-2.0-only
//! ULTRA terminal launcher. No shell expansion; child arguments retain OS bytes.
use std::{env, ffi::{OsStr, OsString}, path::{Path, PathBuf}};
mod ayuda;

#[derive(Debug, Default, PartialEq, Eq)]
struct Options {
    hold: bool,
    fullscreen: bool,
    title: Option<OsString>,
    command: Vec<OsString>,
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Options, &'static str> {
    let mut it = args.into_iter();
    let mut out = Options::default();
    while let Some(arg) = it.next() {
        match arg.to_str() {
            Some("--hold") => out.hold = true,
            Some("--fullscreen") => out.fullscreen = true,
            Some("--title") => out.title = Some(it.next().ok_or("falta titulo")?),
            Some(s) if s.starts_with("--title=") => out.title = Some(s[8..].into()),
            Some("--") => { out.command.extend(it); break; }
            Some(s) if s.starts_with('-') => return Err("opcion no reconocida"),
            _ => { out.command.push(arg); out.command.extend(it); break; }
        }
    }
    Ok(out)
}

// A held Alacritty window after child exit is read-only; keep an actual shell.
const HOLD_SHELL: &str = r#""$@"
rc=$?
printf '\n[ULTRA] Comando finalizado (codigo %d). Terminal lista.\n' "$rc"
if [ -t 0 ] && [ -t 1 ]; then /usr/bin/stty sane </dev/tty 2>/dev/null || :; fi
exec /usr/bin/bash --rcfile /etc/ultra/terminal-bashrc -i"#;

fn alacritty_args(o: &Options, config: &Path) -> Vec<OsString> {
    let mut a: Vec<OsString> = vec!["--config-file".into(), config.as_os_str().into()];
    if o.fullscreen { a.extend(["-o".into(), "window.startup_mode=\"Fullscreen\"".into()]); }
    if let Some(t) = &o.title { a.extend(["--title".into(), t.clone()]); }
    if !o.command.is_empty() {
        a.push("-e".into());
        if o.hold {
            a.extend(["/usr/bin/bash".into(), "-c".into(), HOLD_SHELL.into(), "ultra-hold".into()]);
        }
        a.extend(o.command.iter().cloned());
    }
    a
}
fn config(home: Option<&OsStr>, xdg: Option<&OsStr>) -> PathBuf {
    let user = xdg.map(PathBuf::from).filter(|p| p.is_absolute())
        .or_else(|| home.map(|p| PathBuf::from(p).join(".config")));
    if let Some(ref p) = user {
        let explicit=p.join("alacritty/alacritty.toml");
        if explicit.is_file() { return explicit; }
        let managed=p.join("ultra/terminal-alacritty.toml");
        if managed.is_file() { return managed; }
    }
    PathBuf::from("/etc/ultra/alacritty.toml")
}

#[cfg(unix)]
fn run(o: Options) -> Result<(), std::io::Error> {
    use std::{os::unix::process::CommandExt, process::Command};
    let cfg = config(env::var_os("HOME").as_deref(),env::var_os("XDG_CONFIG_HOME").as_deref());
    Err(Command::new("/usr/bin/alacritty").args(alacritty_args(&o,&cfg)).exec())
}
#[cfg(not(unix))]
fn run(_: Options) -> Result<(), std::io::Error> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported,"Solo ULTRA Linux"))
}
// Values shown by the welcome screen come from the running kernel, not fixtures.
fn kernel_value(path: &str) -> String {
    std::fs::read_to_string(path).ok().map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty()).unwrap_or_else(|| "NA".into())
}
fn memory_gib(text: &str, field: &str) -> Option<f64> {
    text.lines().find_map(|line| {
        let rest=line.strip_prefix(field)?.strip_prefix(':')?;
        let mut v=rest.split_whitespace();
        let n=v.next()?.parse::<u64>().ok()?;
        (v.next()?=="kB").then_some(n as f64 / 1048576.0)
    })
}
fn status() {
    let kernel=kernel_value("/proc/sys/kernel/osrelease");
    let mem=std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let available=memory_gib(&mem,"MemAvailable").map(|n| format!("{n:.1} GiB")).unwrap_or_else(|| "NA".into());
    let total=memory_gib(&mem,"MemTotal").map(|n| format!("{n:.1} GiB")).unwrap_or_else(|| "NA".into());
    let reset="\x1b[0m"; let cyan="\x1b[38;2;90;216;255m"; let violet="\x1b[38;2;192;59;255m";
    let gray="\x1b[38;2;158;168;185m";
    println!("\n{cyan}  ╭─ ULTRA // BMO-X ─────────────────────{reset}");
    println!("{cyan}  │ {violet}TERMINAL.RS{reset}  {gray}:: Rust / Alacritty{reset}");
    println!("{cyan}  │ {gray}KERNEL  {reset}{kernel}");
    println!("{cyan}  │ {gray}RAM     {reset}{available} disponibles / {total}");
    println!("{cyan}  │ {gray}ATAJOS  {reset}Ctrl+Shift+C / V");
    println!("{cyan}  ╰─{reset} {gray}ultra ayuda  ·  ultra salud  ·  ultra latencia guardar{reset}\n");
}
fn main() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args == [OsString::from("--status")] { status(); return; }
    if args == [OsString::from("--ayuda-texto")] { ayuda::text(); return; }
    if args == [OsString::from("--ayuda-ui")] { let _=ayuda::ui(); return; }
    if args == [OsString::from("--ayuda")] {
        let opts=Options{fullscreen:true,title:Some("ULTRA / Centro de ayuda".into()),
            command:vec!["/usr/local/bin/ultra-terminal".into(),"--ayuda-ui".into()],..Options::default()};
        if let Err(e)=run(opts){eprintln!("ultra-terminal: {e}");std::process::exit(1);}
        return;
    }
    if args == [OsString::from("--help")] {
        println!("ultra-terminal [--hold] [--fullscreen] [--title TITULO] [--] [PROGRAMA ARG...]");
        return;
    }
    let o = parse(args).unwrap_or_else(|e| { eprintln!("ultra-terminal: {e}"); std::process::exit(2) });
    if let Err(e) = run(o) { eprintln!("ultra-terminal: {e}"); std::process::exit(1); }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn a(args: &[&str]) -> Vec<OsString> { args.iter().map(OsString::from).collect() }
    #[test] fn preserves_argument_boundaries() {
        let o = parse(a(&["--hold","--title=ULTRA / Juegos","printf","%s","a b; $(x)"])).unwrap();
        assert_eq!(alacritty_args(&o,Path::new("/tmp/conf")),a(&["--config-file","/tmp/conf","--title","ULTRA / Juegos","-e","/usr/bin/bash","-c",HOLD_SHELL,"ultra-hold","printf","%s","a b; $(x)"]));
    }
    #[test] fn fullscreen_and_title() {
        let o = parse(a(&["--fullscreen","--title","Ayuda","less","/etc/ultra/AYUDA.txt"])).unwrap();
        assert_eq!(alacritty_args(&o,Path::new("/etc/a"))[2..4],a(&["-o","window.startup_mode=\"Fullscreen\""]));
    }
    #[test] fn rejects_unknown_or_missing_flag() {
        assert!(parse(a(&["--whatever"])).is_err());
        assert!(parse(a(&["--title"])).is_err());
        assert!(parse(a(&["--foot"])).is_err());
    }
    #[test] fn command_flags_never_become_terminal_flags() {
        let o = parse(a(&["bash","--hold","--title","x"])).unwrap();
        assert!(!o.hold); assert!(o.title.is_none());
        assert_eq!(o.command,a(&["bash","--hold","--title","x"]));
    }
    #[test] fn no_command_uses_interactive_shell() {
        let o=parse(a(&[])).unwrap();
        assert_eq!(alacritty_args(&o,Path::new("/etc/a")),a(&["--config-file","/etc/a"]));
        assert_eq!(alacritty_args(&parse(a(&["--hold"])).unwrap(),Path::new("/etc/a")),a(&["--config-file","/etc/a"]));
    }
    #[test] fn reads_real_memory_fields() {
        assert_eq!(memory_gib("MemTotal: 2097152 kB\nMemAvailable: 1048576 kB", "MemAvailable"),Some(1.0));
        assert_eq!(memory_gib("MemAvailable: 5 MB", "MemAvailable"),None);
        assert_eq!(memory_gib("", "MemTotal"),None);
    }
    #[test] fn explicit_end_and_absolute_config() {
        assert_eq!(parse(a(&["--","-program","--foot"])).unwrap().command,a(&["-program","--foot"]));
        assert_eq!(config(None,Some(OsStr::new("relative"))),PathBuf::from("/etc/ultra/alacritty.toml"));
    }
}

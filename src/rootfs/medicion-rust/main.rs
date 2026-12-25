//! ULTRA MEDICION v1. SPDX-License-Identifier: GPL-2.0-only
//! Bounded read-only diagnostics; queries retain desktop UID and capabilities.
use std::{
    env, fs,
    io::{self, Read, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};
const MAX_SAMPLES: usize = 120;
const MAX_PROCESSES: usize = 128;
const STOP: &str = "/run/ultra-escritorio/medicion.stop";

fn text(path: &Path) -> String {
    fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}
fn field<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    s.lines().find_map(|line| {
        let (k, v) = line.split_once(':')?;
        (k == key).then(|| v.split_whitespace().next()).flatten()
    })
}
fn number(s: &str, key: &str) -> Option<u64> {
    let v = field(s, key)?;
    if v.bytes().all(|b| b.is_ascii_digit()) {
        v.parse().ok()
    } else {
        None
    }
}
fn na(n: Option<u64>) -> String {
    n.map_or_else(|| "NA".into(), |n| n.to_string())
}

fn memory(s: &str) -> String {
    let total = number(s, "MemTotal");
    let available = number(s, "MemAvailable");
    let used = total.zip(available).and_then(|(t, a)| t.checked_sub(a));
    format!(
        "RAM total_kB={} disponible_kB={} usada_estimada_kB={} swap_total_kB={} swap_libre_kB={}",
        na(total),
        na(available),
        na(used),
        na(number(s, "SwapTotal")),
        na(number(s, "SwapFree"))
    )
}

#[derive(Default)]
struct Totals {
    count: usize,
    measured: usize,
    truncated: bool,
    rss: u64,
    pss: u64,
}
impl Totals {
    fn line(&self) -> String {
        format!("UID1000 procesos={} medidos={} truncado={} rss_suma_parcial_kB={} pss_suma_parcial_kB={}",
            self.count,self.measured,u8::from(self.truncated),self.rss,self.pss)
    }
}
fn processes(proc: &Path, out: &mut impl Write) -> io::Result<Totals> {
    let mut pids: Vec<_> = fs::read_dir(proc)?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            (!name.is_empty() && name.bytes().all(|b| b.is_ascii_digit())).then_some(name)
        })
        .collect();
    // Match Bash's glob order; cap includes records whose PSS is unavailable.
    pids.sort_unstable();
    let mut totals = Totals::default();
    for pid in pids {
        let path = proc.join(&pid);
        let status = text(&path.join("status"));
        if number(&status, "Uid") != Some(1000) {
            continue;
        }
        if totals.count >= MAX_PROCESSES {
            totals.truncated = true;
            break;
        }
        totals.count += 1;
        let name = field(&status, "Name").unwrap_or("NA");
        let smaps = text(&path.join("smaps_rollup"));
        let rss = number(&smaps, "Rss");
        let pss = number(&smaps, "Pss");
        if let (Some(r), Some(p)) = (rss, pss) {
            totals.measured += 1;
            totals.rss = totals.rss.saturating_add(r);
            totals.pss = totals.pss.saturating_add(p);
        }
        writeln!(
            out,
            "PROCESO pid={pid} nombre={name} rss_kB={} pss_kB={}",
            na(rss),
            na(pss)
        )?;
    }
    writeln!(out, "{}", totals.line())?;
    Ok(totals)
}

fn query(program: &str, args: &[&str]) -> Command {
    let mut c = Command::new("/usr/bin/setpriv");
    c.args([
        "--reuid=ultra",
        "--regid=ultra",
        "--init-groups",
        "--no-new-privs",
        "--inh-caps=-all",
        "--ambient-caps=-all",
        "--bounding-set=-all",
        "/usr/bin/env",
        "-i",
        "HOME=/home/ultra",
        "XDG_RUNTIME_DIR=/run/user/1000",
        "PATH=/usr/bin",
        "LANG=C",
        "/usr/bin/timeout",
        "-k",
        "1",
        "2",
        program,
    ])
    .args(args);
    c
}
fn succeeds(c: &mut Command) -> bool {
    c.status().is_ok_and(|s| s.success())
}
fn char_device(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        fs::metadata(path).is_ok_and(|m| m.file_type().is_char_device())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}
fn gpu(mode: &str) -> String {
    if mode != "nvidia"
        || !["/dev/nvidia0", "/dev/nvidiactl", "/dev/nvidia-modeset"]
            .iter()
            .all(|p| char_device(Path::new(p)))
    {
        return "GPU NA modo_software_o_nodos_ausentes".into();
    }
    match query("/usr/bin/nvidia-smi",&[
        "--query-gpu=uuid,pci.bus_id,memory.total,memory.used,utilization.gpu,temperature.gpu,power.draw",
        "--format=csv,noheader,nounits"]).stderr(Stdio::null()).output(){
        Ok(o) if o.status.success()=>format!("GPU {}",String::from_utf8_lossy(&o.stdout).trim_end_matches('\n')),
        _=>"GPU NA consulta_fallida_o_timeout".into(),
    }
}
// Merge stderr only after privilege drop; close the pipe at the historic head -c limit.
fn hyprctl(verb: &str, max: u64) -> io::Result<()> {
    let mut child = query(
        "/usr/bin/bash",
        &[
            "-c",
            "exec \"$@\" 2>&1",
            "ultra-medicion",
            "/usr/bin/hyprctl",
            "-i",
            "0",
            verb,
        ],
    )
    .stdout(Stdio::piped())
    .spawn()?;
    let result = if let Some(pipe) = child.stdout.take() {
        let mut out = io::stdout().lock();
        io::copy(&mut pipe.take(max), &mut out).and_then(|_| out.flush())
    } else {
        Ok(())
    };
    let _ = child.wait();
    result
}
fn mode_args(args: &[String]) -> Option<(&str, bool)> {
    let mode = args
        .first()
        .map(String::as_str)
        .filter(|x| !x.is_empty())
        .unwrap_or("software");
    let once = args.get(1).map(String::as_str).unwrap_or("");
    if !matches!(mode, "software" | "nvidia") || !matches!(once, "" | "--once") {
        return None;
    }
    Some((mode, once == "--once"))
}
fn main_loop(mode: &str, once: bool) -> io::Result<()> {
    let proc = Path::new("/proc");
    let stop = Path::new(STOP);
    let kernel = Command::new("/usr/bin/uname")
        .arg("-r")
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim_end_matches('\n')
                .to_owned()
        })
        .unwrap_or_else(|| "NA".into());
    println!("ULTRA MEDICION v1");
    println!("kernel={kernel} modo={mode} intervalo_minimo_s=5 limite_muestras={MAX_SAMPLES}");
    println!("RAM: kB; usada_estimada=MemTotal-MemAvailable. UID 1000: maximo 128 procesos, no solo compositor.");
    println!("RSS comparte paginas; no sumar RSS como RAM exclusiva. PSS reparte paginas compartidas. NA no significa cero.");
    println!("GPU CSV: uuid,pci.bus_id,memory.total_MiB,memory.used_MiB,utilization.gpu_pct,temperature.gpu_C,power.draw_W");
    if !stop.exists()
        && !succeeds(&mut query(
            "/usr/local/libexec/ultra-medir-recursos",
            &["--inventario"],
        ))
    {
        println!("INVENTARIO NA consulta_fallida_o_timeout");
    }
    let mut completed = 0;
    for sample in 0..MAX_SAMPLES {
        if stop.exists() {
            break;
        }
        completed += 1;
        let _ = Command::new("/usr/bin/date")
            .args(["-u", "+muestra_utc=%Y-%m-%dT%H:%M:%SZ"])
            .status();
        println!("{}", memory(&text(&proc.join("meminfo"))));
        println!(
            "CPU_contadores {}",
            text(&proc.join("stat")).lines().next().unwrap_or("")
        );
        if !succeeds(&mut query("/usr/local/libexec/ultra-medir-recursos", &[])) {
            println!("RECURSOS NA consulta_fallida_o_timeout");
        }
        if !succeeds(&mut query("/usr/local/libexec/ultra-red-contadores", &[])) {
            println!("RED NA consulta_fallida_o_timeout");
        }
        // Native reads: don't interpret every procfs line through the shell.
        {
            let mut out = io::stdout().lock();
            if let Err(error) = processes(proc, &mut out) {
                eprintln!("ULTRA MEDICION procfs: {error}");
                writeln!(out, "{}", Totals::default().line())?;
            }
            out.flush()?;
        }
        println!("{}", gpu(mode));
        if sample == 3 {
            println!("[HYPRLAND sistema y monitores; consulta UID1000]");
            for (verb, limit) in [("systeminfo", 16384), ("monitors", 8192)] {
                if let Err(error) = hyprctl(verb, limit) {
                    eprintln!("HYPRLAND {verb}: {error}");
                }
            }
            println!("\n[/HYPRLAND]");
        }
        if once {
            break;
        }
        for _ in 0..5 {
            if stop.exists() {
                break;
            }
            thread::sleep(Duration::from_secs(1));
        }
    }
    println!("fin_medicion muestras={completed}");
    Ok(())
}
fn main() {
    // Same root guard as historical id -u; no environment/test override.
    if !Command::new("/usr/bin/id")
        .arg("-u")
        .output()
        .is_ok_and(|o| o.status.success() && o.stdout == b"0\n")
    {
        std::process::exit(1);
    }
    let args: Vec<String> = env::args().skip(1).collect();
    let Some((mode, once)) = mode_args(&args) else {
        std::process::exit(2)
    };
    if let Err(error) = main_loop(mode, once) {
        eprintln!("ULTRA MEDICION: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = env::temp_dir().join(format!(
                "ultra-medicion-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn process(&self, pid: u32, uid: u32, rss: Option<u64>, pss: Option<u64>) {
            let dir = self.0.join(pid.to_string());
            fs::create_dir(&dir).unwrap();
            fs::write(
                dir.join("status"),
                format!("Name:\tapp{pid}\nUid:\t{uid} {uid} {uid} {uid}\n"),
            )
            .unwrap();
            if rss.is_some() || pss.is_some() {
                fs::write(
                    dir.join("smaps_rollup"),
                    format!("Rss: {} kB\nPss: {} kB\n", na(rss), na(pss)),
                )
                .unwrap();
            }
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn memory_schema_and_missing_data() {
        assert_eq!(memory("MemTotal: 8192 kB\nMemAvailable: 6144 kB\nSwapTotal: 1024 kB\nSwapFree: 512 kB\n"),
            "RAM total_kB=8192 disponible_kB=6144 usada_estimada_kB=2048 swap_total_kB=1024 swap_libre_kB=512");
        assert!(memory("MemTotal: 8192 kB\n").contains("usada_estimada_kB=NA"));
        assert!(memory("MemTotal: 1 kB\nMemAvailable: 2 kB\n").contains("usada_estimada_kB=NA"));
    }
    #[test]
    fn uid_and_partial_pss() {
        let f = Fixture::new();
        f.process(10, 1000, Some(120), Some(80));
        f.process(11, 1000, Some(100), Some(40));
        f.process(12, 1000, None, None);
        f.process(13, 1001, Some(9999), Some(9999));
        f.process(14, 1000, Some(200), None);
        let mut out = Vec::new();
        processes(&f.0, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(!text.contains("pid=13 "));
        assert!(text.contains("pid=12 nombre=app12 rss_kB=NA pss_kB=NA"));
        assert!(text.contains("pid=14 nombre=app14 rss_kB=200 pss_kB=NA"));
        assert!(text.contains(
            "procesos=4 medidos=2 truncado=0 rss_suma_parcial_kB=220 pss_suma_parcial_kB=120"
        ));
    }
    #[test]
    fn bounded_processes() {
        let f = Fixture::new();
        for pid in 100..240 {
            f.process(pid, 1000, Some(4), Some(4));
        }
        let total = processes(&f.0, &mut Vec::new()).unwrap();
        assert_eq!(total.count, MAX_PROCESSES);
        assert!(total.truncated);
        assert_eq!(total.rss, 512);
    }
    #[test]
    fn invocation_and_gpu_guard() {
        assert_eq!(mode_args(&[]), Some(("software", false)));
        assert_eq!(
            mode_args(&["nvidia".into(), "--once".into()]),
            Some(("nvidia", true))
        );
        assert_eq!(mode_args(&["invalid".into()]), None);
        assert_eq!(mode_args(&["software".into(), "--bad".into()]), None);
        assert_eq!(gpu("software"), "GPU NA modo_software_o_nodos_ausentes");
    }
}

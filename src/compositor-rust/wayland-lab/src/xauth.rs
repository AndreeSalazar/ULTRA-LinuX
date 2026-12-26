// SPDX-License-Identifier: GPL-2.0-only
//! Private per-lab Xauthority and Rust exec wrapper for Smithay 0.7 XWayland.
use super::Result;
use std::{
    ffi::{OsStr, OsString},
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    os::unix::{
        fs::{symlink, DirBuilderExt, MetadataExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Command,
};
pub const DISPLAY: u32 = 90;
pub const PROTOCOL: &[u8] = b"MIT-MAGIC-COOKIE-1";
const DIR: &str = "grafito-xauth";
const FILE: &str = "Xauthority";
const READY: &str = "ready";
const LAUNCHER: &str = "Xwayland";

pub struct AuthSession {
    dir: PathBuf,
    cookie: [u8; 16],
    file_created: bool,
    launcher_created: bool,
    ready_created: bool,
}
fn private_dir(path: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_dir() || m.mode() & 0o077 != 0 || m.uid() != rustix::process::geteuid().as_raw() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "runtime directory must be private and owned by current uid",
        ));
    }
    Ok(())
}
fn private_file(path: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_file() || m.mode() & 0o077 != 0 || m.uid() != rustix::process::geteuid().as_raw() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "invalid private Xauthority",
        ));
    }
    Ok(())
}
fn authority_encode(display: u32, cookie: &[u8; 16]) -> Vec<u8> {
    fn field(out: &mut Vec<u8>, data: &[u8]) {
        out.extend_from_slice(&(data.len() as u16).to_be_bytes());
        out.extend_from_slice(data);
    }
    let mut out = Vec::with_capacity(64);
    // FamilyWild allows only this per-session cookie for the named display,
    // independent of local hostname. Transport is restricted separately.
    out.extend_from_slice(&65535u16.to_be_bytes());
    field(&mut out, b"");
    field(&mut out, display.to_string().as_bytes());
    field(&mut out, PROTOCOL);
    field(&mut out, cookie);
    out
}
impl AuthSession {
    pub fn prepare(runtime: &Path, launcher: Option<&Path>) -> Result<Self> {
        private_dir(runtime)?;
        let executable = match launcher {
            Some(path) if path.is_absolute() && path.is_file() => path.to_path_buf(),
            Some(_) => return Err("invalid XWayland launcher path".into()),
            None => std::env::current_exe()?,
        };
        let dir = runtime.join(DIR);
        let mut builder = DirBuilder::new();
        builder.mode(0o700).create(&dir)?;
        let mut auth = Self {
            dir,
            cookie: [0; 16],
            file_created: false,
            launcher_created: false,
            ready_created: false,
        };
        getrandom::fill(&mut auth.cookie)
            .map_err(|e| io::Error::other(format!("Xauthority randomness: {e}")))?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(auth.file())?;
        auth.file_created = true;
        file.write_all(&authority_encode(DISPLAY, &auth.cookie))?;
        file.sync_all()?;
        private_file(&auth.file())?;
        // Smithay invokes "Xwayland" through PATH. This private symlink
        // invokes our own Rust binary solely as an exec wrapper, no shell.
        symlink(executable, auth.dir.join(LAUNCHER))?;
        auth.launcher_created = true;
        Ok(auth)
    }
    pub fn file(&self) -> PathBuf {
        self.dir.join(FILE)
    }
    pub fn path_env(&self) -> Result<OsString> {
        Ok(std::env::join_paths([
            self.dir.as_path(),
            Path::new("/usr/bin"),
            Path::new("/bin"),
        ])?)
    }
    /// Publish availability only after the authenticated XWM and close worker are ready.
    pub fn publish_ready(&mut self) -> Result<()> {
        let path = self.dir.join(READY);
        let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
        self.ready_created = true;
        writeln!(file, ":{}", DISPLAY)?;
        file.sync_all()?;
        private_file(&path)?;
        Ok(())
    }
    pub fn cookie(&self) -> [u8; 16] {
        self.cookie
    }
}
impl Drop for AuthSession {
    fn drop(&mut self) {
        // Exact filenames created by this instance; never recursively delete.
        if self.ready_created {
            let _ = fs::remove_file(self.dir.join(READY));
        }
        if self.launcher_created {
            let _ = fs::remove_file(self.dir.join(LAUNCHER));
        }
        if self.file_created {
            let _ = fs::remove_file(self.file());
        }
        let _ = fs::remove_dir(&self.dir);
    }
}
pub fn is_launcher() -> bool {
    std::env::args_os()
        .next()
        .as_deref()
        .and_then(|p| Path::new(p).file_name())
        == Some(OsStr::new(LAUNCHER))
}
fn valid_args(args: &[OsString]) -> bool {
    let Some(first) = args.first().and_then(|a| a.to_str()) else {
        return false;
    };
    if first != format!(":{DISPLAY}") {
        return false;
    }
    let mut i = 1;
    let (mut wm, mut displayfd, mut listen, mut rootless) = (false, false, false, false);
    while i < args.len() {
        match args[i].to_str() {
            Some("-rootless") => {
                rootless = true;
                i += 1;
            }
            Some("-verbose" | "-terminate") => i += 1,
            Some("-wm" | "-displayfd" | "-listenfd") => {
                let flag = args[i].to_str().unwrap_or_default();
                if args
                    .get(i + 1)
                    .and_then(|a| a.to_str())
                    .and_then(|s| s.parse::<u32>().ok())
                    .is_none()
                {
                    return false;
                }
                match flag {
                    "-wm" => {
                        if wm {
                            return false;
                        }
                        wm = true;
                    }
                    "-displayfd" => {
                        if displayfd {
                            return false;
                        }
                        displayfd = true;
                    }
                    _ => listen = true,
                }
                i += 2;
            }
            _ => return false,
        }
    }
    wm && displayfd && listen && rootless
}
pub fn launch() -> Result<()> {
    if std::env::var("GRAFITO_X11_LAUNCH").as_deref() != Ok("1") {
        return Err("private XWayland launcher requires explicit session".into());
    }
    let runtime =
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("private runtime required")?);
    let dir = runtime.join(DIR);
    private_dir(&runtime)?;
    private_dir(&dir)?;
    let file = dir.join(FILE);
    private_file(&file)?;
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !valid_args(&args) {
        return Err("unexpected XWayland launch arguments".into());
    }
    let error = Command::new("/usr/bin/Xwayland")
        .arg("-auth")
        .arg(&file)
        .args(["-nolisten", "tcp"])
        .args(args)
        .env_remove("GRAFITO_X11_LAUNCH")
        .exec();
    Err(error.into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authority_is_display_specific_and_big_endian() {
        let bytes = authority_encode(DISPLAY, &[0x42; 16]);
        assert_eq!(&bytes[..8], &[255, 255, 0, 0, 0, 2, b'9', b'0']);
        assert_eq!(&bytes[8..10], &(PROTOCOL.len() as u16).to_be_bytes());
        assert_eq!(&bytes[10..10 + PROTOCOL.len()], PROTOCOL);
        assert_eq!(
            &bytes[bytes.len() - 18..bytes.len() - 16],
            &16u16.to_be_bytes()
        );
        assert_eq!(&bytes[bytes.len() - 16..], &[0x42; 16]);
    }
    #[test]
    fn launch_arguments_are_bounded() {
        let args = [
            ":90",
            "-verbose",
            "-rootless",
            "-terminate",
            "-wm",
            "3",
            "-displayfd",
            "4",
            "-listenfd",
            "5",
        ]
        .map(OsString::from);
        assert!(valid_args(&args));
        let mut bad = args.to_vec();
        bad.push("-ac".into());
        assert!(!valid_args(&bad));
        let mut bad = args.to_vec();
        bad[0] = ":0".into();
        assert!(!valid_args(&bad));
        let mut bad = args.to_vec();
        bad[5] = "nonnumeric".into();
        assert!(!valid_args(&bad));
    }
    #[test]
    fn auth_file_private_unique_and_cleanup() {
        let root = std::env::temp_dir().join(format!("grafito-auth-test-{}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&root).unwrap();
        {
            let mut auth = AuthSession::prepare(&root, None).unwrap();
            assert!(!auth.dir.join(READY).exists());
            auth.publish_ready().unwrap();
            assert_eq!(fs::read_to_string(auth.dir.join(READY)).unwrap(), ":90\n");
            assert_eq!(fs::symlink_metadata(auth.dir.join(READY)).unwrap().mode() & 0o777, 0o600);
            let mode = fs::symlink_metadata(auth.file()).unwrap().mode() & 0o777;
            assert_eq!(mode, 0o600);
            assert!(AuthSession::prepare(&root, None).is_err());
            assert!(fs::symlink_metadata(auth.dir.join(LAUNCHER))
                .unwrap()
                .file_type()
                .is_symlink());
        }
        assert!(!root.join(DIR).exists());
        fs::remove_dir(&root).unwrap();
    }
}

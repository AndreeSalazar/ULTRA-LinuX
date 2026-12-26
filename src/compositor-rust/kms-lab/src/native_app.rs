// SPDX-License-Identifier: GPL-2.0-only
//! Own only the explicit child of the bounded session, never kill other processes.
use crate::Res;
use std::{
    path::Path,
    process::{Child, Command, Stdio},
};
pub struct App(Child);
impl Drop for App {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
pub fn launch() -> Res<App> {
    let path = std::env::var_os("GRAFITO_CLIENT").ok_or("native client path missing")?;
    let path = Path::new(&path);
    if path.file_name().and_then(|n| n.to_str()) != Some("native-editor.py")
        || !path.is_absolute()
        || !path.is_file()
    {
        return Err("invalid native editor path".into());
    }
    let child = Command::new("/usr/bin/python")
        .arg(path)
        .env("WAYLAND_DISPLAY", "grafito-live")
        .env("GDK_BACKEND", "wayland")
        .env("GSK_RENDERER", "cairo")
        .env_remove("DISPLAY")
        .stdin(Stdio::null())
        .spawn()?;
    println!("GRAFITO_NATIVE_EDITOR_STARTED");
    Ok(App(child))
}

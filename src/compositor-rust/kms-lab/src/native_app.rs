// SPDX-License-Identifier: GPL-2.0-only
//! Own only the explicit child of the bounded session, never kill other processes.
use crate::Res;
use std::{
    path::Path,
    process::{Child, Command, Stdio},
};
pub struct App(Child);
impl App{fn finished(&mut self)->bool{self.0.try_wait().ok().flatten().is_some()}}
impl Drop for App {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
pub fn launch() -> Res<App> { launch_kind("editor","","") }
fn launch_kind(kind:&str, mode:&str, modes:&str) -> Res<App> {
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
        .arg(kind)
        .env("GRAFITO_ACTUAL_MODE",mode)
        .env("GRAFITO_AVAILABLE_MODES",modes)
        .env("WAYLAND_DISPLAY", "grafito-live")
        .env("GDK_BACKEND", "wayland")
        .env("GSK_RENDERER", "cairo")
        .env_remove("DISPLAY")
        .stdin(Stdio::null())
        .spawn()?;
    println!("GRAFITO_NATIVE_APP_STARTED kind={kind}");
    Ok(App(child))
}

/// Only the explicitly allowed applications, no shell interpolation or execution of arbitrary paths.
pub struct AppSet{children:Vec<App>,mode:String,modes:String}
impl AppSet{
    pub fn new(mode:String,modes:String)->Res<Self>{Ok(Self{children:vec![launch()?],mode,modes})}
    pub fn update(&mut self,flags:u8){
        self.children.retain_mut(|c|!c.finished());
        if flags&1!=0&&self.children.len()<4{match launch(){Ok(a)=>self.children.push(a),Err(e)=>eprintln!("GRAFITO_EDITOR_LAUNCH_FAIL {e}")}}
        for (bit,kind) in [(4,"terminal"),(8,"settings")] {
            if flags&bit!=0&&self.children.len()<4 {
                match launch_kind(kind,&self.mode,&self.modes){Ok(a)=>self.children.push(a),Err(e)=>eprintln!("GRAFITO_APP_LAUNCH_FAIL {kind}: {e}")}
            }
        }
        if flags&2!=0&&self.children.len()<4{
            match Command::new("/usr/local/bin/ultra-archivos").env("WAYLAND_DISPLAY","grafito-live").env("GDK_BACKEND","wayland").env("GSK_RENDERER","cairo").env_remove("DISPLAY").stdin(Stdio::null()).spawn(){
                Ok(c)=>{println!("GRAFITO_FILES_STARTED");self.children.push(App(c));}
                Err(e)=>eprintln!("GRAFITO_FILES_LAUNCH_FAIL {e}")
            }
        }
    }
}

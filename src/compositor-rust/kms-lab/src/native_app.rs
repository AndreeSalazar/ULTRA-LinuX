// SPDX-License-Identifier: GPL-2.0-only
//! Own only the explicit child of the bounded session, never kill other processes.
use crate::Res;
use std::{
    path::{Path,PathBuf},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
};
pub struct App(Child);
fn owned_spawn(c:&mut Command)->std::io::Result<App>{c.process_group(0).spawn().map(App)}
impl App{fn finished(&mut self)->bool{self.0.try_wait().ok().flatten().is_some()}}
impl Drop for App {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            // A live, unreaped child PID cannot have been recycled. Only signal
            // the private group we created for that application.
            let pid=self.0.id() as i32;
            if unsafe{libc::getpgid(pid)}==pid{unsafe{libc::kill(-pid,libc::SIGKILL);}}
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
    let child = owned_spawn(Command::new("/usr/bin/python")
        .arg(path)
        .arg(kind)
        .env("GRAFITO_ACTUAL_MODE",mode)
        .env("GRAFITO_AVAILABLE_MODES",modes)
        .env("WAYLAND_DISPLAY", "grafito-live")
        .env("GDK_BACKEND", "wayland")
        .env("GSK_RENDERER", "cairo")
        .env_remove("DISPLAY")
        .stdin(Stdio::null()))?;
    println!("GRAFITO_NATIVE_APP_STARTED kind={kind}");
    Ok(child)
}

/// Only the explicitly allowed applications, no shell interpolation or execution of arbitrary paths.
pub struct AppSet{children:Vec<App>,audio:Vec<App>,mode:String,modes:String,accelerated:bool}
fn audio_start()->Vec<App>{
    let mut children=Vec::new();
    let Some(runtime)=std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else{return children;};
    // Only this private Grafito runtime (not an already running audio server).
    if runtime.join("pipewire-0").exists(){return children;}
    for bin in ["/usr/bin/pipewire","/usr/bin/wireplumber","/usr/bin/pipewire-pulse"]{
        if !Path::new(bin).is_file(){eprintln!("GRAFITO_AUDIO_MISSING {bin}");continue;}
        match owned_spawn(Command::new(bin).stdin(Stdio::null())){Ok(a)=>children.push(a),Err(e)=>{eprintln!("GRAFITO_AUDIO_START_FAIL {bin}: {e}");continue;}}
        if bin.ends_with("/pipewire"){
            for _ in 0..40{if runtime.join("pipewire-0").exists(){break;}std::thread::sleep(std::time::Duration::from_millis(25));}
            if !runtime.join("pipewire-0").exists(){eprintln!("GRAFITO_AUDIO_SOCKET_UNAVAILABLE");break;}
        }
    }
    println!("GRAFITO_AUDIO_PROCESSES count={} socket={}",children.len(),runtime.join("pipewire-0").exists());
    children
}
fn browser()->Res<App>{
    let exe=["/opt/brave/brave","/usr/bin/brave","/usr/bin/brave-browser","/opt/brave-bin/brave"].into_iter().find(|p|Path::new(p).is_file()).ok_or("Brave executable unavailable")?;
    let runtime=std::env::var_os("XDG_RUNTIME_DIR").ok_or("private runtime missing")?;
    let path=PathBuf::from(runtime).join("brave-test");
    let mut cmd=Command::new(exe);
    cmd.arg("--ozone-platform=wayland").arg("--no-first-run").arg("--no-default-browser-check").arg(format!("--user-data-dir={}",path.display())).arg("file:///etc/ultra/inicio.html").env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY").stdin(Stdio::null());
    let app=owned_spawn(&mut cmd)?;
    println!("GRAFITO_BRAVE_STARTED scope=isolated_profile");
    Ok(app)
}
impl AppSet{
    pub fn new(mode:String,modes:String,accelerated:bool,persistent:bool)->Res<Self>{let audio=if persistent{audio_start()}else{vec![]};Ok(Self{children:vec![launch()?],audio,mode,modes,accelerated})}
    pub fn update(&mut self,flags:u8){
        self.children.retain_mut(|c|!c.finished());
        self.audio.retain_mut(|c|!c.finished());
        if flags&1!=0&&self.children.len()<4{match launch(){Ok(a)=>self.children.push(a),Err(e)=>eprintln!("GRAFITO_EDITOR_LAUNCH_FAIL {e}")}}
        for (bit,kind) in [(4,"terminal"),(8,"settings"),(16,"browser"),(32,"monitor")] {
            if flags&bit!=0&&self.children.len()<4 {
                let result=if kind=="terminal"&&self.accelerated {
                    owned_spawn(Command::new("/usr/bin/alacritty").env("WAYLAND_DISPLAY","grafito-live").env("WINIT_UNIX_BACKEND","wayland").env_remove("DISPLAY").stdin(Stdio::null())).map_err(Into::into)
                }else if kind=="browser"&&self.accelerated {browser()}
                else if kind=="browser" {launch_kind("browser-unavailable",&self.mode,&self.modes)}
                else{launch_kind(kind,&self.mode,&self.modes)};
                match result{Ok(a)=>self.children.push(a),Err(e)=>eprintln!("GRAFITO_APP_LAUNCH_FAIL {kind}: {e}")}
            }
        }
        if flags&2!=0&&self.children.len()<4{
            match owned_spawn(Command::new("/usr/local/bin/ultra-archivos").env("WAYLAND_DISPLAY","grafito-live").env("GDK_BACKEND","wayland").env("GSK_RENDERER","cairo").env_remove("DISPLAY").stdin(Stdio::null())){
                Ok(c)=>{println!("GRAFITO_FILES_STARTED");self.children.push(c);}
                Err(e)=>eprintln!("GRAFITO_FILES_LAUNCH_FAIL {e}")
            }
        }
    }
}

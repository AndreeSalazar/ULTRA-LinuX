// SPDX-License-Identifier: GPL-2.0-only
//! Own only the explicit child of the bounded session, never kill other processes.
use crate::Res;
use std::{
    os::unix::net::UnixDatagram,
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
        .env("GRAFITO_COMPOSITOR_PID",std::process::id().to_string())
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
pub struct AppSet{children:Vec<App>,settings:Option<App>,audio:Vec<App>,mode:String,modes:String,accelerated:bool,actions:Option<UnixDatagram>,
    #[cfg(feature="xwayland")] steam:Option<App>,
}
fn audio_start()->Vec<App>{
    let mut children=Vec::new();
    let Some(runtime)=std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else{return children;};
    // Only this private Grafito runtime (not an already running audio server).
    if runtime.join("pipewire-0").exists(){return children;}
    // Same secret service as the existing ULTRA desktop: let the owner
    // unlock an encrypted keyring normally; never supply a password.
    if Path::new("/usr/bin/gnome-keyring-daemon").is_file(){
        match owned_spawn(Command::new("/usr/bin/gnome-keyring-daemon").args(["--start","--foreground","--components=secrets"]).env("WAYLAND_DISPLAY","grafito-live").env("GDK_BACKEND","wayland").stdin(Stdio::null())){
            Ok(a)=>{children.push(a);println!("GRAFITO_KEYRING_STARTED");}
            Err(e)=>eprintln!("GRAFITO_KEYRING_UNAVAILABLE {e}"),
        }
    }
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
    let home=std::env::var_os("HOME").map(PathBuf::from).ok_or("HOME missing")?;
    // Use ULTRA's own per-user browser wrapper and existing encrypted profile.
    // It checks persistent home space and the Secret Service; never silently
    // fall back to a temporary profile or weaken the Chromium sandbox.
    if home!=Path::new("/juegos/usuarios/ultra"){return Err("persistent ULTRA home unavailable; browser profile not opened".into());}
    let exe="/usr/local/bin/ultra-brave";
    if !Path::new(exe).is_file(){return Err("ULTRA Brave wrapper unavailable".into());}
    let app=owned_spawn(Command::new(exe).env("WAYLAND_DISPLAY","grafito-live").env("GDK_BACKEND","wayland").env_remove("DISPLAY").stdin(Stdio::null()))?;
    println!("GRAFITO_BRAVE_STARTED scope=existing_ultra_profile");
    Ok(app)
}

impl AppSet{
    pub fn new(mode:String,modes:String,accelerated:bool,persistent:bool)->Res<Self>{
        let audio=if persistent{audio_start()}else{vec![]};
        let actions=if persistent{
            let root=PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("runtime missing")?);
            match UnixDatagram::bind(root.join("grafito-actions")).and_then(|s|{s.set_nonblocking(true)?;Ok(s)}){Ok(s)=>Some(s),Err(e)=>{eprintln!("GRAFITO_LAUNCHER_IPC_UNAVAILABLE {e}");None}}
        }else{None};
        Ok(Self{children:if persistent{vec![]}else{vec![launch()?]},settings:None,audio,mode,modes,accelerated,actions,
            #[cfg(feature="xwayland")] steam:None,
        })
    }
    pub fn requests(&self)->(u16,Option<u8>){
        let mut flags=0;let mut workspace=None;
        if let Some(s)=&self.actions{
            for _ in 0..8 {let mut b=[0u8;2];match s.recv(&mut b){
                Ok(1)=>match b[0]{1..=8=>flags|=1u16<<(b[0]-1),0x40=>flags|=4096,0x41=>flags|=8192,0x80..=0x88=>workspace=Some(b[0]-0x80),_=>{}},
                Ok(_)=>{},Err(_)=>break,
            }}
        }
        (flags,workspace)
    }
    #[cfg(feature="xwayland")]
    pub fn steam_running(&self)->bool {self.steam.is_some()}
    #[cfg(feature="xwayland")]
    pub fn launch_steam(&mut self,display:&str,auth:&Path)->Res<()>{
        if self.steam.is_some(){return Ok(());}
        if std::env::var_os("HOME").map(PathBuf::from).as_deref()!=Some(Path::new("/juegos/usuarios/ultra")){
            return Err("persistent ULTRA home required; Steam not launched".into());
        }
        let path=Path::new("/usr/bin/steam");
        if !path.is_file(){return Err("Steam not installed".into());}
        self.steam=Some(owned_spawn(Command::new(path).env("DISPLAY",display).env("XAUTHORITY",auth)
            .env("WAYLAND_DISPLAY","grafito-live").stdin(Stdio::null()))?);
        println!("GRAFITO_STEAM_LAUNCH scope=xwayland_candidate");
        Ok(())
    }
    pub fn update(&mut self,flags:u16){
        #[cfg(feature="xwayland")]
        if self.steam.as_mut().is_some_and(|a|a.finished()){self.steam=None;}
        self.children.retain_mut(|c|!c.finished());
        self.audio.retain_mut(|c|!c.finished());
        if self.settings.as_mut().is_some_and(|a|a.finished()){self.settings=None;}
        if flags&8!=0{
            // While settings is still starting, ignore repeated keyboard/dock launches.
            // Mapped settings is focused by NativeSession, rather than spawning again.
            if self.settings.is_none()&&self.children.len()+usize::from(self.settings.is_some())<8{
                match launch_kind("settings",&self.mode,&self.modes){
                    Ok(a)=>{self.settings=Some(a);println!("GRAFITO_SETTINGS_SINGLETON_STARTED");}
                    Err(e)=>eprintln!("GRAFITO_SETTINGS_LAUNCH_FAIL {e}")
                }
            }
        }
        if flags&1!=0&&self.children.len()+usize::from(self.settings.is_some())<8{match launch(){Ok(a)=>self.children.push(a),Err(e)=>eprintln!("GRAFITO_EDITOR_LAUNCH_FAIL {e}")}}
        for (bit,kind) in [(4,"terminal"),(16,"browser"),(32,"monitor"),(64,"launcher"),(128,"help"),(256,"overview"),(4096,"emoji")] {
            if flags&bit!=0&&self.children.len()+usize::from(self.settings.is_some())<8 {
                let result=if kind=="terminal"&&self.accelerated {
                    owned_spawn(Command::new("/usr/local/bin/ultra-terminal").env("WAYLAND_DISPLAY","grafito-live").env("WINIT_UNIX_BACKEND","wayland").env_remove("DISPLAY").stdin(Stdio::null())).map_err(Into::into)
                }else if kind=="help"&&self.accelerated {
                    owned_spawn(Command::new("/usr/local/bin/ultra-terminal").arg("--ayuda").env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY").stdin(Stdio::null())).map_err(Into::into)
                }else if kind=="browser"&&self.accelerated {browser()}
                else if kind=="browser" {launch_kind("browser-unavailable",&self.mode,&self.modes)}
                else{launch_kind(kind,&self.mode,&self.modes)};
                match result{Ok(a)=>self.children.push(a),Err(e)=>eprintln!("GRAFITO_APP_LAUNCH_FAIL {kind}: {e}")}
            }
        }
        for (bit,args) in [(512,&["set-volume","-l","5","@DEFAULT_AUDIO_SINK@","5%+"][..]),(1024,&["set-volume","@DEFAULT_AUDIO_SINK@","5%-"][..]),(2048,&["set-mute","@DEFAULT_AUDIO_SINK@","toggle"][..])]{
            if flags&bit!=0&&self.audio.len()<8{
                if let Ok(a)=owned_spawn(Command::new("/usr/bin/timeout").arg("1s").arg("/usr/bin/wpctl").args(args).stdin(Stdio::null())){self.audio.push(a);}
            }
        }
        if flags&2!=0&&self.children.len()+usize::from(self.settings.is_some())<8{
            match owned_spawn(Command::new("/usr/local/bin/ultra-archivos").env("WAYLAND_DISPLAY","grafito-live").env("GDK_BACKEND","wayland").env("GSK_RENDERER","cairo").env_remove("DISPLAY").stdin(Stdio::null())){
                Ok(c)=>{println!("GRAFITO_FILES_STARTED");self.children.push(c);}
                Err(e)=>eprintln!("GRAFITO_FILES_LAUNCH_FAIL {e}")
            }
        }
    }
}

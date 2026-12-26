// SPDX-License-Identifier: GPL-2.0-only
//! Own only the explicit child of the bounded session, never kill other processes.
use crate::Res;
use std::{
    cell::Cell,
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
pub struct AppSet{children:Vec<App>,settings:Option<App>,audio:Vec<App>,mode:String,modes:String,accelerated:bool,actions:Option<UnixDatagram>,ipc_extra:Cell<u32>,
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
fn browser()->Res<App>{browser_at(None)}
fn browser_at(uri:Option<&str>)->Res<App>{
    let home=std::env::var_os("HOME").map(PathBuf::from).ok_or("HOME missing")?;
    // Use ULTRA's own per-user browser wrapper and existing encrypted profile.
    // It checks persistent home space and the Secret Service; never silently
    // fall back to a temporary profile or weaken the Chromium sandbox.
    if home!=Path::new("/juegos/usuarios/ultra"){return Err("persistent ULTRA home unavailable; browser profile not opened".into());}
    let exe="/usr/local/bin/ultra-brave";
    if !Path::new(exe).is_file(){return Err("ULTRA Brave wrapper unavailable".into());}
    let mut cmd=Command::new(exe);
    if let Some(uri)=uri{cmd.arg(uri);}
    let app=owned_spawn(cmd.env("WAYLAND_DISPLAY","grafito-live").env("GDK_BACKEND","wayland").env_remove("DISPLAY").stdin(Stdio::null()))?;
    println!("GRAFITO_BRAVE_STARTED scope=existing_ultra_profile");
    Ok(app)
}

/// Every extended action is a fixed executable and fixed arguments. Do not
/// evaluate shell strings, invoke hyprctl, or inherit an unrelated X display.
fn native_command(bin:&str,args:&[&str])->Res<App>{
    if !Path::new(bin).is_file(){return Err(format!("application missing: {bin}").into());}
    owned_spawn(Command::new(bin).args(args).env("WAYLAND_DISPLAY","grafito-live")
        .env("GDK_BACKEND","wayland").env("GSK_RENDERER","cairo")
        .env("WINIT_UNIX_BACKEND","wayland").env_remove("DISPLAY").env_remove("HYPRLAND_INSTANCE_SIGNATURE")
        .stdin(Stdio::null())).map_err(Into::into)
}
fn native_terminal(args:&[&str])->Res<App>{
    native_command("/usr/local/bin/ultra-terminal",args)
}
fn extended_command(code:u8)->Option<(&'static str,&'static [&'static str])>{
    Some(match code {
        0x50=>("/usr/local/bin/ultra-discord",&[]),
        0x51=>("/usr/local/bin/ultra-juegos",&["gog"]),
        0x52=>("/usr/local/bin/ultra-buscar-archivos",&[]),
        0x53=>("/usr/local/bin/ultra-archivos",&["--clasico"]),
        0x54=>("/usr/local/bin/ultra-carpetas",&[]),
        0x55=>("/usr/local/bin/ultra-espacio",&["panel"]),
        0x56=>("/usr/local/bin/ultra-usb",&["menu"]),
        0x57=>("/usr/local/bin/ultra-personal",&["abrir"]),
        0x59=>("/usr/local/bin/ultra-portapapeles",&["menu"]),
        0x5a=>("/usr/local/bin/ultra-energia",&["menu"]),
        0x5d=>("/usr/local/bin/ultra-sonido",&["panel"]),
        0x5e=>("/usr/bin/pavucontrol",&[]),
        0x5f=>("/usr/bin/makoctl",&["dismiss","-a"]),
        0x60=>("/usr/bin/makoctl",&["restore"]),
        0x61=>("/usr/local/bin/ultra-incidente",&["guardar"]),
        0x62=>("/usr/local/bin/ultra-diagnostico-juego",&["iniciar"]),
        0x63=>("/usr/local/bin/ultra-diagnostico-juego",&["marcar"]),
        0x66=>("/usr/local/bin/ultra-super",&["historial"]),
        0x68=>("/usr/local/bin/ultra-windows",&[]),
        _=>return None,
    })
}
impl AppSet{
    pub fn new(mode:String,modes:String,accelerated:bool,persistent:bool)->Res<Self>{
        let audio=if persistent{audio_start()}else{vec![]};
        let actions=if persistent{
            let root=PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("runtime missing")?);
            match UnixDatagram::bind(root.join("grafito-actions")).and_then(|s|{s.set_nonblocking(true)?;Ok(s)}){Ok(s)=>Some(s),Err(e)=>{eprintln!("GRAFITO_LAUNCHER_IPC_UNAVAILABLE {e}");None}}
        }else{None};
        Ok(Self{children:if persistent{vec![]}else{vec![launch()?]},settings:None,audio,mode,modes,accelerated,actions,ipc_extra:Cell::new(0),
            #[cfg(feature="xwayland")] steam:None,
        })
    }
    pub fn requests(&self)->(u16,Option<u8>){
        let mut flags=0;let mut workspace=None;
        if let Some(s)=&self.actions{
            for _ in 0..8 {let mut b=[0u8;2];match s.recv(&mut b){
                Ok(1)=>match b[0]{1..=8=>flags|=1u16<<(b[0]-1),0x40=>flags|=4096,0x41=>flags|=8192,0x42=>flags|=16384,0x50..=0x68=>self.ipc_extra.set(self.ipc_extra.get()|crate::native_input::shortcut_map::extra_bit(b[0])),0x80..=0x88=>workspace=Some(b[0]-0x80),_=>{}},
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
        let path=Path::new("/usr/local/bin/steam");
        if !path.is_file()||!Path::new("/usr/bin/steam").is_file(){return Err("ULTRA Steam wrapper or native client missing".into());}
        self.steam=Some(owned_spawn(Command::new(path).env("DISPLAY",display).env("XAUTHORITY",auth)
            .env("WAYLAND_DISPLAY","grafito-live").stdin(Stdio::null()))?);
        println!("GRAFITO_STEAM_LAUNCH scope=authenticated_xwayland_wrapper");
        Ok(())
    }
    pub fn take_extra(&self)->u32{self.ipc_extra.replace(0)}
    pub fn update_extra(&mut self,extras:u32){
        use crate::native_input::shortcut_map::{EXTRA_FIRST,EXTRA_LAST,extra_bit};
        self.children.retain_mut(|c|!c.finished());
        for code in EXTRA_FIRST..=EXTRA_LAST {
            if extras&extra_bit(code)==0{continue;}
            if self.children.len()+usize::from(self.settings.is_some())>=8{
                eprintln!("GRAFITO_SHORTCUT_CAPACITY code={code:#x}");break;
            }
            let result=match code{
                0x58 if self.accelerated=>browser_at(Some("brave://gpu")),
                0x58=>launch_kind("browser-unavailable",&self.mode,&self.modes),
                0x5b=>native_terminal(&["--title=ULTRA / Juegos en vivo","ultra-juegos-vivo","panel"]),
                0x5c=>native_terminal(&["--hold","/usr/local/bin/ultra-graficos","informe"]),
                0x64=>native_terminal(&["--title=ULTRA / Warframe diagnostico","ultra-diagnostico-juego","panel"]),
                0x65=>launch_kind("games",&self.mode,&self.modes),
                0x67=>native_terminal(&["--fullscreen","--title=ULTRA / Aplicaciones","ultra-aplicaciones"]),
                _=>match extended_command(code){Some((bin,args))=>native_command(bin,args),None=>continue},
            };
            match result{Ok(child)=>{self.children.push(child);println!("GRAFITO_GLOBAL_APP_STARTED code={code:#x}");},
                Err(e)=>eprintln!("GRAFITO_GLOBAL_APP_FAIL code={code:#x}: {e}")}
        }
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
        if flags&1!=0&&self.children.len()+usize::from(self.settings.is_some())<8{let result=if self.accelerated&&Path::new("/usr/bin/mousepad").is_file(){native_command("/usr/bin/mousepad",&[])}else{launch()};match result{Ok(a)=>self.children.push(a),Err(e)=>eprintln!("GRAFITO_EDITOR_LAUNCH_FAIL {e}")}}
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

#[cfg(test)]
mod shortcut_tests{
    use super::*;
    #[test]
    fn extended_app_dispatch_is_fixed_and_uses_real_wrappers(){
        assert_eq!(extended_command(0x51),Some(("/usr/local/bin/ultra-juegos",&["gog"][..])));
        assert_eq!(extended_command(0x50),Some(("/usr/local/bin/ultra-discord",&[][..])));
        assert_eq!(extended_command(0x53),Some(("/usr/local/bin/ultra-archivos",&["--clasico"][..])));
        assert!(extended_command(0x42).is_none());
        assert!(extended_command(0x65).is_none()); // native GTK games launcher
        for code in 0x50..=0x68{
            if let Some((bin,args))=extended_command(code){assert!(bin.starts_with("/usr/"));assert!(!args.contains(&"hyprctl"));}
        }
    }
}

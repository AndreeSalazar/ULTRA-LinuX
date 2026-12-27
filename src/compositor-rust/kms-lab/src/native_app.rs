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
        .env("GRAFITO_XWAYLAND_BUILT",if cfg!(feature="xwayland"){"1"}else{"0"})
        .env("GRAFITO_AVAILABLE_MODES",modes)
        .env("WAYLAND_DISPLAY", "grafito-live")
        .env("GDK_BACKEND", "wayland")
        .env("GSK_RENDERER", "cairo")
        .env_remove("DISPLAY")
        .stdin(Stdio::null()))?;
    println!("GRAFITO_NATIVE_APP_STARTED kind={kind}");
    Ok(child)
}

/// The history supervisor owns two separate watcher groups. Signal it normally
/// and give it time to reap both groups; App's immediate SIGKILL is inappropriate.
struct HistoryWatcher(Child);
impl HistoryWatcher {
    fn start()->Option<Self>{
        let bin=Path::new("/usr/local/bin/ultra-portapapeles-vigilar");
        if !bin.is_file(){eprintln!("GRAFITO_HISTORY_UNAVAILABLE");return None;}
        match Command::new(bin).env("WAYLAND_DISPLAY","grafito-live")
            .env_remove("DISPLAY").env_remove("HYPRLAND_INSTANCE_SIGNATURE")
            .stdin(Stdio::null()).process_group(0).spawn(){
            Ok(child)=>{println!("GRAFITO_HISTORY_STARTED");Some(Self(child))},
            Err(e)=>{eprintln!("GRAFITO_HISTORY_START_FAIL {e}");None},
        }
    }
    fn finished(&mut self)->bool{self.0.try_wait().ok().flatten().is_some()}
}
impl Drop for HistoryWatcher {
    fn drop(&mut self){
        if self.finished(){return;}
        // Only the direct child, whose PID cannot be reused while unreaped.
        let pid=self.0.id() as i32;
        if pid>1{unsafe{libc::kill(pid,libc::SIGTERM);}}
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(4);
        while std::time::Instant::now()<deadline{
            if self.finished(){println!("GRAFITO_HISTORY_STOPPED");return;}
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // The normal supervisor shutdown uses two seconds. Report abnormal
        // exit; never signal other processes or unrelated clipboard sessions.
        eprintln!("GRAFITO_HISTORY_STOP_TIMEOUT");let _=self.0.kill();let _=self.0.wait();
    }
}

/// Only the explicitly allowed applications, no shell interpolation or execution of arbitrary paths.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum DesktopSound{Ready,Captured,Workspace,Menu}
impl DesktopSound{
    fn event(self)->&'static str{match self{Self::Ready=>"inicio",Self::Captured=>"captura",Self::Workspace=>"escritorio",Self::Menu=>"menu"}}
}
pub struct AppSet{sound:Option<App>,sound_enabled:bool,children:Vec<App>,settings:Option<App>,control:Option<App>,audio:Vec<App>,history:Option<HistoryWatcher>,notifications:Option<App>,mode:String,modes:String,accelerated:bool,actions:Option<UnixDatagram>,ipc_extra:Cell<u32>,
    #[cfg(feature="xwayland")] steam:Option<App>,
}
fn notification_start()->Option<App>{
    let style=std::env::var_os("HOME").map(PathBuf::from).map(|p|p.join(".config/grafito-settings-style"))
        .filter(|p|std::fs::symlink_metadata(p).is_ok_and(|m|m.is_file()&&!m.file_type().is_symlink()&&m.len()<=32))
        .and_then(|p|std::fs::read_to_string(p).ok());
    let selected=match style.as_deref().map(str::trim){
        Some("onix"|"eclipse")=>"/etc/ultra/grafito-mako.conf",
        Some("fluent")=>"/etc/ultra/grafito-mako-fluent.conf",
        _=>"/etc/ultra/grafito-mako-nacar.conf",
    };
    let config=if Path::new(selected).is_file(){selected}
        else if Path::new("/etc/ultra/grafito-mako.conf").is_file(){"/etc/ultra/grafito-mako.conf"}else{"/etc/ultra/mako.conf"};
    if !Path::new("/usr/bin/mako").is_file()||!Path::new(config).is_file()||std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none(){eprintln!("GRAFITO_NOTIFICATIONS_UNAVAILABLE");return None;}
    match owned_spawn(Command::new("/usr/bin/mako").arg("--config").arg(config).env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())){
        Ok(a)=>{println!("GRAFITO_NOTIFICATIONS_STARTED scope=session");Some(a)},Err(e)=>{eprintln!("GRAFITO_NOTIFICATIONS_START_FAIL {e}");None}
    }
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
fn audio_helper()->String{
    std::env::var("GRAFITO_AUDIO_HELPER").unwrap_or_else(|_|"/usr/local/bin/ultra-sonido".to_string())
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
        let history=if persistent{HistoryWatcher::start()}else{None};
        let notifications=if persistent{notification_start()}else{None};
        let actions=if persistent{
            let root=PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("runtime missing")?);
            match UnixDatagram::bind(root.join("grafito-actions")).and_then(|s|{s.set_nonblocking(true)?;Ok(s)}){Ok(s)=>Some(s),Err(e)=>{eprintln!("GRAFITO_LAUNCHER_IPC_UNAVAILABLE {e}");None}}
        }else{None};
        Ok(Self{sound:None,sound_enabled:persistent,children:if persistent{vec![]}else{vec![launch()?]},settings:None,control:None,audio,history,notifications,mode,modes,accelerated,actions,ipc_extra:Cell::new(0),
            #[cfg(feature="xwayland")] steam:None,
        })
    }
    /// Explicit events only. Never queue, wait, restart audio, or change volume.
    pub fn sound(&mut self,event:DesktopSound){
        if !self.sound_enabled{return;}
        if self.sound.as_mut().is_some_and(|child|!child.finished()){return;}
        self.sound=None;
        let helper="/usr/local/bin/ultra-personalizar";
        if !Path::new(helper).is_file(){return;}
        match owned_spawn(Command::new(helper).args(["sonar",event.event()])
            .env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY")
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())){
            Ok(child)=>self.sound=Some(child),
            Err(e)=>eprintln!("GRAFITO_SOUND_UNAVAILABLE {e}"),
        }
    }
    pub fn action_fd(&self) -> Option<std::os::fd::BorrowedFd<'_>> {
        self.actions.as_ref().map(std::os::fd::AsFd::as_fd)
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
            if self.children.len()+usize::from(self.settings.is_some())+usize::from(self.control.is_some())>=8{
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
                _=>match extended_command(code){Some((bin,args))=>if code==0x5d{native_command(&audio_helper(),args)}else{native_command(bin,args)},None=>continue},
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
        if self.notifications.as_mut().is_some_and(|a|a.finished()){self.notifications=None;eprintln!("GRAFITO_NOTIFICATIONS_STOPPED");}
        if self.history.as_mut().is_some_and(|h|h.finished()){
            self.history=None;eprintln!("GRAFITO_HISTORY_EXITED");
        }
        if self.settings.as_mut().is_some_and(|a|a.finished()){self.settings=None;}
        if self.control.as_mut().is_some_and(|a|a.finished()){self.control=None;}
        if flags&32768!=0&&self.control.is_none()&&self.children.len()+usize::from(self.settings.is_some())<8{
            match launch_kind("control",&self.mode,&self.modes){
                Ok(a)=>{self.control=Some(a);println!("GRAFITO_QUICK_CONTROL_STARTED");}
                Err(e)=>eprintln!("GRAFITO_QUICK_CONTROL_FAIL {e}"),
            }
        }
        if flags&8!=0{
            // While settings is still starting, ignore repeated keyboard/dock launches.
            // Mapped settings is focused by NativeSession, rather than spawning again.
            if self.settings.is_none()&&self.children.len()+usize::from(self.settings.is_some())+usize::from(self.control.is_some())<8{
                match launch_kind("settings",&self.mode,&self.modes){
                    Ok(a)=>{self.settings=Some(a);println!("GRAFITO_SETTINGS_SINGLETON_STARTED");}
                    Err(e)=>eprintln!("GRAFITO_SETTINGS_LAUNCH_FAIL {e}")
                }
            }
        }
        if flags&1!=0&&self.children.len()+usize::from(self.settings.is_some())+usize::from(self.control.is_some())<8{let result=if self.accelerated&&Path::new("/usr/bin/mousepad").is_file(){native_command("/usr/bin/mousepad",&[])}else{launch()};match result{Ok(a)=>self.children.push(a),Err(e)=>eprintln!("GRAFITO_EDITOR_LAUNCH_FAIL {e}")}}
        for (bit,kind) in [(4,"terminal"),(16,"browser"),(32,"monitor"),(64,"launcher"),(128,"help"),(256,"overview"),(4096,"emoji")] {
            if flags&bit!=0&&self.children.len()+usize::from(self.settings.is_some())+usize::from(self.control.is_some())<8 {
                let result=if kind=="terminal"&&self.accelerated {
                    owned_spawn(Command::new("/usr/local/bin/ultra-terminal").env("WAYLAND_DISPLAY","grafito-live").env("WINIT_UNIX_BACKEND","wayland").env_remove("DISPLAY").stdin(Stdio::null())).map_err(Into::into)
                }else if kind=="help"&&self.accelerated {
                    owned_spawn(Command::new("/usr/local/bin/ultra-terminal").arg("--ayuda").env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY").stdin(Stdio::null())).map_err(Into::into)
                }else if kind=="browser"&&self.accelerated {browser()}
                else if kind=="browser" {launch_kind("browser-unavailable",&self.mode,&self.modes)}
                else{launch_kind(kind,&self.mode,&self.modes)};
                match result{Ok(a)=>{self.children.push(a);if matches!(kind,"launcher"|"overview"|"games"|"emoji"){self.sound(DesktopSound::Menu);}},Err(e)=>eprintln!("GRAFITO_APP_LAUNCH_FAIL {kind}: {e}")}
            }
        }
        for (bit,args) in [(512,&["maestro","subir"][..]),(1024,&["maestro","bajar"][..]),(2048,&["maestro","silencio"][..])]{
            if flags&bit!=0&&self.audio.len()<8{
                if let Ok(a)=owned_spawn(Command::new("/usr/bin/timeout").arg("8s").arg(audio_helper()).args(args).stdin(Stdio::null())){self.audio.push(a);}
            }
        }
        if flags&2!=0&&self.children.len()+usize::from(self.settings.is_some())+usize::from(self.control.is_some())<8{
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
    fn desktop_sounds_only_use_known_events(){
        assert_eq!(DesktopSound::Ready.event(),"inicio");
        assert_eq!(DesktopSound::Captured.event(),"captura");
        assert_eq!(DesktopSound::Workspace.event(),"escritorio");
        assert_eq!(DesktopSound::Menu.event(),"menu");
    }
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

#[cfg(test)]
#[test]
#[ignore="requires disposable QEMU guest, UID 1000 and installed clipboard supervisor; --test-threads=1"]
fn native_history_watcher_roundtrip()->Res<()>{
    if std::env::var_os("GRAFITO_TEST_HISTORY").as_deref()!=Some(std::ffi::OsStr::new("1")){return Ok(());}

    use std::os::unix::fs::{DirBuilderExt,MetadataExt};
    use std::time::{Duration,Instant};
    assert_eq!(std::fs::read_to_string("/sys/class/dmi/id/sys_vendor")?.trim(),"QEMU","must never run on user's real desktop");
    assert_eq!(unsafe{libc::geteuid()},1000);
    struct Temp(PathBuf);
    impl Drop for Temp{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    let dir=Temp(std::env::temp_dir().join(format!("grafito-history-test-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos())));
    std::fs::DirBuilder::new().mode(0o700).create(&dir.0)?;
    let home=dir.0.join("home");std::fs::DirBuilder::new().mode(0o700).create(&home)?;
    assert_eq!(std::fs::metadata(&home)?.uid(),1000);
    // The ignored guest tests run serially. Restore environment even on panic.
    struct SavedEnv(Vec<(&'static str,Option<std::ffi::OsString>)>);
    impl Drop for SavedEnv{fn drop(&mut self){for (key,value) in self.0.drain(..){if let Some(value)=value{std::env::set_var(key,value);}else{std::env::remove_var(key);}}}}
    let _env=SavedEnv(["HOME","XDG_RUNTIME_DIR","WAYLAND_DISPLAY","DISPLAY","HYPRLAND_INSTANCE_SIGNATURE","PATH"].iter().map(|k|(*k,std::env::var_os(k))).collect());
    std::env::set_var("HOME",&home);std::env::set_var("XDG_RUNTIME_DIR",&dir.0);std::env::set_var("WAYLAND_DISPLAY","grafito-live");std::env::remove_var("DISPLAY");
    std::env::remove_var("HYPRLAND_INSTANCE_SIGNATURE");std::env::set_var("PATH","/usr/local/bin:/usr/bin");
    let mut server=grafito_wayland_lab::native::NativeSession::new(&dir.0)?;
    let mut watcher=HistoryWatcher::start().ok_or("installed native history supervisor unavailable")?;
    let supervisor=watcher.0.id();
    // ULTRA deliberately has CONFIG_PROC_CHILDREN disabled. The optional
    // /proc/<pid>/task/<tid>/children entry is absent on this kernel. Use
    // ordinary status PPid + executable name instead of hiding that ENOENT.
    let children_of=||->std::io::Result<Vec<u32>>{
        let mut children=Vec::new();
        for entry in std::fs::read_dir("/proc")? {
            let entry=entry?;
            let Some(pid)=entry.file_name().to_str().and_then(|n|n.parse::<u32>().ok())else{continue;};
            let Ok(status)=std::fs::read_to_string(entry.path().join("status"))else{continue;};
            let parent=status.lines().find_map(|line|line.strip_prefix("PPid:").and_then(|n|n.trim().parse::<u32>().ok()));
            let name=status.lines().find_map(|line|line.strip_prefix("Name:").map(str::trim));
            if parent==Some(supervisor)&&name==Some("wl-paste"){children.push(pid);}
        }
        Ok(children)
    };
    let deadline=Instant::now()+Duration::from_secs(5);
    let children=loop{
        if server.pump()?{server.presented()?;}
        assert!(!watcher.finished(),"history supervisor exited before watchers ready");
        let pids=children_of()?;
        if pids.len()==2{break pids;}
        assert!(Instant::now()<deadline,"two actual wl-paste watchers not ready");std::thread::sleep(Duration::from_millis(10));
    };
    let root=PathBuf::from(std::env::var_os("GRAFITO_TEST_CLIENT_DIR").ok_or("fixture dir missing")?);
    let output=std::fs::File::create(dir.0.join("history.log"))?;
    let mut test=Command::new("/usr/bin/python3").arg(root.join("probar_portapapeles_instalado.py"))
        .current_dir(&dir.0).stdin(Stdio::null()).stdout(output.try_clone()?).stderr(output).spawn()?;
    let deadline=Instant::now()+Duration::from_secs(45);
    let status=loop{
        if server.pump()?{server.presented()?;}
        if let Some(status)=test.try_wait()?{break status;}
        if Instant::now()>=deadline{let _=test.kill();let _=test.wait();return Err("history real fixture timeout".into());}
        std::thread::sleep(Duration::from_millis(10));
    };
    let evidence=std::fs::read_to_string(dir.0.join("history.log"))?;
    assert!(status.success()&&evidence.contains("PORTAPAPELES-REAL-OK"),"{evidence}");
    assert!(!watcher.finished(),"history supervisor unexpectedly exited");
    // Normal Grafito shutdown must reap the watcher, while display remains live.
    drop(watcher);
    assert!(!Path::new(&format!("/proc/{supervisor}")).exists(),"supervisor leaked");
    for pid in children {assert!(!Path::new(&format!("/proc/{pid}")).exists(),"wl-paste watcher leaked");}
    assert!(server.pump().is_ok(),"history shutdown damaged Wayland session");
    println!("GRAFITO_HISTORY_REAL_PASS text_png=true pins=true pause=true permissions=true two_watchers_reaped=true scope=private_qemu_home");
    Ok(())
}

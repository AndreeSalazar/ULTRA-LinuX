#[cfg(test)]
mod gallery_private {
    use super::*;
    use std::{os::fd::AsRawFd,os::unix::{fs::DirBuilderExt,net::UnixStream,process::CommandExt},process::{Command,Stdio},io::Write,time::Duration,path::PathBuf};
    struct ChildGuard(std::process::Child);
    impl Drop for ChildGuard{fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
    #[test]
    #[ignore="isolated GTK gallery using preconnected anonymous Wayland socket"]
    fn gallery_real_native_gtk()->Result<()>{
        let out=PathBuf::from(std::env::var_os("GRAFITO_GALLERY_DIR").ok_or("gallery dir")?);
        let editor=PathBuf::from(std::env::var_os("GRAFITO_GALLERY_EDITOR").ok_or("gallery editor")?);
        let mode=std::env::var("GRAFITO_GALLERY_MODE").unwrap_or("settings".into());
        let page=std::env::var("GRAFITO_GALLERY_PAGE").unwrap_or("display".into());
        let style=std::env::var("GRAFITO_GALLERY_STYLE").unwrap_or("onix".into());
        std::fs::DirBuilder::new().mode(0o700).create(&out)?;
        // GTK binds wl_seat v5; Smithay needs writable private runtime for keymap fd.
        // One test per process; never change the production server environment.
        std::env::set_var("XDG_RUNTIME_DIR",&out);
        let mut server=NativeSession::new_inner(&out,1920,1080,74973,false)?;
        let (parent,child)=UnixStream::pair()?;
        let data=Arc::new(ClientState::from_stream(&parent));
        server.display.handle().insert_client(parent,data)?;
        let fd=child.as_raw_fd();
        let log=std::fs::File::create(out.join("client.log"))?;
        let mut cmd=Command::new("/usr/bin/python3");
        cmd.arg(editor).arg(&mode)
            .env("HOME",&out).env("XDG_CONFIG_HOME",&out).env("XDG_RUNTIME_DIR",&out)
            .env("WAYLAND_DISPLAY","grafito-live").env("WAYLAND_SOCKET",fd.to_string())
            .env("GDK_BACKEND","wayland").env("GTK_THEME","Adwaita:dark").env_remove("DISPLAY")
            .env("GRAFITO_TEST_INPUT","1").env("GRAFITO_TEST_SETTINGS_PAGE",page)
            .env("GRAFITO_TEST_SETTINGS_STYLE",style)
            .env("GRAFITO_ACTUAL_MODE","1920x1080@74.973")
            .env("GRAFITO_AVAILABLE_MODES","1920x1080@74.973,1920x1080@60,1280x720@60")
            .stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
        // The only inherited descriptor is the explicitly connected test client.
        unsafe {cmd.pre_exec(move||{
            if libc::fcntl(fd,libc::F_SETFD,0)<0{return Err(std::io::Error::last_os_error());}
            Ok(())
        });}
        let mut app=ChildGuard(cmd.spawn()?);drop(child);
        let until=Instant::now()+Duration::from_secs(9);
        while server.surfaces==0&&Instant::now()<until{
            if server.pump()?{server.presented()?;}
            if let Some(status)=app.0.try_wait()?{return Err(format!("GTK exited {status}: {}",std::fs::read_to_string(out.join("client.log"))?).into());}
            std::thread::sleep(Duration::from_millis(15));
        }
        assert!(server.surfaces>0,"GTK did not map: {}",std::fs::read_to_string(out.join("client.log")).unwrap_or_default());
        let until=Instant::now()+Duration::from_millis(if mode=="monitor"{3000}else{1000});
        while Instant::now()<until{
            if server.pump()?{server.presented()?;}
            if let Some(status)=app.0.try_wait()?{return Err(format!("GTK exited {status}").into());}
            std::thread::sleep(Duration::from_millis(15));
        }
        if let Ok(scroll)=std::env::var("GRAFITO_GALLERY_SCROLL"){
            let r=server.focused_rect().ok_or("scroll rect")?;
            assert!(server.route(InputEvent::Move{x:r.x() as i32+820,y:r.y() as i32+610}));
            let count=scroll.parse::<i32>()?;
            assert!((1..=32).contains(&count));
            for _ in 0..count {
                server.scroll(0,1);
                let until=Instant::now()+Duration::from_millis(60);
                while Instant::now()<until{if server.pump()?{server.presented()?;}std::thread::sleep(Duration::from_millis(12));}
            }
        }
        if let Ok(clicks)=std::env::var("GRAFITO_GALLERY_CLICKS"){
            for step in clicks.split(';').filter(|x|!x.is_empty()){
                let (x,y)=step.split_once(',').ok_or("click x,y")?;
                let r=server.focused_rect().ok_or("click rectangle")?;
                let x=x.parse::<i32>()?+r.x() as i32;let y=y.parse::<i32>()?+r.y() as i32;
                assert!(server.route(InputEvent::Move{x,y}));
                assert!(server.route(InputEvent::Button{code:272,pressed:true}));
                assert!(server.route(InputEvent::Button{code:272,pressed:false}));
                let until=Instant::now()+Duration::from_millis(350);
                while Instant::now()<until{if server.pump()?{server.presented()?;}std::thread::sleep(Duration::from_millis(12));}
            }
        }
        if let Ok(keys)=std::env::var("GRAFITO_GALLERY_KEYS"){
            for key in keys.split(',').filter(|x|!x.is_empty()){
                let code=key.parse::<u32>()?;
                assert!(code<768);
                assert!(server.route(InputEvent::Key{code:code as u16,pressed:true}));
                let until=Instant::now()+Duration::from_millis(65);
                while Instant::now()<until{if server.pump()?{server.presented()?;}std::thread::sleep(Duration::from_millis(12));}
                assert!(server.route(InputEvent::Key{code:code as u16,pressed:false}));
                let until=Instant::now()+Duration::from_millis(85);
                while Instant::now()<until{if server.pump()?{server.presented()?;}std::thread::sleep(Duration::from_millis(12));}
            }
            let until=Instant::now()+Duration::from_millis(350);
            while Instant::now()<until{if server.pump()?{server.presented()?;}std::thread::sleep(Duration::from_millis(12));}
        }
        if let Ok(expect)=std::env::var("GRAFITO_GALLERY_EXPECT"){
            let (name,value)=expect.split_once('=').ok_or("expected file=value")?;
            assert!(matches!(name,"grafito-xwayland-mode"|"grafito-sonidos-estilo"|"grafito-sonidos-modo"|"grafito-pointer-sensitivity"|"grafito-present-mode"));
            assert_eq!(std::fs::read_to_string(out.join(".config").join(name))?.trim(),value);
            println!("GRAFITO_GALLERY_READBACK_PASS {name}={value}");
        }
        let r=server.focused_rect().ok_or("focused rectangle")?;
        let (x,y,w,h)=(r.x() as usize,r.y() as usize,r.width() as usize,r.height() as usize);
        assert!(x+w<=1920&&y+h<=1080&&w>0&&h>0);
        let mut file=std::fs::File::create(out.join("client.ppm"))?;
        write!(file,"P6\n{w} {h}\n255\n")?;
        let mut rgb=Vec::with_capacity(w*h*3);
        // SHM atlas is RGBA; inspect opaque content only.
        for row in y..y+h{
            let start=(row*1920+x)*4;
            for px in server.atlas()[start..start+w*4].chunks_exact(4){rgb.extend_from_slice(&px[..3]);}
        }
        file.write_all(&rgb)?;file.sync_all()?;
        assert!(rgb.iter().any(|&x|x>180)&&rgb.iter().any(|&x|x<40),"unrendered frame");
        println!("GRAFITO_GALLERY_PASS mode={mode} {w}x{h} rect=({x},{y}) surfaces={} copied={} scope=actual_gtk_shm_not_KMS",server.surfaces,server.copied);
        Ok(())
    }
}

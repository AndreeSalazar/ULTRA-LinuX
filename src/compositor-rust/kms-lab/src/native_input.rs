// SPDX-License-Identifier: GPL-2.0-only
//! Bounded evdev input for the active Grafito test seat only. No grabs or key logs.
use crate::{
    prisma_render,
    shell_state::{self, Event, Shell},
    Res,
};
use std::{fs::File, io, os::fd::AsRawFd, time::Instant};
pub struct Live {
    pub shell: Shell,
    x: i32,
    y: i32,
    width:i32,height:i32,
    super_keys: u8,
    shift_keys: u8,
    dirty: bool,
    exit: bool,
    dropped: [bool; 32],
    clock: Instant,
    capture: bool,
    persistent:bool,
    pub launches:u16,
    scroll:(i32,i32),
    launch_keys:[bool;768],
    alt_keys:u8,ctrl_keys:u8,
    pub fullscreen:bool,
    events: Vec<ultra_compositor_core::input::InputEvent>,
}
impl Live {
    pub fn new() -> Self {
        let mut shell = prisma_render::shell();
        shell.pointer = Some((640, 360));
        Self {
            shell,
            x: 640,
            y: 360,
            width:1280,height:720,
            super_keys: 0,
            shift_keys: 0,
            dirty: true,
            exit: false,
            dropped: [false; 32],
            clock: Instant::now(),
            capture: false,
            persistent:false,launches:0,scroll:(0,0),launch_keys:[false;768],alt_keys:0,ctrl_keys:0,fullscreen:false,
            events: Vec::with_capacity(1024),
        }
    }
    pub fn set_display_size(&mut self,w:u32,h:u32){
        self.width=w as i32;self.height=h as i32;self.x=self.width/2;self.y=self.height/2;self.dirty=true;
    }
    fn chrome_pos(&self)->(u16,u16){
        ((i64::from(self.x)*1280/i64::from(self.width)) as u16,(i64::from(self.y)*720/i64::from(self.height)) as u16)
    }
    pub fn persistent(&mut self){self.persistent=true;self.shell.active=0;self.shell.panel=false;self.dirty=true;}
    pub fn capture_events(&mut self) {
        self.capture = true;
    }
    pub fn drain_events(
        &mut self,
    ) -> impl Iterator<Item = ultra_compositor_core::input::InputEvent> + '_ {
        self.events.drain(..)
    }
    pub fn take_scroll(&mut self)->(i32,i32){std::mem::take(&mut self.scroll)}
    fn event(&mut self, i: usize, kind: u16, code: u16, value: i32) {
        if kind == 0 && code == 3 {
            if self.persistent {self.exit=true;return;}
            self.dropped[i] = true;
            self.super_keys = 0;
            self.shift_keys = 0;
            return;
        }
        if self.dropped[i] {
            if kind == 0 && code == 0 {
                self.dropped[i] = false;
            }
            return;
        }
        if self.persistent&&kind==1&&code<768{
            let idx=code as usize;
            let super_only=self.super_keys!=0&&self.shift_keys==0&&self.alt_keys==0&&self.ctrl_keys==0;
            let flags=if matches!(code,113..=115){match code{113=>2048,114=>1024,_=>512}}
                else if super_only{match code{18=>2,28=>4,23|25|30=>8,48=>16,49=>1,1=>32,19|50|57=>64,35|59=>128,15=>256,_=>0}}
                else if code==20&&self.super_keys==0&&self.ctrl_keys!=0&&self.alt_keys!=0&&self.shift_keys==0{4}
                else if code==60&&self.super_keys==0&&self.alt_keys!=0&&self.ctrl_keys==0&&self.shift_keys==0{64}
                else if code==1&&self.ctrl_keys!=0&&self.shift_keys!=0&&self.super_keys==0{32}
                else{0};
            if flags!=0&&(value==1||(matches!(code,114|115)&&value==2)){
                self.launch_keys[idx]=true;self.launches|=flags;return;
            }
            if self.launch_keys[idx]{if value==0{self.launch_keys[idx]=false;}return;}
        }
        if self.capture {
            use ultra_compositor_core::input::InputEvent as I;
            let event = match (kind, code, value) {
                (0, 0, _) => Some(I::Move {
                    x: self.x,
                    y: self.y,
                }),
                (1, 272..=279, 0 | 1) => Some(I::Button {
                    code,
                    pressed: value == 1,
                }),
                (1, 1..=767, 0 | 1) if code != 1 || self.persistent => Some(I::Key {
                    code,
                    pressed: value == 1,
                }),
                _ => None,
            };
            if let Some(event) = event {
                self.events.push(event);
            }
        }
        match (kind, code) {
            (2, 6) => {self.scroll.0=self.scroll.0.saturating_add(value).clamp(-120,120);}
            (2, 8) => {self.scroll.1=self.scroll.1.saturating_sub(value).clamp(-120,120);}
            (2, 0) => {
                self.x = self.x.saturating_add(value).clamp(0, self.width-1);
            }
            (2, 1) => {
                self.y = self.y.saturating_add(value).clamp(0, self.height-1);
            }
            (0, 0) => {
                let(x,y)=self.chrome_pos(); self.dirty|=self.shell.dispatch(Event::Move(x,y));
            }
            (1, 125 | 126) => {
                let bit = 1 << (code - 125);
                if value == 0 {
                    self.super_keys &= !bit
                } else if value == 1 {
                    self.super_keys |= bit
                }
            }
            (1,56|100)=>{let bit=if code==56{1}else{2};if value==0{self.alt_keys&=!bit}else if value==1{self.alt_keys|=bit}}
            (1,29|97)=>{let bit=if code==29{1}else{2};if value==0{self.ctrl_keys&=!bit}else if value==1{self.ctrl_keys|=bit}}
            (1, 42 | 54) => {
                let bit = if code == 42 { 1 } else { 2 };
                if value == 0 {
                    self.shift_keys &= !bit
                } else if value == 1 {
                    self.shift_keys |= bit
                }
            }
            (1, 1) if value == 1 && !self.persistent => self.exit = true,
            (1, 50) if value == 1 && self.super_keys != 0 && self.shift_keys != 0 => {
                self.exit = true
            }
            (1, 2..=10) if value == 1 && self.super_keys != 0 && self.shift_keys == 0 => {
                self.dirty |= self.shell.dispatch(Event::Workspace((code - 2) as u8))
            }
            (1, 57) if value == 1 && self.super_keys != 0 => {
                if self.persistent {self.launches|=64;} else {self.dirty |= self.shell.dispatch(Event::TogglePanel)}
            }
            (1, 272) if value == 1 => {
                let (x,y)=self.chrome_pos();
                if self.persistent {
                    if self.fullscreen||self.super_keys!=0{return;}
                    if shell_state::dock_rect(0).contains(x,y){self.launches|=64;}
                    if shell_state::WINDOWS_MENU.contains(x,y){self.launches|=256;return;}
                    if shell_state::dock_rect(2).contains(x,y){self.launches|=2;}
                    if shell_state::dock_rect(1).contains(x,y){self.launches|=4;}
                    if shell_state::dock_rect(3).contains(x,y){self.launches|=16;}
                    if shell_state::dock_rect(5).contains(x,y){self.launches|=32;}
                    if shell_state::dock_rect(6).contains(x,y)||shell_state::PANEL_BUTTON.contains(x,y){self.launches|=8;return;}
                }
                // Only controls and workspaces are functional in this milestone.
                // Do not open mock windows pretending to launch an application.
                let allowed = shell_state::PANEL_BUTTON.contains(x, y)
                    || (0..9).any(|n| shell_state::workspace_rect(n).contains(x, y))
                    || shell_state::dock_rect(6).contains(x, y)
                    || (self.shell.panel && shell_state::PANEL.contains(x, y));
                if allowed {
                    self.dirty |= self.shell.dispatch(Event::Click(x, y))
                }
            }
            _ => {}
        }
    }
    pub fn poll(&mut self, files: &[File]) -> Res<bool> {
        if files.is_empty() || files.len() > self.dropped.len() {
            return Err("input devices outside bounds".into());
        }
        for (i, f) in files.iter().enumerate() {
            // Limit per-device work per iteration; no input key/text is logged.
            for _ in 0..128 {
                let mut ev: libc::input_event = unsafe { std::mem::zeroed() };
                let size = std::mem::size_of_val(&ev);
                let n = unsafe {
                    libc::read(
                        f.as_raw_fd(),
                        (&mut ev as *mut libc::input_event).cast(),
                        size,
                    )
                };
                if n == size as isize {
                    self.event(i, ev.type_, ev.code, ev.value);
                    if self.exit {
                        return Ok(false);
                    }
                } else if n < 0 {
                    let e = io::Error::last_os_error();
                    if e.kind() == io::ErrorKind::WouldBlock {
                        break;
                    }
                    if e.kind() == io::ErrorKind::Interrupted {
                        continue;
                    }
                    return Err(e.into());
                } else {
                    return Err("input device disconnected or short record".into());
                }
            }
        }
        if self.clock.elapsed().as_secs() >= 60 {
            self.clock = Instant::now();
            self.dirty = true;
        }
        Ok(!self.exit)
    }
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn input_and_escape() {
        let mut s = Live::new();
        assert!(s.take_dirty());
        assert!(!s.take_dirty());
        s.event(0, 1, 125, 1);
        s.event(0, 1, 5, 1);
        assert_eq!(s.shell.active, 3);
        assert!(s.take_dirty());
        s.event(0, 1, 125, 0);
        s.event(0, 1, 2, 1);
        assert_eq!(s.shell.active, 3);
        s.event(0, 2, 0, 99999);
        s.event(0, 0, 0, 0);
        assert_eq!(s.shell.pointer, Some((1279, 360)));
        s.event(0, 1, 1, 1);
        assert!(s.exit);
    }
    #[test]
    fn persistent_exit_and_real_launch(){
        let mut s=Live::new();s.persistent();s.capture_events();
        s.event(0,1,1,1);assert!(!s.exit);assert_eq!(s.shell.active,0);
        s.x=460;s.y=660;s.event(0,1,272,1);assert_eq!(s.launches,64);
        s.event(0,1,125,1);s.event(0,1,42,1);s.event(0,1,50,1);assert!(s.exit);
    }
    #[test]
    fn daily_controls_launch_real_apps() {
        let mut l=Live::new();l.persistent();
        for (i,expected) in [(1,4),(2,2),(3,16),(5,32),(6,8)] {
            let r=shell_state::dock_rect(i);l.x=(r.x+r.w/2) as i32;l.y=(r.y+r.h/2) as i32;
            l.event(0,1,272,1);
            assert_eq!(std::mem::take(&mut l.launches),expected);
        }
        assert!(!l.shell.panel);
        l.event(0,1,125,1);l.event(0,1,28,1);l.event(0,1,28,0);
        assert_eq!(std::mem::take(&mut l.launches),4);
        l.event(0,1,18,1);l.event(0,1,18,0);assert_eq!(std::mem::take(&mut l.launches),2);
        for (code,expected) in [(48,16),(23,8),(19,64),(15,256),(35,128)]{
            l.event(0,1,code,1);l.event(0,1,code,0);
            assert_eq!(std::mem::take(&mut l.launches),expected);
        }
        l.event(0,2,8,1);l.event(0,2,6,2);assert_eq!(l.take_scroll(),(2,-1));
    }
    #[test]
    fn lost_sync_resets_shortcuts() {
        let mut s = Live::new();
        s.event(0, 1, 125, 1);
        s.event(0, 0, 3, 0);
        s.event(0, 1, 2, 1);
        s.event(0, 0, 0, 0);
        s.event(0, 1, 2, 1);
        assert_eq!(s.shell.active, 2);
    }
}

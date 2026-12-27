// SPDX-License-Identifier: GPL-2.0-only
//! Bounded evdev input for the active Grafito test seat only. No grabs or key logs.
use crate::{
    prisma_render,
    shell_state::{self, Event, Shell},
    Res,
};
use std::{fs::File, os::fd::AsRawFd, time::Instant};
#[path="shortcut_map.rs"]
pub(crate) mod shortcut_map;
#[path="evdev_batch.rs"]
mod evdev_batch;
/// Keep the raw evdev deltas independent of the clipped screen coordinates.
#[derive(Clone,Copy,Debug)]
pub enum PhysicalEvent{
    Logical(ultra_compositor_core::input::InputEvent),
    Relative{raw:(i32,i32),delta:(i32,i32),gain:u16},
}

pub struct Live {
    pub shell: Shell,
    x: i32,
    y: i32,
    width:i32,height:i32,
    sensitivity:u16,
    remainder:(i32,i32),
    super_keys: u8,
    shift_keys: u8,
    dirty: bool,
    exit: bool,
    dropped: [bool; 32],
    held:[[u8;96];32],
    blocked:[[u8;96];32],
    forwarded:[bool;768],
    clock: Instant,
    capture: bool,
    persistent:bool,
    screenshot_requested:bool,
    screenshot_window:bool,
    pub launches:u16,
    extra:u32,
    pub dock_clicked:u8,
    scroll:(i32,i32),
    launch_keys:[bool;768],
    alt_keys:u8,ctrl_keys:u8,
    pub fullscreen:bool,
    maximized:bool,
    edges:(bool,bool),
    edge_buttons:u8,
    leds:Option<[Option<bool>;3]>,
    events:Vec<PhysicalEvent>,
    raw_motion:[(i32,i32);32],
    adjusted_motion:[(i32,i32);32],
    constrained:bool,
    top_layers:Vec<ultra_compositor_core::Rect>,
}
impl Live {
    pub fn new() -> Self {
        let mut shell = prisma_render::shell();
        shell.pointer = Some((640, 360));
        Self {
            shell,
            x: 640,
            y: 360,
            width:1280,height:720,sensitivity:100,remainder:(0,0),
            super_keys: 0,
            shift_keys: 0,
            dirty: true,
            exit: false,
            dropped: [false; 32],held:[[0;96];32],blocked:[[0;96];32],forwarded:[false;768],
            clock: Instant::now(),
            capture: false,
            screenshot_requested:false,screenshot_window:false,
            persistent:false,launches:0,extra:0,dock_clicked:0,scroll:(0,0),launch_keys:[false;768],alt_keys:0,ctrl_keys:0,fullscreen:false,maximized:false,edges:(false,false),edge_buttons:0,leds:None,
            events: Vec::with_capacity(1024),raw_motion:[(0,0);32],adjusted_motion:[(0,0);32],constrained:false,top_layers:Vec::new(),
        }
    }
    pub fn set_display_size(&mut self,w:u32,h:u32){
        self.width=w as i32;self.height=h as i32;self.x=self.width/2;self.y=self.height/2;self.dirty=true;
    }
    pub fn position_pixels(&self)->(i32,i32){(self.x,self.y)}
    pub fn set_sensitivity(&mut self,percent:u16){
        if (100..=200).contains(&percent)&&percent!=self.sensitivity{
            self.sensitivity=percent;self.remainder=(0,0);
            println!("GRAFITO_POINTER_SENSITIVITY percent={percent}");
        }
    }
    fn relative(&mut self,axis:u16,value:i32)->i32{
        let constrained=self.constrained;
        let (pos,rest,limit)=if axis==0{(&mut self.x,&mut self.remainder.0,self.width)}else{(&mut self.y,&mut self.remainder.1,self.height)};
        let scaled=i64::from(value)*i64::from(self.sensitivity)+i64::from(*rest);
        let adjusted=(scaled/100).clamp(i64::from(i32::MIN),i64::from(i32::MAX)) as i32;
        let exact=i64::from(*pos)+i64::from(adjusted);
        // A locked/confined pointer is positioned only by the compositor.
        if !constrained {*pos=exact.clamp(0,i64::from(limit-1)) as i32;}
        *rest=if !constrained&&(exact<0||exact>=i64::from(limit)){0}else{(scaled%100) as i32};
        adjusted
    }
    /// Reconcile shell cursor and hit testing with the Wayland-accepted
    /// coordinate. Captured surfaces must not trigger a dock or edge reveal.
    pub fn pointer_state(&mut self,pos:(i32,i32),constrained:bool){
        let x=pos.0.clamp(0,self.width-1);let y=pos.1.clamp(0,self.height-1);
        let changed=self.position_pixels()!=(x,y)||self.constrained!=constrained;
        self.x=x;self.y=y;self.constrained=constrained;
        if changed {
            let(x,y)=self.chrome_pos();self.dirty|=self.shell.dispatch(Event::Move(x,y));
            self.dirty=true;self.refresh_edges();
        }
    }
    pub fn set_top_layer_rects(&mut self,layers:impl Iterator<Item=ultra_compositor_core::Rect>){self.top_layers.clear();self.top_layers.extend(layers.take(8));}
    fn top_layer_hit(&self)->bool{self.top_layers.iter().any(|r|self.x>=r.x() as i32&&self.y>=r.y() as i32&&self.x<(r.x()+r.width()) as i32&&self.y<(r.y()+r.height()) as i32)}
    pub fn cursor_shell_owned(&self)->bool{self.edge_hit()}
    fn chrome_pos(&self)->(u16,u16){
        ((i64::from(self.x)*1280/i64::from(self.width)) as u16,(i64::from(self.y)*720/i64::from(self.height)) as u16)
    }
    pub fn set_window_state(&mut self,fullscreen:bool,maximized:bool){
        if self.fullscreen!=fullscreen||self.maximized!=maximized{self.dirty=true;}
        self.fullscreen=fullscreen;self.maximized=maximized;
        self.refresh_edges();
    }
    pub fn edges(&self)->(bool,bool){self.edges}
    fn refresh_edges(&mut self){
        let(x,y)=self.chrome_pos();
        let old=self.edges;
        self.edges=if !self.constrained&&self.maximized&&!self.fullscreen{
            (y<=2||(old.0&&y<40),
             (y>=717&&(436..=844).contains(&x))||(old.1&&y>=630&&(415..=866).contains(&x)))
        }else{(false,false)};
        self.dirty|=old!=self.edges;
    }
    fn edge_hit(&self)->bool{
        let(x,y)=self.chrome_pos();
        !self.constrained&&!self.top_layer_hit()&&((self.edges.0&&y<40)||(self.edges.1&&shell_state::DOCK.contains(x,y)))
    }
    pub fn persistent(&mut self){self.persistent=true;self.set_sensitivity(150);self.shell.active=0;self.shell.panel=false;self.dirty=true;}
    pub fn capture_events(&mut self) {
        self.capture = true;
    }
    pub fn drain_packets(&mut self)->impl Iterator<Item=PhysicalEvent>+'_{
        self.events.drain(..)
    }
    #[cfg(test)]
    fn drain_events(&mut self)->impl Iterator<Item=ultra_compositor_core::input::InputEvent>+'_{
        self.events.drain(..).filter_map(|e|match e{PhysicalEvent::Logical(e)=>Some(e),_=>None})
    }
    pub fn take_screenshot_request(&mut self)->bool{std::mem::take(&mut self.screenshot_requested)}
    pub fn take_screenshot_window(&mut self)->bool{std::mem::take(&mut self.screenshot_window)}
    pub fn take_scroll(&mut self)->(i32,i32){std::mem::take(&mut self.scroll)}
    pub fn take_extra(&mut self)->u32{std::mem::take(&mut self.extra)}
    fn modifiers(&self)->u8{
        u8::from(self.super_keys!=0)*shortcut_map::SUPER|u8::from(self.shift_keys!=0)*shortcut_map::SHIFT|
        u8::from(self.alt_keys!=0)*shortcut_map::ALT|u8::from(self.ctrl_keys!=0)*shortcut_map::CTRL
    }
    // evdev queue overrun: discard unreliable relative packets, cancel queued
    // global actions, release only keys/buttons previously forwarded, and
    // suppress held keys until their real release. Never invent a press on
    // resync (it could launch an app, close a window or type into a client).
    fn reset_after_drop(&mut self,i:usize){
        use ultra_compositor_core::input::InputEvent as I;
        self.dropped[i]=true;
        self.blocked=self.held;
        self.events.retain(|e|matches!(e,PhysicalEvent::Logical(_)));
        let mut released=0u32;
        for code in 1..768{
            if self.forwarded[code]{
                self.forwarded[code]=false;released+=1;
                let event=if (272..=279).contains(&code){I::Button{code:code as u16,pressed:false}}
                    else{I::Key{code:code as u16,pressed:false}};
                self.events.push(PhysicalEvent::Logical(event));
            }
        }
        self.super_keys=0;self.shift_keys=0;self.alt_keys=0;self.ctrl_keys=0;
        self.launch_keys.fill(false);self.edge_buttons=0;self.launches=0;self.extra=0;
        self.dock_clicked=0;self.screenshot_requested=false;self.screenshot_window=false;self.scroll=(0,0);
        self.raw_motion.fill((0,0));self.adjusted_motion.fill((0,0));
        self.remainder=(0,0);
        // Report counts only, never actual keycodes or text.
        eprintln!("GRAFITO_INPUT_OVERRUN recovered_immediately=false release_count={released} session_preserved=true");
    }
    fn resync_keys(&mut self,i:usize,bits:[u8;96]){
        self.held[i]=bits;self.blocked[i]=bits;
        eprintln!("GRAFITO_INPUT_RESYNC_PASS scope=key_state suppressed_held=true");
    }
    fn event(&mut self, i: usize, kind: u16, code: u16, value: i32) {
        if kind==0&&code==3{
            self.reset_after_drop(i);
            return;
        }
        if self.dropped[i] {
            if kind == 0 && code == 0 {self.dropped[i]=false;}
            return;
        }
        if kind==1&&code<768 {
            let byte=code as usize/8;let bit=1u8<<(code%8);
            if value==0{self.held[i][byte]&=!bit;}else if value==1{self.held[i][byte]|=bit;}
            if self.blocked[i][byte]&bit!=0{
                if value==0{self.blocked[i][byte]&=!bit;}
                return;
            }
        }
        if self.persistent&&kind==1&&code<768{
            let idx=code as usize;
            // A captured key is consumed through release, even after modifiers change.
            if self.launch_keys[idx] {
                if value==0 {self.launch_keys[idx]=false;}
                else if value==2&&matches!(code,114|115) {
                    if let Some(shortcut_map::Action::Launch(flags))=shortcut_map::lookup(code,self.modifiers()){self.launches|=flags;}
                }
                return;
            }
            if value==1 {
                if let Some(action)=shortcut_map::lookup(code,self.modifiers()){
                    self.launch_keys[idx]=true;
                    match action {
                        shortcut_map::Action::Launch(flags)=>self.launches|=flags,
                        shortcut_map::Action::Extra(code)=>self.extra|=shortcut_map::extra_bit(code),
                        shortcut_map::Action::Screenshot=>self.screenshot_requested=true,
                        shortcut_map::Action::ScreenshotWindow=>self.screenshot_window=true,
                        shortcut_map::Action::Exit=>{println!("GRAFITO_SESSION_INPUT_EXIT reason=shortcut");self.exit=true;},
                    }
                    return;
                }
            }
        }
        let mut suppress=false;
        if kind==1&&(272..=279).contains(&code){
            let mask=1u8<<(code-272);
            if value==1&&!self.constrained&&!self.top_layer_hit()&&(self.edge_hit()||(self.persistent&&!self.fullscreen&&self.super_keys==0&&!self.maximized&&{
                let (x,y)=self.chrome_pos();shell_state::DOCK.contains(x,y)||shell_state::PANEL_BUTTON.contains(x,y)||shell_state::WINDOWS_MENU.contains(x,y)
            })){self.edge_buttons|=mask;}
            if self.edge_buttons&mask!=0{suppress=true;if value==0{self.edge_buttons&=!mask;}}
        }
        if self.capture&&!suppress {
            use ultra_compositor_core::input::InputEvent as I;
            let event = match (kind, code, value) {
                (0, 0, _) => {
                    let raw=std::mem::take(&mut self.raw_motion[i]);
                    let delta=std::mem::take(&mut self.adjusted_motion[i]);
                    if raw!=(0,0){self.events.push(PhysicalEvent::Relative{raw,delta,gain:self.sensitivity});}
                    None
                },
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
                if kind==1&&code<768&&(value==0||value==1){self.forwarded[code as usize]=value==1;}
                self.events.push(PhysicalEvent::Logical(event));
            }
        }
        match (kind, code) {
            (2, 6) => {self.scroll.0=self.scroll.0.saturating_add(value).clamp(-120,120);}
            (2, 8) => {self.scroll.1=self.scroll.1.saturating_sub(value).clamp(-120,120);}
            (2, 0) => {
                let old=self.x;let adjusted=self.relative(0,value);self.dirty|=old!=self.x;
                if self.capture{
                    self.raw_motion[i].0=self.raw_motion[i].0.saturating_add(value);
                    self.adjusted_motion[i].0=self.adjusted_motion[i].0.saturating_add(adjusted);
                }
            }
            (2, 1) => {
                let old=self.y;let adjusted=self.relative(1,value);self.dirty|=old!=self.y;
                if self.capture{
                    self.raw_motion[i].1=self.raw_motion[i].1.saturating_add(value);
                    self.adjusted_motion[i].1=self.adjusted_motion[i].1.saturating_add(adjusted);
                }
            }
            (0, 0) => {
                let(x,y)=self.chrome_pos(); self.dirty|=self.shell.dispatch(Event::Move(x,y));self.refresh_edges();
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
            (1, 50) if value == 1 && !self.persistent && self.modifiers()==(shortcut_map::SUPER|shortcut_map::SHIFT) => {
                self.exit = true
            }
            (1, 2..=10) if value == 1 && self.modifiers()==shortcut_map::SUPER => {
                self.dirty |= self.shell.dispatch(Event::Workspace((code - 2) as u8))
            }
            (1, 57) if value == 1 && self.modifiers()==shortcut_map::SUPER => {
                if self.persistent {self.launches|=64;} else {self.dirty |= self.shell.dispatch(Event::TogglePanel)}
            }
            (1, 272) if value == 1 => {
                if self.top_layer_hit(){return;}
                let (x,y)=self.chrome_pos();
                if self.persistent {
                    if self.constrained||self.fullscreen||self.super_keys!=0||(self.maximized&&!self.edge_hit()){return;}
                    if let Some(i)=(0..7).find(|&i|shell_state::dock_rect(i).contains(x,y)){self.dock_clicked|=1<<i;return;}
                    if shell_state::WINDOWS_MENU.contains(x,y){self.launches|=256;return;}
                    if shell_state::PANEL_BUTTON.contains(x,y){self.launches|=32768;return;}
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
        use evdev_batch::{Batch,Read,DEVICE_BUDGET};
        let mut batch=Batch::new();
        for (i,f) in files.iter().enumerate() {
            let mut remaining=DEVICE_BUDGET;
            // Keep both the record and EINTR attempt budgets. Every received
            // record is dispatched in original order, including SYN_DROPPED.
            for _ in 0..DEVICE_BUDGET {
                if remaining==0{break;}
                let count=match batch.read(f.as_raw_fd(),remaining)? {
                    Read::Records(n)=>n,
                    Read::WouldBlock=>break,
                    Read::Interrupted=>continue,
                };
                remaining-=count;
                for ev in batch.records(count) {
                    let resync=self.dropped[i]&&ev.type_==0&&ev.code==0;
                    self.event(i, ev.type_, ev.code, ev.value);
                    if resync{
                        // EVIOCGKEY(96), Linux x86_64: all 768 supported key codes.
                        let mut bits=[0u8;96];
                        if unsafe{libc::ioctl(f.as_raw_fd(),0x80604518u64,bits.as_mut_ptr())}>=0{
                            self.resync_keys(i,bits);
                        }else{
                            // Keep conservative release quarantine; no synthetic presses.
                            eprintln!("GRAFITO_INPUT_RESYNC_QUERY_FAIL session_preserved=true");
                        }
                    }
                    if self.exit{return Ok(false);}
                }
            }
        }
        if self.clock.elapsed().as_secs() >= 60 {
            self.clock = Instant::now();
            self.dirty = true;
        }
        Ok(!self.exit)
    }
    /// Synchronize only supported lock LEDs on active, seat-owned evdev nodes.
    /// Writes are bounded, best effort, and never affect ordinary input routing.
    pub fn sync_leds(&mut self,files:&[File],leds:[Option<bool>;3]){
        if self.leds==Some(leds){return;}
        self.leds=Some(leds);
        let(mut supported,mut written)=(0u32,0u32);
        for f in files {
            let mut bits=0u8;
            // Linux EVIOCGBIT(EV_LED, 1), x86_64 ABI. Ignore non-LED devices.
            if unsafe{libc::ioctl(f.as_raw_fd(),0x80014531u64,&mut bits)}<0||bits&7==0{continue;}
            supported+=1;
            let mut events:Vec<libc::input_event>=Vec::with_capacity(4);
            for(code,value)in leds.iter().enumerate(){
                if bits&(1u8<<code)!=0{
                    if let Some(on)=value{
                        let mut e:libc::input_event=unsafe{std::mem::zeroed()};
                        e.type_=0x11;e.code=code as u16;e.value=i32::from(*on);events.push(e);
                    }
                }
            }
            if events.is_empty(){continue;}
            let syn:libc::input_event=unsafe{std::mem::zeroed()};events.push(syn);
            let len=events.len()*std::mem::size_of::<libc::input_event>();
            if unsafe{libc::write(f.as_raw_fd(),events.as_ptr().cast(),len)}==len as isize{written+=1;}
        }
        println!("GRAFITO_LOCK_LEDS supported={supported} updated={written}");
    }
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn relative_packets_keep_unclamped_raw_motion_and_hide_shell_edges(){
        let mut l=Live::new();l.persistent();l.capture_events();l.set_sensitivity(150);
        l.pointer_state((1279,360),true);
        l.event(0,2,0,20);l.event(0,2,1,-7);l.event(0,0,0,0);
        assert_eq!(l.position_pixels(),(1279,360));
        let v:Vec<_>=l.drain_packets().collect();
        assert!(matches!(v.as_slice(),[PhysicalEvent::Relative{raw:(20,-7),delta:(30,-10),gain:150}]));
        l.pointer_state((1279,360),false);
        l.event(0,2,0,100);l.event(0,0,0,0);
        assert_eq!(l.position_pixels().0,1279);
        assert!(matches!(l.drain_packets().next(),Some(PhysicalEvent::Relative{raw:(100,0),delta:(150,0),gain:150})));
        l.pointer_state((640,719),true);l.set_window_state(false,true);assert_eq!(l.edges(),(false,false));
    }
    #[test]
    fn pointer_gain_has_fractional_precision_and_bounded_motion(){
        let mut l=Live::new();l.set_sensitivity(150);let (x,y)=l.position_pixels();
        l.relative(0,1);l.relative(0,1);assert_eq!(l.position_pixels(),(x+3,y));
        l.relative(0,-1);l.relative(0,-1);assert_eq!(l.position_pixels(),(x,y));
        l.set_sensitivity(200);l.relative(1,2);assert_eq!(l.position_pixels(),(x,y+4));
        l.set_sensitivity(999);l.relative(0,i32::MAX);assert_eq!(l.position_pixels().0,1279);
        l.relative(0,-1);assert_eq!(l.position_pixels().0,1277);
    }
    #[test]
    fn maximized_edge_reveal_is_hysteretic_and_clicks_are_consumed(){
        let mut l=Live::new();l.persistent();l.capture_events();
        l.set_window_state(false,true); assert_eq!(l.edges(),(false,false));
        l.x=500;l.y=0;l.event(0,0,0,0);assert_eq!(l.edges(),(true,false));
        l.y=20;l.event(0,0,0,0);assert!(l.edges().0);
        l.event(0,1,272,1);l.event(0,1,272,0);
        assert!(!l.drain_events().any(|e|matches!(e,ultra_compositor_core::input::InputEvent::Button{..})));
        l.y=41;l.event(0,0,0,0);assert_eq!(l.edges(),(false,false));
        l.x=640;l.y=719;l.event(0,0,0,0);assert_eq!(l.edges(),(false,true));
        l.set_window_state(true,false);assert_eq!(l.edges(),(false,false));
    }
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
    fn dropped_input_recovers_without_exit_or_phantom_shortcuts(){
        use ultra_compositor_core::input::InputEvent as I;
        let mut l=Live::new();l.persistent();l.capture_events();
        l.event(0,1,125,1);l.event(0,1,18,1); // Super+E queued, not yet dispatched
        l.event(1,1,272,1);
        assert_eq!(l.launches,2);let _=l.drain_events().count();
        l.event(1,2,0,500);
        l.event(0,0,3,0); // evdev SYN_DROPPED
        assert!(!l.exit);assert_eq!(l.launches,0);
        let releases=l.drain_events().collect::<Vec<_>>();
        assert!(releases.contains(&I::Key{code:125,pressed:false}));
        assert!(releases.contains(&I::Button{code:272,pressed:false}));
        assert!(releases.iter().all(|e|matches!(e,I::Key{pressed:false,..}|I::Button{pressed:false,..})));
        l.event(0,1,50,1); // ignored until SYN_REPORT
        l.event(0,0,0,0);
        let mut actual=[0u8;96];actual[125/8]|=1<<(125%8);actual[42/8]|=1<<(42%8);
        l.resync_keys(0,actual); // physical modifiers still held
        l.event(0,1,125,2);l.event(0,1,50,1);assert!(!l.exit);
        l.event(0,1,50,0);l.event(0,1,125,0);l.event(0,1,42,0);
        l.event(1,1,272,0); // quarantined old pressed button, no new action
        l.event(0,1,125,1);l.event(0,1,18,1);
        assert_eq!(l.launches,2);assert!(!l.exit);
    }
    #[test]
    fn persistent_exit_and_real_launch(){
        let mut s=Live::new();s.persistent();s.capture_events();
        s.event(0,1,1,1);assert!(!s.exit);assert_eq!(s.shell.active,0);
        s.x=460;s.y=660;s.event(0,1,272,1);assert_eq!(s.dock_clicked,1);assert_eq!(s.launches,0);
        s.event(0,1,125,1);s.event(0,1,42,1);s.event(0,1,50,1);assert!(s.exit);
    }
    #[test]
    fn quick_control_click_is_distinct_and_consumed(){
        let mut l=Live::new();l.persistent();l.capture_events();
        let r=shell_state::PANEL_BUTTON;l.x=(r.x+10) as i32;l.y=(r.y+10) as i32;
        l.event(0,1,272,1);l.event(0,1,272,0);
        assert_eq!(l.launches,32768);assert_eq!(l.dock_clicked,0);assert_eq!(l.drain_events().count(),0);
    }
    #[test]
    fn dock_click_not_forwarded_to_live_client(){
        let mut l=Live::new();l.persistent();l.capture_events();
        let r=shell_state::dock_rect(3);l.x=(r.x+10) as i32;l.y=(r.y+10) as i32;
        l.event(0,1,272,1);l.x=100;l.y=100;l.event(0,1,272,0);
        assert_eq!(l.dock_clicked,1<<3);assert_eq!(l.drain_events().count(),0);
    }
    #[test]
    fn daily_controls_launch_real_apps() {
        let mut l=Live::new();l.persistent();
        for i in 1..7 {
            let r=shell_state::dock_rect(i);l.x=(r.x+r.w/2) as i32;l.y=(r.y+r.h/2) as i32;
            l.event(0,1,272,1);
            assert_eq!(std::mem::take(&mut l.dock_clicked),1<<i);
            assert_eq!(std::mem::take(&mut l.launches),0);
        }
        assert!(!l.shell.panel);
        l.event(0,1,125,1);l.event(0,1,28,1);l.event(0,1,28,0);
        assert_eq!(std::mem::take(&mut l.launches),4);
        l.event(0,1,18,1);l.event(0,1,18,0);assert_eq!(std::mem::take(&mut l.launches),2);
        for (code,expected) in [(48,16),(23,8),(19,64),(15,256),(35,128),(52,4096)]{
            l.event(0,1,code,1);l.event(0,1,code,0);
            assert_eq!(std::mem::take(&mut l.launches),expected);
        }
        l.event(0,2,8,1);l.event(0,2,6,2);assert_eq!(l.take_scroll(),(2,-1));
    }
    #[test]
    fn global_apps_have_exact_modifiers_and_captured_release() {
        let mut l=Live::new();l.persistent();l.capture_events();
        l.event(0,1,125,1);l.event(0,1,47,1);l.event(0,1,125,0);l.event(0,1,47,0);
        assert_eq!(l.take_extra(),shortcut_map::extra_bit(0x59)); // clipboard
        assert!(!l.drain_events().any(|e|matches!(e,ultra_compositor_core::input::InputEvent::Key{code:47,..})));
        l.event(0,1,125,1);l.event(0,1,97,1);l.event(0,1,4,1);
        assert_eq!(l.shell.active,0);
        l.event(0,1,4,0);l.event(0,1,97,0);
        l.event(0,1,36,1);l.event(0,1,36,2);l.event(0,1,36,0);
        assert_eq!(l.take_extra(),shortcut_map::extra_bit(0x65)); // games
        assert_eq!(l.take_extra(),0);
        l.event(0,1,49,1);l.event(0,1,49,0);
        assert_eq!(l.launches,1); // real editor
    }
    #[test]
    fn screenshot_is_one_shot_and_consumed(){
        let mut l=Live::new(); l.persistent();l.capture_events();
        l.event(0,1,99,1);assert!(l.take_screenshot_request());
        l.event(0,1,99,2);l.event(0,1,99,0);
        assert!(!l.take_screenshot_request());assert_eq!(l.drain_events().count(),0);
        l.event(0,1,125,1);l.event(0,1,31,1);assert!(l.take_screenshot_request());
        l.event(0,1,31,0);l.event(0,1,125,0);assert!(!l.take_screenshot_request());
        l.event(0,1,56,1);l.event(0,1,99,1);assert!(l.take_screenshot_window());assert!(!l.take_screenshot_request());
        l.event(0,1,56,0);l.event(0,1,99,0);assert!(!l.take_screenshot_window());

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

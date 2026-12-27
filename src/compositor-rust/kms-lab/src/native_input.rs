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
pub(crate) fn set_event_clock(fd:std::os::fd::RawFd)->bool{evdev_batch::set_monotonic_clock(fd)}
/// Keep the raw evdev deltas independent of the clipped screen coordinates.
#[derive(Clone,Copy,Debug)]
pub enum PhysicalEvent{
    Logical(ultra_compositor_core::input::InputEvent),
    Relative{raw:(i32,i32),delta:(i32,i32),gain:u16},
    Scroll{h:i32,v:i32},
}

const PACKET_CAPACITY:usize=256;
const URGENT_RECORD_BUDGET:usize=128;
#[derive(Clone,Copy,Default)]
struct RawRecord{kind:u16,code:u16,value:i32}
#[derive(Clone,Copy)]
struct Packet{records:[RawRecord;PACKET_CAPACITY],len:usize}
impl Default for Packet{fn default()->Self{Self{records:[RawRecord::default();PACKET_CAPACITY],len:0}}}
#[derive(Default)]
struct InputStats{
    normal_records:u64,urgent_records:u64,urgent_packets:u64,urgent_rounds:u64,
    scene_gate_deferrals:u64,deferred_records:u64,packet_overflows:u64,
    kernel_age:crate::direct_present::Timing,unknown_age:u64,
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
    packets:[Packet;32],
    deferred:[RawRecord;evdev_batch::CAPACITY],
    deferred_len:usize,deferred_device:usize,pending_cursor:usize,
    monotonic_mask:u32,stats:InputStats,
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
            packets:[Packet::default();32],deferred:[RawRecord::default();evdev_batch::CAPACITY],deferred_len:0,deferred_device:0,pending_cursor:0,monotonic_mask:0,stats:InputStats::default(),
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
             {
                 let tray=shell_state::DOCK;
                 (y>=717 && (tray.x..tray.x+tray.w).contains(&x))
                     || (old.1 && y>=tray.y-10 && (tray.x-20..tray.x+tray.w+20).contains(&x))
             })
        }else{(false,false)};
        self.dirty|=old!=self.edges;
    }
    fn edge_hit(&self)->bool{
        let(x,y)=self.chrome_pos();
        !self.constrained&&!self.top_layer_hit()&&((self.edges.0&&y<40)||(self.edges.1&&shell_state::DOCK.contains(x,y)))
    }
    pub fn persistent(&mut self){self.persistent=true;self.set_sensitivity(150);self.shell.active=0;self.shell.panel=false;self.dirty=true;}
    pub fn set_monotonic_mask(&mut self,mask:u32){self.monotonic_mask=mask;}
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
    #[cfg(test)]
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
        for(j,p) in self.packets.iter_mut().enumerate(){if p.len>0{self.dropped[j]=true;}p.len=0;}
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
                        shortcut_map::Action::ToggleEffects=>{
                            self.shell.reduced = !self.shell.reduced;
                            self.dirty = true;
                        }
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
                let (x,y)=self.chrome_pos();shell_state::DOCK.contains(x,y)||shell_state::workspace_at(x,y).is_some()||shell_state::PANEL_BUTTON.contains(x,y)||shell_state::WINDOWS_MENU.contains(x,y)
            })){self.edge_buttons|=mask;}
            if self.edge_buttons&mask!=0{suppress=true;if value==0{self.edge_buttons&=!mask;}}
        }
        if self.capture&&!suppress {
            use ultra_compositor_core::input::InputEvent as I;
            let event = match (kind, code, value) {
                (0, 0, _) => {
                    self.flush_motion(i);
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
                    if let Some(i)=shell_state::dock_at(x,y){self.dock_clicked|=1<<i;return;}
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
    fn flush_motion(&mut self,i:usize){
        if !self.capture{return;}
        let raw=std::mem::take(&mut self.raw_motion[i]);
        let delta=std::mem::take(&mut self.adjusted_motion[i]);
        if raw!=(0,0){self.events.push(PhysicalEvent::Relative{raw,delta,gain:self.sensitivity});}
        let(h,v)=std::mem::take(&mut self.scroll);
        if h!=0||v!=0{self.events.push(PhysicalEvent::Scroll{h,v});}
    }
    /// Only complete SYN_REPORT packets can change focus, cursor or shortcuts.
    /// A read budget or timeout may split an evdev report; keep its tail private
    /// until the report ends. Overflow enters the same conservative resync as
    /// SYN_DROPPED, instead of synthesizing a press.
    fn ingest(&mut self,i:usize,fd:std::os::fd::RawFd,r:RawRecord)->bool{
        let syn=r.kind==0&&r.code==0;
        if r.kind==0&&r.code==3{self.reset_after_drop(i);return true;}
        if self.dropped[i]{
            if syn{
                self.event(i,0,0,0);
                let mut bits=[0u8;96];
                if unsafe{libc::ioctl(fd,0x80604518u32 as libc::Ioctl,bits.as_mut_ptr())}>=0{self.resync_keys(i,bits);}
                else{eprintln!("GRAFITO_INPUT_RESYNC_QUERY_FAIL session_preserved=true");}
            }
            return false;
        }
        if syn{
            let n=self.packets[i].len;self.packets[i].len=0;
            if n==0{return false;}
            for j in 0..n{
                let e=self.packets[i].records[j];
                // Motion before a click/key stays before it on the wire.
                if e.kind==1{self.flush_motion(i);}
                self.event(i,e.kind,e.code,e.value);
                if self.exit{break;}
            }
            if !self.exit{self.event(i,0,0,0);}
            return true;
        }
        let p=&mut self.packets[i];
        if p.len>=PACKET_CAPACITY{
            self.stats.packet_overflows=self.stats.packet_overflows.saturating_add(1);
            self.reset_after_drop(i);return true;
        }
        p.records[p.len]=r;p.len+=1;false
    }
    fn refresh_clock(&mut self){
        if self.clock.elapsed().as_secs()>=60{self.clock=Instant::now();self.dirty=true;}
    }
    /// Drain routed packets in order; update the accepted cursor and focus
    /// before admitting another hardware report. App launches, disk reads,
    /// screenshot encoding, and LEDs remain in the ordinary Prepare phase.
    pub fn route_to_wayland(&mut self,s:&mut grafito_wayland_lab::native::NativeSession)->bool{
        let before=s.workspace();
        for e in self.drain_packets(){
            match e{
                PhysicalEvent::Logical(event)=>{s.route(event);}
                PhysicalEvent::Relative{raw,delta,gain}=>{s.route_relative(raw,delta,gain);}
                PhysicalEvent::Scroll{h,v}=>s.scroll(h,v),
            }
        }
        if self.shell.active!=s.workspace(){s.switch(self.shell.active);}
        self.pointer_state(s.pointer_position(),s.pointer_constrained());
        self.set_window_state(s.fullscreen(),s.maximized());
        before!=s.workspace()
    }
    pub fn synchronize_wayland(&mut self,s:&grafito_wayland_lab::native::NativeSession){
        self.set_top_layer_rects(s.top_layer_rects());
        self.set_window_state(s.fullscreen(),s.maximized());
        self.pointer_state(s.pointer_position(),s.pointer_constrained());
    }
    pub fn poll(&mut self,files:&[File],mut on_packet:impl FnMut(&mut Self)->Res<bool>)->Res<bool>{
        self.poll_inner(files,u32::MAX,false,&mut on_packet)
    }
    pub fn poll_pending(&mut self,files:&[File],s:&mut grafito_wayland_lab::native::NativeSession)->Res<bool>{
        if self.exit||self.deferred_len!=0{return Ok(false);}
        if !s.pending_input_allowed(){
            self.stats.scene_gate_deferrals=self.stats.scene_gate_deferrals.saturating_add(1);
            return Ok(false);
        }
        let mask=evdev_batch::ready_mask(files)?;
        if mask==0{return Ok(false);}
        self.synchronize_wayland(s);
        let mut changed=false;let mut routed=false;
        self.stats.urgent_rounds=self.stats.urgent_rounds.saturating_add(1);
        self.poll_inner(files,mask,true,&mut |input|{
            changed|=input.route_to_wayland(s);routed=true;
            Ok(s.pending_input_allowed())
        })?;
        if routed{s.flush_pending_input()?;}
        Ok(changed)
    }
    fn poll_inner(&mut self,files:&[File],mask:u32,urgent:bool,on_packet:&mut dyn FnMut(&mut Self)->Res<bool>)->Res<bool>{
        if files.is_empty()||files.len()>32{return Err("input devices outside bounds".into());}
        if self.exit{return Ok(false);}
        use evdev_batch::{Batch,Read,DEVICE_BUDGET};
        if !urgent&&self.deferred_len>0{
            let n=self.deferred_len;let i=self.deferred_device;self.deferred_len=0;
            for j in 0..n{
                if self.ingest(i,files[i].as_raw_fd(),self.deferred[j]){
                    if !on_packet(self)?{return Err("prepare callback refused packet".into());}
                    if self.exit{return Ok(false);}
                }
            }
        }
        let mut batch=Batch::new();
        let mut total=if urgent{URGENT_RECORD_BUDGET}else{usize::MAX};
        let start=if urgent{self.pending_cursor%files.len()}else{0};
        for k in 0..files.len(){
            if total==0{break;}
            let i=(start+k)%files.len();
            if mask&(1u32<<i)==0{continue;}
            let fd=files[i].as_raw_fd();
            let mut remaining=if urgent{evdev_batch::CAPACITY.min(total)}else{DEVICE_BUDGET};
            for _ in 0..DEVICE_BUDGET {
                if remaining==0||total==0{break;}
                let count=match batch.read(fd,remaining.min(total))?{
                    Read::Records(n)=>n,Read::WouldBlock=>break,Read::Interrupted=>continue,
                };
                remaining-=count;total=total.saturating_sub(count);
                if urgent{self.stats.urgent_records=self.stats.urgent_records.saturating_add(count as u64);}
                else{self.stats.normal_records=self.stats.normal_records.saturating_add(count as u64);}
                let now=if self.monotonic_mask&(1u32<<i)!=0{evdev_batch::monotonic_us()}else{None};
                for ev in batch.records(count).iter().filter(|ev|ev.type_==0&&ev.code==0){
                    if let Some(age)=now.and_then(|t|evdev_batch::event_age_us(ev,t)){self.stats.kernel_age.record_us(age);}
                    else{self.stats.unknown_age=self.stats.unknown_age.saturating_add(1);}
                }
                for (j,ev) in batch.records(count).iter().enumerate(){
                    let r=RawRecord{kind:ev.type_,code:ev.code,value:ev.value};
                    if self.ingest(i,fd,r){
                        if urgent{self.stats.urgent_packets=self.stats.urgent_packets.saturating_add(1);}
                        let proceed=on_packet(self)?;
                        if self.exit{return Ok(false);}
                        if !proceed{
                            if !urgent{return Err("prepare callback refused packet".into());}
                            // We already read a bounded batch from the kernel.
                            // Keep every unprocessed record for normal Prepare.
                            self.deferred_len=count-j-1;self.deferred_device=i;
                            for (dst,src) in self.deferred.iter_mut().zip(&batch.records(count)[j+1..]){
                                *dst=RawRecord{kind:src.type_,code:src.code,value:src.value};
                            }
                            self.stats.deferred_records=self.stats.deferred_records.saturating_add(self.deferred_len as u64);
                            self.pending_cursor=(i+1)%files.len();return Ok(true);
                        }
                    }
                }
            }
            if urgent{self.pending_cursor=(i+1)%files.len();}
        }
        if !urgent{self.refresh_clock();}
        Ok(!self.exit)
    }
    pub fn report_input(&self){
        let s=&self.stats;
        println!("GRAFITO_INPUT_PHASES normal_records={} urgent_records={} urgent_packets={} urgent_rounds={} scene_gate_deferrals={} deferred_records={} packet_overflows={} kernel_age_samples={} kernel_age_unavailable={} kernel_age_mean_us={} kernel_age_p95_ms={:?} kernel_age_max_us={} scope=evdev_packet_read_age_not_end_to_end",s.normal_records,s.urgent_records,s.urgent_packets,s.urgent_rounds,s.scene_gate_deferrals,s.deferred_records,s.packet_overflows,s.kernel_age.count,s.unknown_age,s.kernel_age.mean_us(),s.kernel_age.percentile_ms(95),s.kernel_age.max_us);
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
            if unsafe{libc::ioctl(f.as_raw_fd(),0x80014531u32 as libc::Ioctl,&mut bits)}<0||bits&7==0{continue;}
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
    fn pair()->(std::os::unix::net::UnixStream,File){
        use std::os::fd::OwnedFd;
        let(tx,rx)=std::os::unix::net::UnixStream::pair().unwrap();rx.set_nonblocking(true).unwrap();
        (tx,File::from(OwnedFd::from(rx)))
    }
    fn write_records(tx:&mut std::os::unix::net::UnixStream,records:&[(u16,u16,i32)]){
        use std::io::Write;
        let mut events=Vec::new();
        for &(kind,code,value) in records{
            let mut e:libc::input_event=unsafe{std::mem::zeroed()};
            e.type_=kind;e.code=code;e.value=value;events.push(e);
        }
        let bytes=unsafe{std::slice::from_raw_parts(events.as_ptr().cast::<u8>(),events.len()*std::mem::size_of::<libc::input_event>())};
        tx.write_all(bytes).unwrap();
    }
    #[test]
    fn partial_report_does_not_move_or_emit_and_motion_precedes_click(){
        let(mut tx,rx)=pair();let f=[rx];let mut l=Live::new();l.capture_events();
        let original=l.position_pixels();let mut out=Vec::new();
        write_records(&mut tx,&[(2,0,5)]);
        l.poll(&f,|l|{out.extend(l.drain_packets());Ok(true)}).unwrap();
        assert_eq!(l.position_pixels(),original);assert!(out.is_empty());
        write_records(&mut tx,&[(2,1,-3),(1,272,1),(0,0,0)]);
        l.poll(&f,|l|{out.extend(l.drain_packets());Ok(true)}).unwrap();
        assert!(matches!(out.as_slice(),[PhysicalEvent::Relative{raw:(5,-3),..},PhysicalEvent::Logical(ultra_compositor_core::input::InputEvent::Button{code:272,pressed:true})]));
        assert_eq!(l.position_pixels(),(original.0+5,original.1-3));
    }
    #[test]
    fn urgent_deferral_preserves_consumed_tail_and_order(){
        use ultra_compositor_core::input::InputEvent as I;
        let(mut tx,rx)=pair();let f=[rx];let mut l=Live::new();l.capture_events();
        write_records(&mut tx,&[(1,30,1),(0,0,0),(1,30,0),(0,0,0),(2,0,6),(0,0,0)]);
        assert_eq!(evdev_batch::ready_mask(&f).unwrap(),1);
        let mut out=Vec::new();
        assert!(l.poll_inner(&f,1,true,&mut|l|{out.extend(l.drain_packets());Ok(false)}).unwrap());
        assert!(matches!(out.as_slice(),[PhysicalEvent::Logical(I::Key{code:30,pressed:true})]));
        assert_eq!(l.deferred_len,4);
        l.poll(&f,|l|{out.extend(l.drain_packets());Ok(true)}).unwrap();
        assert!(matches!(out.as_slice(),[PhysicalEvent::Logical(I::Key{pressed:true,..}),PhysicalEvent::Logical(I::Key{pressed:false,..}),PhysicalEvent::Relative{raw:(6,0),..}]));
        assert_eq!(l.deferred_len,0);assert_eq!(l.stats.deferred_records,4);
        assert_eq!(evdev_batch::ready_mask(&f).unwrap(),0);
    }
    #[test]
    fn incomplete_report_overflow_and_cross_device_drop_quarantine(){
        let mut l=Live::new();l.persistent();l.capture_events();
        assert!(!l.ingest(1,-1,RawRecord{kind:1,code:30,value:1}));
        assert!(l.ingest(0,-1,RawRecord{kind:0,code:3,value:0}));
        assert!(l.dropped[0]&&l.dropped[1]);
        assert_eq!(l.drain_events().count(),0);
        l.ingest(1,-1,RawRecord{kind:0,code:0,value:0});
        assert!(!l.dropped[1]);
        for _ in 0..PACKET_CAPACITY{assert!(!l.ingest(1,-1,RawRecord{kind:2,code:0,value:1}));}
        assert!(l.ingest(1,-1,RawRecord{kind:1,code:30,value:1}));
        assert!(l.dropped[1]);assert_eq!(l.stats.packet_overflows,1);
        assert_eq!(l.drain_events().count(),0);
    }
    #[test]
    fn urgent_budget_round_robins_ready_devices(){
        let(mut ta,a)=pair();let(mut tb,b)=pair();let mut l=Live::new();l.capture_events();let f=[a,b];
        let records:Vec<_>=(0..24).flat_map(|_|[(2,0,1),(0,0,0)]).collect();
        write_records(&mut ta,&records);write_records(&mut tb,&records);
        assert_eq!(evdev_batch::ready_mask(&f).unwrap(),3);
        let mut n=0;
        l.poll_inner(&f,3,true,&mut|l|{n+=l.drain_packets().count();Ok(true)}).unwrap();
        assert_eq!(l.stats.urgent_records,64);assert_eq!(n,32);
        l.poll(&f,|l|{n+=l.drain_packets().count();Ok(true)}).unwrap();
        assert_eq!(n,48);assert_eq!(l.stats.normal_records,32);
    }
    #[test]
    #[ignore="QEMU-only uinput device fixture and actual evdev clock"]
    fn virtual_evdev_kernel_clock_and_records()->Res<()>{
        use std::{os::unix::fs::OpenOptionsExt,time::Duration};
        use ultra_compositor_core::input::InputEvent as I;
        let vendor=std::fs::read_to_string("/sys/class/dmi/id/sys_vendor")?;
        if !vendor.contains("QEMU"){return Err("virtual evdev fixture restricted to QEMU".into());}
        let path=std::env::var("GRAFITO_TEST_EVDEV")?;
        let name=std::path::Path::new(&path).file_name().and_then(|s|s.to_str()).ok_or("event name")?;
        if !path.starts_with("/dev/input/event")||!name.strip_prefix("event").is_some_and(|n|!n.is_empty()&&n.bytes().all(|b|b.is_ascii_digit())){return Err("not fixture event node".into());}
        if std::fs::read_to_string(format!("/sys/class/input/{name}/device/name"))?.trim()!="Grafito fixture virtual"{return Err("not authorized synthetic device".into());}
        let file=std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK|libc::O_NOFOLLOW).open(path)?;
        assert!(set_event_clock(file.as_raw_fd()),"real EVIOCSCLOCKID failed");
        let files=[file];let mut l=Live::new();l.capture_events();l.set_monotonic_mask(1);
        std::fs::write("/tmp/grafito-input-reader-ready",b"ok")?;
        let mut out=Vec::new();let deadline=Instant::now()+Duration::from_secs(5);
        while out.len()<5{
            if Instant::now()>=deadline{return Err("synthetic evdev fixture timeout".into());}
            let ready=evdev_batch::ready_mask(&files)?;
            if ready!=0{l.poll_inner(&files,ready,true,&mut|l|{out.extend(l.drain_packets());Ok(true)})?;}
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(matches!(out.as_slice(),[
            PhysicalEvent::Relative{raw:(3,-2),..},
            PhysicalEvent::Logical(I::Button{code:272,pressed:true}),
            PhysicalEvent::Logical(I::Button{code:272,pressed:false}),
            PhysicalEvent::Logical(I::Key{code:30,pressed:true}),
            PhysicalEvent::Logical(I::Key{code:30,pressed:false})]));
        assert_eq!(l.stats.kernel_age.count,3);
        assert_eq!(l.stats.urgent_packets,3);
        std::fs::write("/tmp/grafito-input-reader-done",b"ok")?;
        println!("GRAFITO_REAL_EVDEV_INPUT_PASS clock_monotonic=true reports=3 ordered=true scope=qemu_uinput_virtual_device");
        l.report_input();Ok(())
    }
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
        s.x=440;s.y=660;s.event(0,1,272,1);assert_eq!(s.dock_clicked,1);assert_eq!(s.launches,0);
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
    fn workspace_click_and_release_stay_in_shell() {
        let mut l=Live::new();l.persistent();l.capture_events();
        let r=shell_state::workspace_rect(4);
        l.x=i32::from(r.x+8);l.y=i32::from(r.y+8);
        l.event(0,1,272,1);l.x=128;l.y=220;l.event(0,1,272,0);
        assert_eq!(l.shell.active,4);
        assert_eq!(l.drain_events().count(),0);
    }
    #[test]
    fn daily_controls_launch_real_apps() {
        let mut l=Live::new();l.persistent();
        for i in 1..ultra_compositor_core::dock::SLOTS {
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
    fn effects_toggle_once_and_restore_configured_material(){
        let mut l=Live::new();l.persistent();l.capture_events();
        l.shell.glass=true;
        for reduced in [true,false] {
            l.event(0,1,125,1);l.event(0,1,42,1);
            l.event(0,1,30,1);l.event(0,1,30,2);
            l.event(0,1,42,0);l.event(0,1,125,0);l.event(0,1,30,0);
            assert_eq!(l.shell.reduced,reduced);
            assert_eq!(l.shell.effective_glass(),!reduced);
            assert!(l.shell.glass && l.take_dirty());
            assert!(!l.drain_events().any(|e|matches!(e,ultra_compositor_core::input::InputEvent::Key{code:30,..})));
        }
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

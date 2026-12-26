// SPDX-License-Identifier: GPL-2.0-only
//! Native Wayland protocol adapter. wl_shm buffers only; never captures a framebuffer.
use super::*;
use smithay::{
    backend::renderer::utils::with_renderer_surface_state,
    reexports::wayland_server::protocol::wl_shm, wayland::shm::with_buffer_contents,
};
use std::{os::unix::fs::MetadataExt, path::Path};
pub use smithay::backend::allocator::{Buffer as AllocatorBuffer,Format as DmaFormat,Fourcc as DmaFourcc,Modifier as DmaModifier,dmabuf::{Dmabuf,WeakDmabuf,DmabufFlags as DmaFlags}};
pub struct DmaWindow {
    pub buffer:Dmabuf,
    pub origin:(i32,i32),
    pub clip:Rect,
    pub size:(i32,i32),
}
pub use smithay::input::pointer::CursorIcon;
/// Cursor data is independent of desktop/window buffers and bounded to 128px.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CursorFrame {
    Hidden,
    Named(CursorIcon),
    Image{width:u32,height:u32,hotspot:(i32,i32),scale:u32,argb:Vec<u32>},
}
impl Default for CursorFrame{fn default()->Self{Self::Named(CursorIcon::Default)}}
pub const WIDTH: usize = 1280;
pub const HEIGHT: usize = 720;
pub struct NativeSession {
    display: Display<State>,
    state: State,
    output: Output,
    listener: ListeningSocket,
    started: Instant,
    atlas: Vec<u8>,
    width:usize,height:usize,
    pub generation: u64,
    pub atlas_generation:u64,
    pub atlas_rebuilds:u64,
    pub atlas_skips:u64,
    shm_cache:Vec<(WlSurface,Rect,(i32,i32))>,
    shm_epoch:u64,
    cached_shm_surfaces:usize,
    pub copied: u64,
    pub presented: u64,
    pub windows: usize,
    pub surfaces: usize,
    dirty: bool,
    dma_windows:Vec<DmaWindow>,
}
impl NativeSession {
    pub fn new(runtime: &Path) -> Result<Self> { Self::new_with_refresh(runtime,60_000) }
    pub fn new_with_refresh(runtime: &Path, refresh:i32) -> Result<Self> { Self::new_with_mode(runtime,WIDTH as u32,HEIGHT as u32,refresh) }
    pub fn new_with_mode(runtime:&Path,width:u32,height:u32,refresh:i32)->Result<Self>{
        if width<640||height<360||width>3840||height>2160{return Err("invalid native display dimensions".into());}
        if !(30_000..=240_000).contains(&refresh){return Err("invalid output refresh".into());}
        let md = std::fs::symlink_metadata(runtime)?;
        // Caller provides a private runtime owned by the actual session uid.
        if !md.is_dir() || md.mode() & 0o077 != 0 || md.uid() != unsafe { libc::geteuid() } {
            return Err("private Wayland runtime required".into());
        }
        let display = Display::<State>::new()?;
        let dh = display.handle();
        let mut seats = SeatState::<State>::new();
        let mut seat = seats.new_wl_seat(&dh, "grafito");
        let kbd=seat.add_keyboard(Default::default(), 200, 25)?;
        let mut mods=kbd.modifier_state();mods.num_lock=true;kbd.set_modifier_state(mods);
        seat.add_pointer();
        let _cursor_shape=smithay::wayland::cursor_shape::CursorShapeManagerState::new::<State>(&dh);
        let mut state = State {
            seats,
            seat,
            cursor_image:CursorImageStatus::default_named(),
            data_device: DataDeviceState::new::<State>(&dh),
            display_handle: dh.clone(),
            input: InputRouter::default(),
            layout: LayoutBuffer::default(),
            shortcuts: Shortcuts::default(),
            drag:None,shm_epoch:0,suppressed_buttons:0,output_size:(width as i32,height as i32),
            audio: None,
            compositor: CompositorState::new::<State>(&dh),
            shm: ShmState::new::<State>(&dh, vec![]),
            dmabuf:smithay::wayland::dmabuf::DmabufState::new(),dma_import:None,
            shell: XdgShellState::new::<State>(&dh),
            _output_manager: OutputManagerState::new_with_xdg_output::<State>(&dh),
            layer_shell: WlrLayerShellState::new::<State>(&dh),
            status_path: None,
            native_chrome: true,
            #[cfg(feature = "xwayland")]
            x11: x11::X11State::new(&dh, false),
            policy: Desktop::default(),
            windows: vec![],
            next_id: 1,
            space: Space::default(),
            commits: 0,
            frames: 0,
        };
        let output = Output::new(
            "GRAFITO".into(),
            PhysicalProperties {
                size: (0, 0).into(),
                subpixel: Subpixel::Unknown,
                make: "ULTRA".into(),
                model: "Grafito Vulkan".into(),
            },
        );
        output.create_global::<State>(&dh);
        let mode = Mode {
            size: (width as i32,height as i32).into(),
            refresh,
        };
        output.change_current_state(
            Some(mode),
            Some(Transform::Normal),
            None,
            Some((0, 0).into()),
        );
        output.set_preferred(mode);
        state.space.map_output(&output, (0, 0));
        state
            .policy
            .switch(ultra_compositor_core::Workspace::new(3).unwrap());
        state.reflow();
        let listener = ListeningSocket::bind_absolute(runtime.join("grafito-live"))?;
        println!("GRAFITO_NATIVE_WAYLAND_READY socket=grafito-live scope=wl_shm");
        Ok(Self {
            display,
            state,
            output,
            listener,
            started: Instant::now(),
            atlas: vec![0; width as usize * height as usize * 4],
            width:width as usize,height:height as usize,
            generation: 0,
            atlas_generation:0,atlas_rebuilds:0,atlas_skips:0,
            shm_cache:Vec::new(),shm_epoch:0,cached_shm_surfaces:0,
            copied: 0,
            presented: 0,
            windows: 0,
            surfaces: 0,
            dirty: true,
            dma_windows:Vec::new(),
        })
    }
    /// Advertise only formats queried from and actually importable by the GPU.
    pub fn enable_dmabuf(&mut self,device:u64,formats:Vec<DmaFormat>,import:Box<dyn FnMut(&Dmabuf)->bool>)->Result<()>{
        if formats.is_empty(){return Err("no importable DMA-BUF format".into());}
        let feedback=smithay::wayland::dmabuf::DmabufFeedbackBuilder::new(device as libc::dev_t,formats).build()?;
        self.state.dmabuf.create_global_with_default_feedback::<State>(&self.display.handle(),&feedback);
        self.state.dma_import=Some(import);
        Ok(())
    }
    pub fn dma_windows(&self)->&[DmaWindow]{&self.dma_windows}
    /// Honor client cursor visibility, named shapes and valid wl_shm cursor
    /// images. Compositor drag uses a named resize/move cursor.
    pub fn cursor_frame(&self)->CursorFrame {
        use smithay::input::pointer::CursorImageSurfaceData;
        if let Some((drag,_))=self.state.drag {
            return CursorFrame::Named(if drag.button==273{CursorIcon::NwseResize}else{CursorIcon::Move});
        }
        if self.state.seat.get_pointer().and_then(|p|p.current_focus()).is_none(){
            return CursorFrame::default();
        }
        match &self.state.cursor_image {
            CursorImageStatus::Hidden=>CursorFrame::Hidden,
            CursorImageStatus::Named(icon)=>CursorFrame::Named(*icon),
            CursorImageStatus::Surface(surface)=>{
                let hotspot=with_states(surface,|s|s.data_map.get::<CursorImageSurfaceData>()
                    .and_then(|a|a.lock().ok().map(|a|(a.hotspot.x,a.hotspot.y)))).unwrap_or((0,0));
                with_renderer_surface_state(surface,|s|{
                    let scale=s.buffer_scale();
                    if !(1..=4).contains(&scale)||s.buffer_transform()!=Transform::Normal{return None;}
                    let Some(buffer)=s.buffer()else{return Some(CursorFrame::Hidden);};
                    with_buffer_contents(buffer,|ptr,len,d|{
                        if !matches!(d.format,wl_shm::Format::Argb8888|wl_shm::Format::Xrgb8888){return None;}
                        let w=usize::try_from(d.width).ok()?;let h=usize::try_from(d.height).ok()?;
                        let stride=usize::try_from(d.stride).ok()?;let off=usize::try_from(d.offset).ok()?;
                        if !(1..=128).contains(&w)||!(1..=128).contains(&h)||stride<w*4||off.checked_add((h-1).checked_mul(stride)?)?.checked_add(w*4)?>len{return None;}
                        if hotspot.0.abs_diff(0)>128||hotspot.1.abs_diff(0)>128{return None;}
                        let mut argb=Vec::with_capacity(w*h);
                        for y in 0..h {
                            for x in 0..w {
                                let pixel=unsafe{std::ptr::read_unaligned(ptr.add(off+y*stride+x*4).cast::<u32>())};
                                argb.push(if d.format==wl_shm::Format::Xrgb8888{pixel|0xff000000}else{pixel});
                            }
                        }
                        Some(CursorFrame::Image{width:w as u32,height:h as u32,hotspot,scale:scale as u32,argb})
                    }).ok().flatten()
                }).flatten().unwrap_or_default()
            }
        }
    }
    pub fn scroll(&mut self,h:i32,v:i32){
        use smithay::{backend::input::{Axis,AxisSource},input::pointer::AxisFrame};
        if h==0&&v==0{return;}
        if let Some(pointer)=self.state.seat.get_pointer(){
            let mut frame=AxisFrame::new(self.started.elapsed().as_millis() as u32).source(AxisSource::Wheel);
            if h!=0{frame=frame.value(Axis::Horizontal,h as f64*15.).v120(Axis::Horizontal,h.saturating_mul(120));}
            if v!=0{frame=frame.value(Axis::Vertical,v as f64*15.).v120(Axis::Vertical,v.saturating_mul(120));}
            pointer.axis(&mut self.state,frame);pointer.frame(&mut self.state);
        }
    }
    pub fn route(&mut self, event: InputEvent) -> bool {
        let accepted = self
            .state
            .route_input(event, self.started.elapsed().as_millis() as u32);
        accepted
    }
    pub fn switch(&mut self, n: u8) {
        if let Ok(ws) = ultra_compositor_core::Workspace::new(n + 1) {
            if self.state.policy.active() != ws {
                self.state.policy.switch(ws);
                self.state.reflow();
                let focus = self
                    .state
                    .policy
                    .focused()
                    .and_then(|id| self.state.windows.iter().find(|w| w.id == id))
                    .and_then(|w| KeyboardFocus::for_window(&w.window));
                if let Some(kbd) = self.state.seat.get_keyboard() {
                    kbd.set_focus(&mut self.state, focus, SERIAL_COUNTER.next_serial());
                }
            }
        }
    }
    pub fn focused_rect(&self)->Option<Rect>{
        let id=self.state.policy.focused()?;
        self.state.layout.iter().find(|p|p.id==id).map(|p|p.rect)
    }
    pub fn request_frame(&mut self){self.state.policy.invalidate_output();}
    pub fn workspace_status(&self)->(u16,usize,usize,usize){
        (self.state.policy.occupied_workspaces(),self.state.policy.active_window_count(),self.state.layout.len(),self.state.policy.active_minimized_count())
    }
    pub fn fullscreen(&self)->bool{self.state.policy.is_fullscreen()}
    pub fn maximized(&self)->bool{!self.fullscreen()&&self.state.policy.focused().is_some_and(|id|self.state.policy.is_maximized(id))}
    pub fn leds(&self)->[Option<bool>;3]{
        self.state.seat.get_keyboard().map(|k|{let l=k.led_state();[l.num,l.caps,l.scroll]}).unwrap_or([None;3])
    }
    pub fn workspace(&self) -> u8 {
        self.state.policy.active().number() - 1
    }
    pub fn atlas(&self) -> &[u8] {
        &self.atlas
    }
    /// Sleep until Wayland or physical input is ready. Seat revocation is checked
    /// by the outer compositor at least every 40 ms (no indefinite idle sleep).
    pub fn wait_for_activity(&self,files:&[std::fs::File])->Result<()>{
        use rustix::event::{poll,PollFd,PollFlags,Timespec};
        let mut fds=Vec::with_capacity(files.len()+2);
        fds.push(PollFd::new(&self.listener,PollFlags::IN));
        fds.push(PollFd::new(&self.display,PollFlags::IN));
        for f in files {fds.push(PollFd::new(f,PollFlags::IN));}
        match poll(&mut fds,Some(&Timespec{tv_sec:0,tv_nsec:40_000_000})){
            Ok(_)=>Ok(()),Err(rustix::io::Errno::INTR)=>Ok(()),Err(e)=>Err(e.into()),
        }
    }
    pub fn pump(&mut self) -> Result<bool> {
        for _ in 0..8 {
            let Some(stream) = self.listener.accept()? else {
                break;
            };
            self.display
                .handle()
                .insert_client(stream, Arc::new(ClientState::default()))?;
        }
        self.display.dispatch_clients(&mut self.state)?;
        self.display.flush_clients()?;
        if self.state.policy.take_frame().is_some() {
            self.dirty = true;
        }
        if !self.dirty {
            return Ok(false);
        }
        self.dirty = false;
        self.generation = self.generation.saturating_add(1);
        self.dma_windows.clear();
        let mut shm=Vec::new();
        self.windows = self.state.windows.len();
        self.surfaces = 0;
        for w in self.state.space.elements() {
            let Some(root) = window_surface(w) else {
                continue;
            };
            let Some(loc) = self.state.space.element_location(w) else {
                continue;
            };
            let geometry = w.geometry();
            let Some(placement) = self
                .state
                .windows
                .iter()
                .find(|s| &s.window == w)
                .and_then(|s| self.state.layout.iter().find(|p| p.id == s.id))
            else {
                continue;
            };
            let clip = placement.rect;
            let offset = (loc.x - geometry.loc.x, loc.y - geometry.loc.y);
            let dma=with_renderer_surface_state(&root,|state|{
                let b=state.buffer()?;
                let d=smithay::wayland::dmabuf::get_dmabuf(b).ok()?;
                let size=d.size();let scale=state.buffer_scale();
                if scale<1||state.buffer_transform()!=Transform::Normal||size.w%scale!=0||size.h%scale!=0{return None}
                Some(DmaWindow{buffer:d.clone(),origin:offset,clip,size:(size.w/scale,size.h/scale)})
            }).flatten();
            if let Some(dma)=dma {
                self.surfaces+=1;
                self.dma_windows.push(dma);
                continue;
            }
            let supported=with_renderer_surface_state(&root,|state|state.buffer().is_some()&&state.buffer_scale()==1&&state.buffer_transform()==Transform::Normal).unwrap_or(false);
            if supported{shm.push((root,clip,offset));}
        }
        // An accelerated client may commit at display frequency while GTK
        // windows are unchanged. Reuse their cached pixels/texture instead of
        // copying and uploading a full 3.5 MiB atlas for every GPU commit.
        let cache_dirty=shm!=self.shm_cache||(!shm.is_empty()&&self.shm_epoch!=self.state.shm_epoch);
        if !cache_dirty {
            self.atlas_skips=self.atlas_skips.saturating_add(1);
            self.surfaces+=self.cached_shm_surfaces;
            return Ok(true);
        }
        self.shm_epoch=self.state.shm_epoch;
        self.atlas.fill(0);
        self.atlas_generation=self.atlas_generation.saturating_add(1);
        self.atlas_rebuilds=self.atlas_rebuilds.saturating_add(1);
        self.cached_shm_surfaces=0;
        for (root,clip,offset) in &shm {
            let copied = with_renderer_surface_state(root, |state| {
                let Some(buffer) = state.buffer() else {
                    return 0;
                };
                // This first native adapter supports normal scale=1 shm top-level buffers.
                // Unsupported transforms are never guessed or treated as a valid client.
                if state.buffer_scale() != 1 || state.buffer_transform() != Transform::Normal {
                    return 0;
                }
                with_buffer_contents(buffer, |ptr, len, d| {
                    let format = match d.format {
                        wl_shm::Format::Argb8888 => true,
                        wl_shm::Format::Xrgb8888 => false,
                        _ => return 0,
                    };
                    let (Ok(w), Ok(h), Ok(stride), Ok(off)) = (
                        usize::try_from(d.width),
                        usize::try_from(d.height),
                        usize::try_from(d.stride),
                        usize::try_from(d.offset),
                    ) else {
                        return 0;
                    };
                    if w == 0
                        || h == 0
                        || w > 4096
                        || h > 4096
                        || stride < w * 4
                        || off
                            .checked_add((h - 1) * stride)
                            .and_then(|x| x.checked_add(w * 4))
                            .is_none_or(|end| end > len)
                    {
                        return 0;
                    }
                    // Shared pool may be mutated by a client; never build a Rust reference into it.
                    // Copy bounded rows into our private rgba atlas; DRM images are not mapped or read.
                    let mut row = vec![0u8; w * 4];
                    let mut copied = 0;
                    for y in 0..h {
                        let dy = offset.1.saturating_add(y as i32);
                        if dy < clip.y() as i32
                            || dy >= (clip.y() + clip.height()) as i32
                            || dy < 0
                            || dy >= self.height as i32
                        {
                            continue;
                        }
                        unsafe {
                            std::ptr::copy_nonoverlapping(
                                ptr.add(off + y * stride),
                                row.as_mut_ptr(),
                                w * 4,
                            )
                        }
                        for (x, src) in row.chunks_exact(4).enumerate() {
                            let dx = offset.0.saturating_add(x as i32);
                            if dx < clip.x() as i32
                                || dx >= (clip.x() + clip.width()) as i32
                                || dx < 0
                                || dx >= self.width as i32
                            {
                                continue;
                            }
                            let a = if format { src[3] } else { 255 };
                            let i = (dy as usize * self.width + dx as usize) * 4;
                            let dst = &mut self.atlas[i..i + 4];
                            let inv = 255 - u32::from(a);
                            for (k, v) in [src[2], src[1], src[0]].into_iter().enumerate() {
                                dst[k] = (u32::from(v.min(a)) + u32::from(dst[k]) * inv / 255)
                                    .min(255) as u8
                            }
                            dst[3] = (u32::from(a) + u32::from(dst[3]) * inv / 255).min(255) as u8;
                            copied += 1;
                        }
                    }
                    copied
                })
                .unwrap_or(0)
            })
            .unwrap_or(0);
            if copied > 0 {
                self.surfaces += 1;
                self.cached_shm_surfaces+=1;
                self.copied = self.copied.saturating_add(copied as u64);
            }
        }
        self.shm_cache=shm;
        Ok(true)
    }
    // Called only after the compositor's frame is presented (or explicitly in isolated tests).
    pub fn presented(&mut self) -> Result<()> {
        for w in self.state.space.elements() {
            w.send_frame(
                &self.output,
                self.started.elapsed(),
                Some(Duration::ZERO),
                |_, _| Some(self.output.clone()),
            );
        }
        if let CursorImageStatus::Surface(cursor)=&self.state.cursor_image {
            smithay::desktop::utils::send_frames_surface_tree(cursor,&self.output,self.started.elapsed(),Some(Duration::ZERO),|_,_|Some(self.output.clone()));
        }
        self.state.space.refresh();
        self.display.flush_clients()?;
        self.presented += 1;
        Ok(())
    }
}

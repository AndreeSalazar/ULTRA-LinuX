// SPDX-License-Identifier: GPL-2.0-only
//! Native Wayland protocol adapter. wl_shm buffers only; never captures a framebuffer.
use super::*;
use smithay::{
    backend::renderer::utils::{with_renderer_surface_state,Buffer as RendererBuffer},
    desktop::PopupManager,
    reexports::wayland_server::protocol::wl_callback::WlCallback,
    wayland::compositor::{with_surface_tree_downward,SurfaceAttributes,TraversalAction},
    reexports::wayland_server::protocol::wl_shm, wayland::shm::with_buffer_contents,
};
use std::{os::unix::fs::MetadataExt, path::Path};
use ultra_compositor_core::{frame_transaction::FrameId,frame_mailbox::Ticket};
pub use smithay::backend::allocator::{Buffer as AllocatorBuffer,Format as DmaFormat,Fourcc as DmaFourcc,Modifier as DmaModifier,dmabuf::{Dmabuf,WeakDmabuf,DmabufFlags as DmaFlags}};
#[derive(Clone,Debug,Eq,PartialEq)]
pub struct Decoration {
    pub frame:DecorationFrame,pub focused:bool,pub maximized:bool,pub title:String,
    pub visible:Vec<Rect>,
}
pub struct DmaWindow {
    pub id:u64,
    pub buffer:Dmabuf,
    // Smithay's renderer Buffer owns the wl_buffer.release lifetime.
    lease:RendererBuffer,
    pub origin:(i32,i32),
    pub clip:Rect,
    pub visible:Vec<Rect>,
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
/// One accepted transaction, with a bounded snapshot of callback objects.
/// Dmabuf keeps the cache key alive; RendererBuffer keeps the protocol release
/// pending. Neither an fd clone nor a callback is a substitute for that lease.
const MAX_FRAME_CALLBACKS:usize=4096;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum FrameKey{Double(FrameId),Mailbox(Ticket)}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum BatchPhase{Rendering,Ready,Pending}
struct FrameBatch{
    id:FrameKey,
    phase:BatchPhase,
    limit:usize,
    buffers:Vec<RendererBuffer>,
    dma_keys:Vec<Dmabuf>,
    callbacks:Vec<(WlSurface,Vec<WlCallback>)>,
    callback_count:usize,
    deferred:bool,
}
impl FrameBatch{
    fn new(id:FrameKey,limit:usize)->Self{Self{id,phase:BatchPhase::Rendering,limit,buffers:Vec::new(),dma_keys:Vec::new(),callbacks:Vec::new(),callback_count:0,deferred:false}}
    fn capture_tree(&mut self,root:&WlSurface){
        with_surface_tree_downward(root,(),|_,_,&()|TraversalAction::DoChildren(()),
            |surface,states,&()|{
                let mut guard=states.cached_state.get::<SurfaceAttributes>();
                let callbacks=&mut guard.current().frame_callbacks;
                if callbacks.is_empty(){return;}
                let remaining=self.limit.saturating_sub(self.callback_count);
                if remaining==0{self.deferred=true;return;}
                // Move the existing vector whenever it fits; don't allocate
                // callback objects or copy their wire IDs. A second traversal
                // of the same surface finds its list empty.
                let chosen=if callbacks.len()<=remaining{std::mem::take(callbacks)}
                    else{self.deferred=true;callbacks.drain(..remaining).collect()};
                self.callback_count+=chosen.len();
                self.callbacks.push((surface.clone(),chosen));
            },|_,_,&()|true);
    }
    // A dropped frame is not a presentation. Return pacing requests to
    // still-live surfaces, in front of callbacks not yet snapshotted.
    fn requeue(&mut self,display:&DisplayHandle,mut younger:Option<&mut FrameBatch>)->u64{
        let mut count=0;
        for (surface,mut callbacks) in self.callbacks.drain(..){
            if surface.is_alive(){
                callbacks.retain(|cb|cb.is_alive());
                count+=callbacks.len() as u64;
                // If a younger cohort already captured this same surface,
                // preserve callback order without pretending the old frame
                // was presented. The shared snapshot budget remains unchanged.
                if let Some(next)=younger.as_deref_mut(){
                    if let Some((_,later))=next.callbacks.iter_mut().find(|(s,_)|*s==surface){
                        next.callback_count+=callbacks.len();
                        callbacks.append(later);*later=callbacks;
                        continue;
                    }
                }
                with_states(&surface,|states|{
                    let mut guard=states.cached_state.get::<SurfaceAttributes>();
                    callbacks.append(&mut guard.current().frame_callbacks);
                    guard.current().frame_callbacks=callbacks;
                });
            }else{
                for cb in callbacks{if cb.is_alive(){let _=display.backend_handle().destroy_object::<State>(&cb.id());}}
            }
        }
        count
    }
    fn done(&mut self,time:u32,display:&DisplayHandle)->u64{
        let mut count=0u64;
        for (surface,callbacks) in self.callbacks.drain(..){
            if !surface.is_alive(){
                for cb in callbacks{if cb.is_alive(){let _=display.backend_handle().destroy_object::<State>(&cb.id());}}
                continue;
            }
            for cb in callbacks{if cb.is_alive(){cb.done(time);count+=1;}}
        }
        count
    }
}
#[derive(Clone,Copy,Debug,Default)]
pub struct FrameLeaseStats{pub admitted:u64,pub retired:u64,pub callbacks:u64,pub dma_leases:u64,pub dispatched_pending:u64,pub discarded:u64,pub requeued:u64}
pub const WIDTH: usize = 1280;
pub const HEIGHT: usize = 720;
pub struct NativeSession {
    #[cfg(feature = "xwayland")]
    xloop: Option<x11::X11Loop>,
    #[cfg(feature = "xwayland")]
    xstarted: Option<Instant>,
    #[cfg(feature = "xwayland")]
    xaccel: bool,
    #[cfg(feature = "xwayland")]
    runtime: std::path::PathBuf,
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
    atlas_damage:Option<(u64,Rect)>,
    shm_cache:Vec<(WlSurface,Rect,(i32,i32))>,
    shm_epoch:u64,
    cached_shm_surfaces:usize,
    top_atlas:Vec<u8>,top_cache:Vec<(WlSurface,Rect,(i32,i32))>,
    top_rect:Option<Rect>,top_epoch:u64,top_generation:u64,top_surfaces:usize,
    pub copied: u64,
    pub presented: u64,
    pub windows: usize,
    pub surfaces: usize,
    dirty: bool,
    dma_windows:Vec<DmaWindow>,
    decorations:Vec<Decoration>,
    pending_frame:Option<FrameBatch>,
    mailbox_frames:[Option<FrameBatch>;2],
    mailbox_last:Option<Ticket>,
    lease_stats:FrameLeaseStats,
}
fn copy_shm_surface(atlas:&mut [u8],width:usize,height:usize,root:&WlSurface,clip:Rect,offset:(i32,i32))->usize {
    with_renderer_surface_state(root, |state| {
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
                    // Copy only the clipped private row; never form a Rust slice over
                    // client-controlled mutable mmap. Opaque pixels avoid alpha math.
                    let Some(span)=ultra_compositor_core::shm_blit::clip_span(w,h,width,height,clip,offset)else{return 0;};
                    if width.checked_mul(height).and_then(|n|n.checked_mul(4))!=Some(atlas.len()){return 0;}
                    let mut row=vec![0u8;span.width*4];
                    for y in 0..span.height{
                        let src=off+(span.src_y+y)*stride+span.src_x*4;
                        let dst=((span.dst_y+y)*width+span.dst_x)*4;
                        unsafe{std::ptr::copy_nonoverlapping(ptr.add(src),row.as_mut_ptr(),row.len());}
                        let end=dst+row.len();
                        if !ultra_compositor_core::shm_blit::blend_row(&mut atlas[dst..end],&row,format){return 0;}
                    }
                    span.width*span.height
                })
                .unwrap_or(0)
            })
            .unwrap_or(0)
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
        let primary=PrimarySelectionState::new::<State>(&dh);
        let data_control=DataControlState::new::<State,_>(&dh,Some(&primary),clipboard_helper);
        let mut state = State {
            seats,
            seat,
            cursor_image:CursorImageStatus::default_named(),
            _pointer_constraints:smithay::wayland::pointer_constraints::PointerConstraintsState::new::<State>(&dh),
            _relative_pointer:smithay::wayland::relative_pointer::RelativePointerManagerState::new::<State>(&dh),
            data_device: DataDeviceState::new::<State>(&dh),
            primary,data_control,client_drag:false,
            display_handle: dh.clone(),
            input: InputRouter::default(),
            layout: LayoutBuffer::default(),
            shortcuts: Shortcuts::default(),
            drag:None,shm_epoch:0,suppressed_buttons:0,decoration_press:None,_decoration:Some(XdgDecorationState::new::<State>(&dh)),output_size:(width as i32,height as i32),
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
            #[cfg(feature="xwayland")]
            clipboard_bridge:x11::ClipboardBridge::default(),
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
        state.route_input(InputEvent::Move{x:width as i32/2,y:height as i32/2},0);
        let listener = ListeningSocket::bind_absolute(runtime.join("grafito-live"))?;
        println!("GRAFITO_NATIVE_WAYLAND_READY socket=grafito-live scope=wl_shm");
        Ok(Self {
            #[cfg(feature = "xwayland")]
            xloop:None,
            #[cfg(feature = "xwayland")]
            xstarted:None,
            #[cfg(feature = "xwayland")]
            xaccel:false,
            #[cfg(feature = "xwayland")]
            runtime:runtime.to_path_buf(),
            display,
            state,
            output,
            listener,
            started: Instant::now(),
            atlas: vec![0; width as usize * height as usize * 4],
            width:width as usize,height:height as usize,
            generation: 0,
            atlas_generation:0,atlas_rebuilds:0,atlas_skips:0,atlas_damage:None,
            shm_cache:Vec::new(),shm_epoch:0,cached_shm_surfaces:0,
            top_atlas:Vec::new(),top_cache:Vec::new(),top_rect:None,top_epoch:0,top_generation:0,top_surfaces:0,
            copied: 0,
            presented: 0,
            windows: 0,
            surfaces: 0,
            dirty: true,
            dma_windows:Vec::new(),decorations:Vec::new(),pending_frame:None,mailbox_frames:[None,None],mailbox_last:None,lease_stats:FrameLeaseStats::default(),
        })
    }
    /// Explicit demand only. Try hardware only in physical mode with the
    /// verified DMA-BUF import global. Software remains the pre-ready recovery.
    #[cfg(feature = "xwayland")]
    pub fn start_xwayland(&mut self, launcher: Option<&Path>) -> Result<bool> {
        if self.xloop.is_some(){return Ok(false);}
        let requested=std::env::var("GRAFITO_XWAYLAND_ACCEL").as_deref()==Ok("1");
        let software_preference=std::env::var_os("HOME").map(std::path::PathBuf::from)
            .map(|p|p.join(".config/grafito-xwayland-mode"))
            .filter(|p|std::fs::symlink_metadata(p).is_ok_and(|m|m.is_file()&&!m.file_type().is_symlink()&&m.len()<=32))
            .and_then(|p|std::fs::read_to_string(p).ok()).is_some_and(|s|s.trim()=="software");
        let candidate=requested&&!software_preference&&launcher.is_none()&&self.state.dma_import.is_some();
        if requested&&!candidate{eprintln!("GRAFITO_X11_ROUTE_SOFTWARE reason=preference_or_dma_unavailable");}
        if candidate {
            match self.start_xwayland_mode(launcher,true){
                Ok(())=>return Ok(true),
                Err(e)=>eprintln!("GRAFITO_X11_ACCEL_FALLBACK before_ready=true reason={e}"),
            }
        }
        self.start_xwayland_mode(launcher,false)?;
        Ok(true)
    }
    #[cfg(feature = "xwayland")]
    fn start_xwayland_mode(&mut self,launcher:Option<&Path>,accelerated:bool)->Result<()> {
        let dh=self.display.handle();
        self.state.x11=x11::X11State::new(&dh,true);
        match x11::start_at_profile(&dh,&mut self.state.x11,&self.runtime,launcher,accelerated) {
            Ok(loop_)=>{self.xloop=Some(loop_);self.xstarted=Some(Instant::now());self.xaccel=accelerated;Ok(())}
            Err(e)=>{self.state.x11.finish_disconnect(&dh);Err(e)}
        }
    }
    #[cfg(feature = "xwayland")]
    pub fn xwayland_connection(&self)->Option<(String,std::path::PathBuf)> {
        self.state.x11.connection()
    }
    #[cfg(feature = "xwayland")]
    pub fn xwayland_running(&self)->bool { self.xloop.is_some() }
    #[cfg(feature = "xwayland")]
    pub fn xwayland_windows(&self)->usize {self.state.windows.iter().filter(|w|w.window.x11_surface().is_some()).count()}
    #[cfg(feature = "xwayland")]
    pub fn stop_xwayland(&mut self){
        if self.xloop.is_none(){return;}
        self.state.drop_x11_clipboard();
        self.state.clear_x11_windows();
        if let Some(mut loop_)=self.xloop.take(){loop_.shutdown(&mut self.state,&mut self.display);}
        self.xstarted=None;
        self.xaccel=false;
        self.state.x11.finish_disconnect(&self.display.handle());
        self.state.policy.invalidate_output();
    }
    #[cfg(feature = "xwayland")]
    fn pump_xwayland(&mut self){
        if let Some(loop_)=self.xloop.as_mut(){
            let result=loop_.dispatch(std::time::Duration::ZERO,&mut self.state);
            self.state.x11.poll_close();
            // Leave time for the Steam wrapper's bounded handoff (hardware 4s + software 5s).
            let budget=if self.xaccel{4}else{5};
            let timeout=self.state.x11.connection().is_none()&&self.xstarted.is_some_and(|t|t.elapsed()>=std::time::Duration::from_secs(budget));
            if result.is_err()||self.state.x11.start_error.is_some()||self.state.x11.disconnected||timeout {
                // Never tear down a successfully launched hardware game to silently retry.
                let fallback=self.xaccel&&!self.state.x11.ready_sent();
                eprintln!("GRAFITO_NATIVE_X11_STOP dispatch={:?} startup={:?} timeout={timeout}",result.err(),self.state.x11.start_error);
                self.stop_xwayland();
                if fallback {
                    eprintln!("GRAFITO_X11_ACCEL_FALLBACK before_ready=true");
                    if let Err(e)=self.start_xwayland_mode(None,false){eprintln!("GRAFITO_NATIVE_X11_FALLBACK_FAIL {e}");}
                }
            }
        }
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
    /// Keep the client alive but hide an unsampleable window. Reflow through
    /// the existing desktop policy; no incomplete frame is acknowledged.
    pub fn quarantine_dma_window(&mut self,id:u64)->bool{
        if !self.dma_windows.iter().any(|w|w.id==id&&!w.visible.is_empty()){return false;}
        if self.state.policy.minimize(id).is_err(){return false;}
        self.state.release_unfocused_constraint(None);
        self.state.reflow();
        let focus=self.state.policy.focused().and_then(|id|self.state.windows.iter().find(|w|w.id==id)).and_then(|w|KeyboardFocus::for_window(&w.window));
        if let Some(kbd)=self.state.seat.get_keyboard(){kbd.set_focus(&mut self.state,focus,SERIAL_COUNTER.next_serial());}
        self.state.policy.invalidate_output();self.dirty=true;true
    }

    pub fn decorations(&self)->&[Decoration]{&self.decorations}
    fn update_decorations(&mut self){
        self.decorations.clear();
        let order:Vec<_>=self.state.space.elements().filter_map(|w|self.state.windows.iter().find(|s|&s.window==w))
            .filter_map(|s|self.state.layout.iter().find(|p|p.id==s.id).map(|p|(s,p))).collect();
        for (i,(s,p)) in order.iter().enumerate(){
            let Some(frame)=self.state.decoration_frame(s.id)else{continue};
            let mut visible=vec![frame.outer];
            for (_,higher) in order.iter().skip(i+1){
                visible=visible.iter().flat_map(|r|ultra_compositor_core::decoration::subtract(*r,higher.rect).into_iter().flatten()).take(65).collect();
                if visible.len()>64{visible.clear();break;}
            }
            if visible.is_empty(){continue;}
            let title=s.window.toplevel().and_then(|top|with_states(top.wl_surface(),|st|st.data_map.get::<XdgToplevelSurfaceData>()
                .and_then(|a|a.lock().ok().and_then(|a|a.title.as_ref().map(|t|t.chars().filter(|c|!c.is_control()).take(60).collect::<String>())))))
                .filter(|s|!s.is_empty()).unwrap_or_else(||"Aplicación".into());
            self.decorations.push(Decoration{frame,focused:p.focused,maximized:self.state.policy.maximized_root()==Some(s.id),title,visible});
        }
    }
    /// Honor client cursor visibility, named shapes and valid wl_shm cursor
    /// images. Compositor drag uses a named resize/move cursor.
    pub fn cursor_frame(&self)->CursorFrame {
        if self.state.pointer_capture().1{return CursorFrame::Hidden;}
        if self.state.client_drag{return CursorFrame::Named(CursorIcon::Grabbing);}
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
    pub fn pointer_position(&self)->(i32,i32){self.state.input.position()}
    pub fn pointer_constrained(&self)->bool{self.state.pointer_capture().0}
    pub fn route_relative(&mut self,raw:(i32,i32),delta:(i32,i32),gain:u16)->bool{
        self.state.route_relative(raw,delta,gain,self.started.elapsed().as_millis() as u32)
    }
    pub fn route(&mut self, event: InputEvent) -> bool {
        let accepted = self
            .state
            .route_input(event, self.started.elapsed().as_millis() as u32);
        accepted
    }
    /// Publish the exact just-saved composed frame, independent of client focus.
    pub fn screenshot_to_clipboard(&mut self,file:std::fs::File)->Result<()> {
        let screenshot=super::capture_clipboard::Screenshot::new(file)?;
        #[cfg(feature="xwayland")]
        self.state.screenshot_x11_offer();
        smithay::wayland::selection::data_device::set_data_device_selection(
            &self.state.display_handle,&self.state.seat,vec![super::capture_clipboard::PNG.into()],
            super::capture_clipboard::Selection::Screenshot(screenshot));
        eprintln!("GRAFITO_SCREENSHOT_CLIPBOARD_READY mime=image/png");
        Ok(())
    }
    pub fn switch(&mut self, n: u8) {
        if let Ok(ws) = ultra_compositor_core::Workspace::new(n + 1) {
            if self.state.policy.active() != ws {
                // Release the old workspace's capture before hiding its surface.
                self.state.release_unfocused_constraint(None);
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
    fn dock_identity(window:&Window)->Option<usize>{
        if let Some(top)=window.toplevel(){
            return with_states(top.wl_surface(),|st|{
                let data=st.data_map.get::<XdgToplevelSurfaceData>()?;
                let attrs=data.lock().ok()?;
                ultra_compositor_core::dock::identify(attrs.app_id.as_deref().unwrap_or(""),attrs.title.as_deref().unwrap_or(""))
            });
        }
        None
    }
    pub fn dock_status(&self)->[ultra_compositor_core::dock::DockStatus;7]{
        let mut statuses=[ultra_compositor_core::dock::DockStatus::default();7];
        for w in &self.state.windows{
            let Some(index)=Self::dock_identity(&w.window)else{continue;};
            let Some((_,minimized,_))=self.state.policy.dock_window(w.id)else{continue;};
            statuses[index].include(minimized,self.state.policy.focused()==Some(w.id)&&!minimized);
        }
        statuses
    }
    /// Activate the most recently focused real client across all workspaces.
    /// True means a matching client exists: never launch a duplicate on failure.
    pub fn activate_dock_app(&mut self,index:usize)->bool{
        let active=self.state.policy.active();
        let focused=self.state.policy.focused();
        let target=self.state.windows.iter().filter_map(|w|{
            if Self::dock_identity(&w.window)!=Some(index){return None;}
            let (ws,minimized,epoch)=self.state.policy.dock_window(w.id)?;
            Some(((focused==Some(w.id),ws==active&&!minimized,epoch),w.id,ws))
        }).max_by_key(|(rank,_,_)|*rank);
        let Some((_,id,ws))=target else{return false;};
        self.state.policy.switch(ws);
        if let Some(root)=self.state.policy.fullscreen_root(){
            if !self.state.policy.fullscreen_family_member(id){let _=self.state.policy.set_fullscreen(root,false);}
        }
        if self.state.policy.focus(id).is_ok(){
            self.state.reflow();
            let focus=self.state.windows.iter().find(|w|w.id==id).and_then(|w|KeyboardFocus::for_window(&w.window));
            if let Some(kbd)=self.state.seat.get_keyboard(){kbd.set_focus(&mut self.state,focus,SERIAL_COUNTER.next_serial());}
        }
        true
    }
    pub fn activate_quick_control(&mut self)->bool{
        let target=self.state.windows.iter().find_map(|w|{
            let top=w.window.toplevel()?;
            let correct=with_states(top.wl_surface(),|st|{
                let Some(data)=st.data_map.get::<XdgToplevelSurfaceData>()else{return false;};
                data.lock().map(|a|a.title.as_deref()==Some("Grafito / Controles")).unwrap_or(false)
            });
            if !correct{return None;}
            let (ws,_,_)=self.state.policy.dock_window(w.id)?;
            Some((w.id,ws))
        });
        let Some((id,ws))=target else{return false;};
        self.state.policy.switch(ws);
        if let Some(root)=self.state.policy.fullscreen_root(){
            if !self.state.policy.fullscreen_family_member(id){let _=self.state.policy.set_fullscreen(root,false);}
        }
        if self.state.policy.focus(id).is_ok(){
            self.state.reflow();
            let focus=self.state.windows.iter().find(|w|w.id==id).and_then(|w|KeyboardFocus::for_window(&w.window));
            if let Some(kbd)=self.state.seat.get_keyboard(){kbd.set_focus(&mut self.state,focus,SERIAL_COUNTER.next_serial());}
        }
        true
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
    pub fn maximized(&self)->bool{!self.fullscreen()&&self.state.policy.maximized_root().is_some()}
    pub fn leds(&self)->[Option<bool>;3]{
        self.state.seat.get_keyboard().map(|k|{let l=k.led_state();[l.num,l.caps,l.scroll]}).unwrap_or([None;3])
    }
    pub fn workspace(&self) -> u8 {
        self.state.policy.active().number() - 1
    }
    pub fn top_layer_atlas(&self)->Option<(&[u8],u64,Rect)>{
        self.top_rect.filter(|_|self.top_surfaces>0).map(|r|(&self.top_atlas[..],self.top_generation,r))
    }
    pub fn top_layer_rects(&self)->impl Iterator<Item=Rect>+'_ {self.top_cache.iter().filter(|_|self.top_surfaces>0).map(|(_,r,_)|*r)}
    pub fn has_shm_clients(&self)->bool {self.cached_shm_surfaces>0}
    fn compose_top_layers(&mut self){
        let mut layers=Vec::new();
        {
            let map=layer_map_for_output(&self.output);
            for level in [Layer::Top,Layer::Overlay]{
                for l in map.layers().filter(|l|l.layer()==level){
                    let Some(geo)=map.layer_geometry(l)else{continue};
                    let root=l.layer_surface().wl_surface().clone();
                    let size=with_renderer_surface_state(&root,|st|{
                        if st.buffer_scale()!=1||st.buffer_transform()!=Transform::Normal{return None;}
                        with_buffer_contents(st.buffer()?,|_,_,d|{
                            (matches!(d.format,wl_shm::Format::Argb8888|wl_shm::Format::Xrgb8888)&&d.width>0&&d.height>0&&d.width<=4096&&d.height<=4096).then_some((d.width,d.height))
                        }).ok().flatten()
                    }).flatten();
                    let Some((w,h))=size else{continue};
                    let x0=geo.loc.x.max(0);let y0=geo.loc.y.max(0);
                    let x1=geo.loc.x.saturating_add(w.min(geo.size.w)).min(self.width as i32);
                    let y1=geo.loc.y.saturating_add(h.min(geo.size.h)).min(self.height as i32);
                    if x1>x0&&y1>y0{if let Ok(rect)=Rect::new(x0 as u32,y0 as u32,(x1-x0) as u32,(y1-y0) as u32){layers.push((root,rect,(geo.loc.x,geo.loc.y)));}}
                }
            }
        }
        if layers.is_empty(){self.top_atlas.fill(0);self.top_atlas=Vec::new();self.top_cache.clear();self.top_rect=None;self.top_surfaces=0;return;}
        if layers==self.top_cache&&self.top_epoch==self.state.shm_epoch{self.surfaces+=self.top_surfaces;return;}
        let x0=layers.iter().map(|(_,r,_)|r.x()).min().unwrap();let y0=layers.iter().map(|(_,r,_)|r.y()).min().unwrap();
        let x1=layers.iter().map(|(_,r,_)|r.x()+r.width()).max().unwrap();let y1=layers.iter().map(|(_,r,_)|r.y()+r.height()).max().unwrap();
        let bounds=Rect::new(x0,y0,x1-x0,y1-y0).unwrap();
        let w=bounds.width() as usize;let h=bounds.height() as usize;
        self.top_atlas.resize(w*h*4,0);self.top_atlas.fill(0);
        self.top_rect=Some(bounds);self.top_generation=self.top_generation.saturating_add(1);self.top_surfaces=0;self.top_epoch=self.state.shm_epoch;
        for (root,r,offset) in &layers{
            let clip=Rect::new(r.x()-x0,r.y()-y0,r.width(),r.height()).unwrap();
            let copied=copy_shm_surface(&mut self.top_atlas,w,h,root,clip,(offset.0-x0 as i32,offset.1-y0 as i32));
            if copied>0{self.top_surfaces+=1;self.copied=self.copied.saturating_add(copied as u64);}
        }
        self.surfaces+=self.top_surfaces;self.top_cache=layers;
    }
    pub fn atlas(&self) -> &[u8] {
        &self.atlas
    }
    pub fn atlas_damage(&self)->Option<(u64,Rect)>{self.atlas_damage}
    /// Sleep until Wayland or physical input is ready. Seat revocation is checked
    /// by the outer compositor at least every 40 ms (no indefinite idle sleep).
    pub fn wait_for_activity(&self,files:&[std::fs::File])->Result<()>{
        self.wait_for_dma_activity(files,core::iter::empty())
    }
    pub fn wait_for_dma_activity<'a>(&'a self,files:&'a[std::fs::File],dma:impl Iterator<Item=std::os::fd::BorrowedFd<'a>>)->Result<()>{
        use rustix::event::{poll,PollFd,PollFlags,Timespec};
        // The seat admits at most 32 input devices and DMA cache at most 48.
        // Listener/display/XWayland add 3; fixed stack storage avoids heap
        // allocation on every idle/fence wake. Only populated entries are polled.
        let mut fds:[PollFd<'a>;96]=core::array::from_fn(|_|PollFd::new(&self.listener,PollFlags::empty()));
        let mut used=0usize;
        let mut push=|fd:PollFd<'a>|->Result<()>{
            if used==fds.len(){return Err("poll descriptor budget exceeded".into());}
            fds[used]=fd;used+=1;Ok(())
        };
        push(PollFd::new(&self.listener,PollFlags::IN))?;
        push(PollFd::new(&self.display,PollFlags::IN))?;
        #[cfg(feature = "xwayland")]
        if let Some(loop_)=self.xloop.as_ref(){push(PollFd::new(loop_,PollFlags::IN))?;}
        for f in files{push(PollFd::new(f,PollFlags::IN))?;}
        for f in dma{push(PollFd::from_borrowed_fd(f,PollFlags::IN))?;}
        match poll(&mut fds[..used],Some(&Timespec{tv_sec:0,tv_nsec:40_000_000})){
            Ok(_)=>Ok(()),Err(rustix::io::Errno::INTR)=>Ok(()),Err(e)=>Err(e.into()),
        }
    }
    fn dispatch_clients(&mut self)->Result<()>{
        for _ in 0..8 {
            let Some(stream) = self.listener.accept()? else {
                break;
            };
            let data = Arc::new(ClientState::from_stream(&stream));
            self.display.handle().insert_client(stream, data)?;
        }
        self.display.dispatch_clients(&mut self.state)?;
        Ok(())
    }
    /// Wait-free readiness probe while GPU/KMS owns a frame. Process client
    /// protocol requests but never rebuild atlases or send frame callbacks.
    /// XWM startup/teardown and expensive scene reconstruction remain in pump.
    /// Do not target a layout/commit that is newer than the rendered scene.
    /// During waits this is a conservative gate, not a claim every surface is
    /// visibly presented yet. Once a client or user action invalidates the
    /// scene, the next Prepare processes remaining physical input normally.
    pub fn pending_input_allowed(&self)->bool{
        self.any_frame()&&!self.dirty&&!self.state.policy.pending_frame()
    }
    /// Input generated in Prepare must reach clients before GPU submission;
    /// do not consume the policy's pending redraw here.
    pub fn flush_input_events(&mut self)->Result<()>{self.display.flush_clients()?;Ok(())}
    pub fn flush_pending_input(&mut self)->Result<()>{
        if !self.any_frame(){return Err("input service without pending frame".into());}
        self.display.flush_clients()?;
        if self.state.policy.take_frame().is_some(){self.dirty=true;}
        Ok(())
    }
    pub fn dispatch_pending_frame(&mut self)->Result<bool>{
        if !self.any_frame(){return Err("pending dispatch without frame identity".into());}
        use rustix::event::{poll,PollFd,PollFlags,Timespec};
        let ready={
            let mut fds=[PollFd::new(&self.listener,PollFlags::IN),PollFd::new(&self.display,PollFlags::IN)];
            match poll(&mut fds,Some(&Timespec{tv_sec:0,tv_nsec:0})){
                Ok(n)=>n>0,Err(rustix::io::Errno::INTR)=>false,Err(e)=>return Err(e.into())
            }
        };
        if !ready{return Ok(false);}
        self.dispatch_clients()?;
        self.display.flush_clients()?;
        if self.state.policy.take_frame().is_some(){self.dirty=true;}
        self.lease_stats.dispatched_pending=self.lease_stats.dispatched_pending.saturating_add(1);
        Ok(true)
    }
    fn any_frame(&self)->bool{self.pending_frame.is_some()||self.mailbox_frames.iter().any(Option::is_some)}
    pub fn pump(&mut self) -> Result<bool> {
        if self.any_frame(){return Err("scene reconstruction while frame pending".into());}
        self.pump_scene()
    }
    /// Experimental mailbox: only after all active producer fences have
    /// completed. The display may still own the earlier composed output.
    pub fn pump_mailbox(&mut self)->Result<bool>{
        if self.pending_frame.is_some()||self.mailbox_frames.iter().flatten().any(|b|b.phase==BatchPhase::Rendering){
            return Err("mailbox reconstruction while producer unresolved".into());
        }
        self.pump_scene()
    }
    fn pump_scene(&mut self)->Result<bool>{
        self.dispatch_clients()?;
        #[cfg(feature = "xwayland")]
        self.pump_xwayland();
        self.display.flush_clients()?;
        if self.state.policy.take_frame().is_some(){self.dirty=true;}
        if !self.dirty {
            return Ok(false);
        }
        self.dirty = false;
        self.generation = self.generation.saturating_add(1);
        self.dma_windows.clear();
        self.update_decorations();
        let mut shm=Vec::new();
        let mut dma_order=Vec::new();
        let mut shm_order=Vec::new();
        self.windows = self.state.windows.len();
        self.surfaces = 0;
        for (order,w) in self.state.space.elements().enumerate() {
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
            let clip = self.state.client_rect(placement.id,placement.rect);
            let offset = (loc.x - geometry.loc.x, loc.y - geometry.loc.y);
            let dma=with_renderer_surface_state(&root,|state|{
                let b=state.buffer()?;
                let d=smithay::wayland::dmabuf::get_dmabuf(b).ok()?;
                let size=d.size();let scale=state.buffer_scale();
                if scale<1||state.buffer_transform()!=Transform::Normal||size.w%scale!=0||size.h%scale!=0{return None}
                Some(DmaWindow{id:placement.id,buffer:d.clone(),lease:b.clone(),origin:offset,clip,visible:vec![clip],size:(size.w/scale,size.h/scale)})
            }).flatten();
            if let Some(dma)=dma {
                self.surfaces+=1;
                self.dma_windows.push(dma);
                dma_order.push(order);
                continue;
            }
            let supported=with_renderer_surface_state(&root,|state|state.buffer().is_some()&&state.buffer_scale()==1&&state.buffer_transform()==Transform::Normal).unwrap_or(false);
            if supported{shm.push((root,clip,offset));shm_order.push((order,placement.rect));}
        }
        // Atlas is rendered before DMA surfaces. Clip lower DMA to preserve
        // the SHM dialogs above it, including their server decorations.
        for (dma,order) in self.dma_windows.iter_mut().zip(dma_order){
            for (_,cover) in shm_order.iter().filter(|(i,_)|*i>order){
                dma.visible=dma.visible.iter().flat_map(|r|ultra_compositor_core::decoration::subtract(*r,*cover).into_iter().flatten()).take(65).collect();
                if dma.visible.len()>64{dma.visible.clear();break;}
            }
        }
        // An accelerated client may commit at display frequency while GTK
        // windows are unchanged. Reuse their cached pixels/texture instead of
        // copying and uploading a full 3.5 MiB atlas for every GPU commit.
        self.compose_top_layers();
        let cache_dirty=shm!=self.shm_cache||(!shm.is_empty()&&self.shm_epoch!=self.state.shm_epoch);
        if !cache_dirty {
            self.atlas_skips=self.atlas_skips.saturating_add(1);
            self.surfaces+=self.cached_shm_surfaces;
            return Ok(true);
        }
        self.shm_epoch=self.state.shm_epoch;
        // All pixels outside the union of old/new SHM clips are unchanged.
        // Recompose current windows in original order over cleared union.
        let full=Rect::new(0,0,self.width as u32,self.height as u32).expect("validated atlas");
        let region=self.shm_cache.iter().chain(shm.iter())
            .filter_map(|(_,r,_)|ultra_compositor_core::shm_blit::intersect(*r,full))
            .reduce(ultra_compositor_core::shm_blit::union).unwrap_or(full);
        let base=self.atlas_generation;
        self.atlas_damage=Some((base,region));
        let stride=self.width*4;
        for y in region.y() as usize..(region.y()+region.height()) as usize{
            let start=y*stride+region.x() as usize*4;
            self.atlas[start..start+region.width() as usize*4].fill(0);
        }
        self.atlas_generation=self.atlas_generation.saturating_add(1);
        self.atlas_rebuilds=self.atlas_rebuilds.saturating_add(1);
        self.cached_shm_surfaces=0;
        for (root,clip,offset) in &shm {
            let copied=copy_shm_surface(&mut self.atlas,self.width,self.height,root,*clip,*offset);
            if copied > 0 {
                self.surfaces += 1;
                self.cached_shm_surfaces+=1;
                self.copied = self.copied.saturating_add(copied as u64);
            }
        }
        self.shm_cache=shm;
        Ok(true)
    }
    fn snapshot_callbacks(&self,batch:&mut FrameBatch){
        // Keep the same mapped-window/layer/subsurface pacing eligibility as
        // the former send_frame traversal. These are frame callbacks, NOT
        // wp_presentation feedback and not proof every subtree was drawn.
        for w in self.state.space.elements(){
            if let Some(root)=window_surface(w){
                batch.capture_tree(&root);
                for (popup,_) in PopupManager::popups_for_surface(&root){batch.capture_tree(popup.wl_surface());}
            }
        }
        for l in layer_map_for_output(&self.output).layers(){
            let root=l.wl_surface();batch.capture_tree(root);
            for (popup,_) in PopupManager::popups_for_surface(root){batch.capture_tree(popup.wl_surface());}
        }
        if let CursorImageStatus::Surface(cursor)=&self.state.cursor_image{batch.capture_tree(cursor);}
    }
    /// Called after DMA acquire readiness and before submitting Vulkan.
    /// Keep only sampled DMA clients; SHM already lives in a private atlas.
    pub fn admit_frame(&mut self,id:FrameId)->Result<()>{
        if self.any_frame(){return Err("Wayland frame already admitted".into());}
        let mut batch=FrameBatch::new(FrameKey::Double(id),MAX_FRAME_CALLBACKS);
        for w in &self.dma_windows{
            if !w.visible.is_empty(){batch.buffers.push(w.lease.clone());batch.dma_keys.push(w.buffer.clone());}
        }
        self.snapshot_callbacks(&mut batch);
        self.lease_stats.admitted=self.lease_stats.admitted.saturating_add(1);
        self.lease_stats.dma_leases=self.lease_stats.dma_leases.saturating_add(batch.buffers.len() as u64);
        self.pending_frame=Some(batch);Ok(())
    }
    /// Sole production callback publication: parent output coordinator has
    /// already verified the exact framebuffer and marked its transaction visible.
    pub fn complete_frame(&mut self,id:FrameId)->Result<()>{
        if self.pending_frame.as_ref().is_none_or(|b|b.id!=FrameKey::Double(id)){return Err("Wayland frame completion identity mismatch".into());}
        let mut batch=self.pending_frame.take().unwrap();
        let count=batch.done(self.started.elapsed().as_millis() as u32,&self.display.handle());
        self.dirty|=batch.deferred;
        self.lease_stats.callbacks=self.lease_stats.callbacks.saturating_add(count);
        self.lease_stats.retired=self.lease_stats.retired.saturating_add(1);
        drop(batch); // protocol leases and cache keys retire BEFORE flush
        self.state.space.refresh();
        self.display.flush_clients()?;
        self.presented=self.presented.saturating_add(1);
        Ok(())
    }
    fn mailbox_index(&self,id:Ticket)->Result<usize>{
        self.mailbox_frames.iter().position(|b|b.as_ref().is_some_and(|b|b.id==FrameKey::Mailbox(id)))
            .ok_or_else(||"mailbox frame identity mismatch".into())
    }
    /// Only two in-flight cohorts, at most one producer and one accepted
    /// KMS commit; total callback snapshot budget shared across both.
    /// Caller owns the corresponding core Mailbox and verifies its tickets.
    pub fn admit_mailbox_frame(&mut self,id:Ticket)->Result<()>{
        if self.pending_frame.is_some()||self.mailbox_frames.iter().flatten().any(|b|b.phase==BatchPhase::Rendering){
            return Err("mailbox producer busy".into());
        }
        if self.mailbox_last.is_some_and(|old|id.epoch()!=old.epoch()||id.serial()<=old.serial()){
            return Err("mailbox stale ticket or epoch".into());
        }
        if self.mailbox_frames.iter().flatten().any(|b|matches!(b.id,FrameKey::Mailbox(t) if t.slot()==id.slot())){
            return Err("mailbox slot owned".into());
        }
        let index=self.mailbox_frames.iter().position(Option::is_none).ok_or("mailbox cohorts full")?;
        let used=self.mailbox_frames.iter().flatten().map(|b|b.callback_count).sum::<usize>();
        let mut batch=FrameBatch::new(FrameKey::Mailbox(id),MAX_FRAME_CALLBACKS.saturating_sub(used));
        for w in &self.dma_windows{
            if !w.visible.is_empty(){batch.buffers.push(w.lease.clone());batch.dma_keys.push(w.buffer.clone());}
        }
        self.snapshot_callbacks(&mut batch);
        self.lease_stats.admitted=self.lease_stats.admitted.saturating_add(1);
        self.lease_stats.dma_leases=self.lease_stats.dma_leases.saturating_add(batch.buffers.len() as u64);
        self.mailbox_frames[index]=Some(batch);
        self.mailbox_last=Some(id);
        Ok(())
    }
    /// Fence proof supplied by Vulkan owner for the exact ticket.
    pub fn mailbox_gpu_ready(&mut self,id:Ticket)->Result<()>{
        let i=self.mailbox_index(id)?;
        let b=self.mailbox_frames[i].as_mut().unwrap();
        if b.phase!=BatchPhase::Rendering{return Err("mailbox GPU phase mismatch".into())}
        b.phase=BatchPhase::Ready;Ok(())
    }
    /// Side-effect-free preflight before any kernel ioctl. The core Mailbox
    /// additionally selects the newest ready ticket. No phase changes here.
    pub fn mailbox_preflight_submit(&self,id:Ticket)->Result<()>{
        let i=self.mailbox_index(id)?;
        if self.mailbox_frames.iter().flatten().any(|b|b.phase==BatchPhase::Pending){return Err("mailbox KMS busy".into())}
        if self.mailbox_frames[i].as_ref().unwrap().phase!=BatchPhase::Ready{return Err("mailbox submit phase mismatch".into())}
        if self.mailbox_frames.iter().flatten().any(|b|b.phase==BatchPhase::Ready&&matches!(b.id,FrameKey::Mailbox(t) if t.serial()>id.serial())){
            return Err("mailbox older ready ticket".into());
        }
        Ok(())
    }
    /// Called only after accepted kernel commit; not after attempted ioctl.
    pub fn mailbox_submitted(&mut self,id:Ticket)->Result<()>{
        self.mailbox_preflight_submit(id)?;
        let i=self.mailbox_index(id)?;
        self.mailbox_frames[i].as_mut().unwrap().phase=BatchPhase::Pending;Ok(())
    }
    /// The kernel owner already proved exact event + framebuffer identity.
    pub fn complete_mailbox_frame(&mut self,id:Ticket)->Result<()>{
        let i=self.mailbox_index(id)?;
        if self.mailbox_frames[i].as_ref().unwrap().phase!=BatchPhase::Pending{return Err("mailbox completion phase mismatch".into())}
        let mut b=self.mailbox_frames[i].take().unwrap();
        let count=b.done(self.started.elapsed().as_millis() as u32,&self.display.handle());
        self.dirty|=b.deferred;
        self.lease_stats.callbacks=self.lease_stats.callbacks.saturating_add(count);
        self.lease_stats.retired=self.lease_stats.retired.saturating_add(1);
        drop(b);
        self.state.space.refresh();
        self.display.flush_clients()?;
        self.presented=self.presented.saturating_add(1);Ok(())
    }
    /// Only a producer-complete, never accepted KMS frame can be discarded.
    /// Keep pacing callback requests alive for a later eligible frame.
    pub fn discard_mailbox_frame(&mut self,id:Ticket)->Result<()>{
        let i=self.mailbox_index(id)?;
        if self.mailbox_frames[i].as_ref().unwrap().phase!=BatchPhase::Ready{return Err("mailbox discard phase mismatch".into())}
        let mut b=self.mailbox_frames[i].take().unwrap();
        let younger=self.mailbox_frames.iter_mut().flatten().find(|next|
            matches!(next.id,FrameKey::Mailbox(t) if t.epoch()==id.epoch()&&t.serial()>id.serial()));
        let n=b.requeue(&self.display.handle(),younger);
        self.lease_stats.discarded=self.lease_stats.discarded.saturating_add(1);
        self.lease_stats.requeued=self.lease_stats.requeued.saturating_add(n);
        self.dirty=true;
        drop(b);self.display.flush_clients()?;Ok(())
    }
    pub fn frame_lease_stats(&self)->FrameLeaseStats{self.lease_stats}
    // Explicit isolated test entry point; production must use the identity
    // bound admit/complete path. Never drain future callbacks for a pending frame.
    pub fn presented(&mut self) -> Result<()> {
        if self.any_frame(){return Err("legacy callback refused while transaction pending".into());}
        let mut output=ultra_compositor_core::frame_transaction::Output::new();
        let id=output.begin(1).map_err(|_|"test frame begin")?;
        self.admit_frame(id)?;
        self.complete_frame(id)
    }
}

#[cfg(feature = "xwayland")]
impl Drop for NativeSession { fn drop(&mut self){self.stop_xwayland();} }

#[cfg(test)]
mod frame_lease_tests{
    use super::*;
    use std::{os::unix::fs::DirBuilderExt,process::{Child,Command,Stdio}};
    use ultra_compositor_core::frame_transaction::Output as TransactionOutput;
    struct Fixture{path:std::path::PathBuf,child:Option<Child>}
    impl Drop for Fixture{
        fn drop(&mut self){
            if let Some(c)=self.child.as_mut(){let _=c.kill();let _=c.wait();}
            let _=std::fs::remove_dir_all(&self.path);
        }
    }
    fn until(server:&mut NativeSession,fixture:&mut Fixture,marker:&str,pending:bool)->Result<()>{
        let deadline=Instant::now()+Duration::from_secs(8);
        while !fixture.path.join(marker).exists(){
            if pending{server.dispatch_pending_frame()?;}else{server.pump()?;}
            if fixture.child.as_mut().unwrap().try_wait()?.is_some(){
                return Err(format!("client exited: {}",std::fs::read_to_string(fixture.path.join("client.log")).unwrap_or_default()).into());
            }
            if Instant::now()>=deadline{return Err(format!("timeout waiting for {marker}").into());}
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    }
    #[test]
    #[ignore="requires isolated real Python Wayland wire client"]
    fn real_buffer_lease_and_callback_generation()->Result<()>{
        let path=std::env::temp_dir().join(format!("grafito-frame-lease-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
        std::fs::DirBuilder::new().mode(0o700).create(&path)?;
        let mut fixture=Fixture{path:path.clone(),child:None};
        let mut server=NativeSession::new(&path)?;
        server.switch(0);
        let log=std::fs::File::create(path.join("client.log"))?;
        let client_dir=std::env::var_os("GRAFITO_TEST_CLIENT_DIR").map(std::path::PathBuf::from).unwrap_or_else(||Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf());
        fixture.child=Some(Command::new("/usr/bin/python3").arg(client_dir.join("probe.py"))
            .args(["cc2200","lease-done","lease"]).current_dir(&path)
            .env("XDG_RUNTIME_DIR",&path).env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY")
            .stdout(Stdio::from(log.try_clone()?)).stderr(Stdio::from(log)).spawn()?);
        until(&mut server,&mut fixture,"lease-first",false)?;
        let deadline=Instant::now()+Duration::from_secs(4);
        while server.surfaces!=1{server.pump()?;assert!(Instant::now()<deadline,"first surface: {}",std::fs::read_to_string(path.join("client.log")).unwrap_or_default());std::thread::sleep(Duration::from_millis(2));}
        let root=server.state.space.elements().find_map(window_surface).ok_or("mapped root")?;
        let old=with_renderer_surface_state(&root,|s|s.buffer().cloned()).flatten().ok_or("no first real buffer")?;
        let mut tx=TransactionOutput::new();
        let first=tx.begin(1).map_err(|_|"begin")?;
        server.admit_frame(first)?;
        // SHM is normally copied, so only DMA requires this lease in production.
        // Pin this real protocol Buffer through the SAME batch ownership
        // storage to exercise release semantics without physical DMA hardware.
        server.pending_frame.as_mut().unwrap().buffers.push(old);
        assert_eq!(server.pending_frame.as_ref().unwrap().callback_count,1);
        assert!(server.admit_frame(first).is_err());
        assert!(server.presented().is_err());
        assert!(server.pump().is_err());
        let mut wrong=TransactionOutput::new();
        // Different serial, same output model: must not retire first.
        wrong.next_epoch().map_err(|_|"epoch")?;
        assert!(server.complete_frame(wrong.begin(1).map_err(|_|"wrong")?).is_err());
        let generation=server.generation;
        std::fs::write(path.join("lease-replace"),b"")?;
        until(&mut server,&mut fixture,"lease-committed",true)?;
        assert_eq!(server.generation,generation,"protocol dispatcher must not rebuild scene");
        assert_eq!(server.pending_frame.as_ref().unwrap().callback_count,1);
        let later=with_states(&root,|s|s.cached_state.get::<SurfaceAttributes>().current().frame_callbacks.len());
        assert_eq!(later,1,"second commit callback stays outside first snapshot");
        tx.gpu_ready(first).map_err(|_|"ready")?;tx.queue(first).map_err(|_|"queue")?;
        tx.presented(first,1).map_err(|_|"flip")?;
        server.complete_frame(first)?;
        assert!(server.complete_frame(first).is_err());
        // Read first callback and wl_buffer.release on the wire BEFORE allowing
        // the second transaction. No server-side simulated callback result.
        let deadline=Instant::now()+Duration::from_secs(8);
        while !path.join("lease-first-done").exists(){
            assert!(Instant::now()<deadline,"first callback/release: {}",std::fs::read_to_string(path.join("client.log")).unwrap_or_default());
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(!path.join("lease-done").exists());
        server.pump()?;
        let second=tx.begin(0).map_err(|_|"second begin")?;server.admit_frame(second)?;
        assert_eq!(server.pending_frame.as_ref().unwrap().callback_count,1);
        tx.gpu_ready(second).map_err(|_|"ready")?;tx.queue(second).map_err(|_|"queue")?;
        tx.presented(second,0).map_err(|_|"flip")?;server.complete_frame(second)?;
        let deadline=Instant::now()+Duration::from_secs(8);
        while !path.join("lease-second-done").exists(){assert!(Instant::now()<deadline,"second callback: {}",std::fs::read_to_string(path.join("client.log")).unwrap_or_default());std::thread::sleep(Duration::from_millis(2));}
        std::fs::write(path.join("lease-third"),b"")?;
        until(&mut server,&mut fixture,"lease-third-committed",false)?;
        server.pump()?;
        let third=tx.begin(1).map_err(|_|"third begin")?;server.admit_frame(third)?;
        assert_eq!(server.pending_frame.as_ref().unwrap().callback_count,1);
        std::fs::write(path.join("lease-destroy"),b"")?;
        until(&mut server,&mut fixture,"lease-destroyed",true)?;
        assert!(!root.is_alive(),"actual surface destruction not dispatched");
        tx.gpu_ready(third).map_err(|_|"ready")?;tx.queue(third).map_err(|_|"queue")?;
        tx.presented(third,1).map_err(|_|"flip")?;server.complete_frame(third)?;
        let deadline=Instant::now()+Duration::from_secs(8);
        while !path.join("lease-done").exists(){assert!(Instant::now()<deadline,"destroyed callback cleanup: {}",std::fs::read_to_string(path.join("client.log")).unwrap_or_default());std::thread::sleep(Duration::from_millis(2));}
        let stats=server.frame_lease_stats();
        assert_eq!((stats.admitted,stats.retired,stats.callbacks),(3,3,2));
        assert!(stats.dispatched_pending>0);
        println!("GRAFITO_REAL_FRAME_LEASE_PASS old_buffer_held_until_confirmation=true callbacks_generation_exact=true stale_rejected=true destroyed_callback_cancelled=true pending_dispatches={} actual_wire=true scope=shm_lease_fixture",stats.dispatched_pending);
        Ok(())
    }
    #[test]
    #[ignore="requires isolated real Python Wayland wire client"]
    fn real_mailbox_cohorts_discard_and_retry()->Result<()>{mailbox_fixture(false)}
    #[test]
    #[ignore="requires isolated real Python Wayland wire client"]
    fn real_mailbox_supersede_keeps_callback_order()->Result<()>{mailbox_fixture(true)}
    fn mailbox_fixture(supersede:bool)->Result<()>{
        use ultra_compositor_core::frame_mailbox::Mailbox;
        let path=std::env::temp_dir().join(format!("grafito-mailbox-lease-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
        std::fs::DirBuilder::new().mode(0o700).create(&path)?;
        let mut fixture=Fixture{path:path.clone(),child:None};
        let mut server=NativeSession::new(&path)?;
        server.switch(0);
        let log=std::fs::File::create(path.join("client.log"))?;
        let client_dir=std::env::var_os("GRAFITO_TEST_CLIENT_DIR").map(std::path::PathBuf::from).unwrap_or_else(||Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf());
        fixture.child=Some(Command::new("/usr/bin/python3").arg(client_dir.join("probe.py"))
            .args(["cc2200","lease-done",if supersede{"supersede"}else{"mailbox"}]).current_dir(&path)
            .env("XDG_RUNTIME_DIR",&path).env("WAYLAND_DISPLAY","grafito-live").env_remove("DISPLAY")
            .stdout(Stdio::from(log.try_clone()?)).stderr(Stdio::from(log)).spawn()?);
        until(&mut server,&mut fixture,"lease-first",false)?;
        let deadline=Instant::now()+Duration::from_secs(4);
        while server.surfaces!=1{server.pump()?;assert!(Instant::now()<deadline);std::thread::sleep(Duration::from_millis(2));}
        let root=server.state.space.elements().find_map(window_surface).ok_or("mapped root")?;
        let old=with_renderer_surface_state(&root,|s|s.buffer().cloned()).flatten().ok_or("no first buffer")?;
        let mut m=Mailbox::new(7).unwrap();
        let a=m.begin().unwrap();server.admit_mailbox_frame(a)?;
        let i=server.mailbox_index(a)?;server.mailbox_frames[i].as_mut().unwrap().buffers.push(old);
        assert_eq!(server.mailbox_frames[i].as_ref().unwrap().callback_count,1);
        assert!(server.discard_mailbox_frame(a).is_err());
        assert!(server.mailbox_preflight_submit(a).is_err());
        assert!(server.complete_mailbox_frame(a).is_err());
        assert!(server.pump_mailbox().is_err());
        m.producer_ready(a).unwrap();server.mailbox_gpu_ready(a)?;
        if !supersede{m.submit(a).unwrap();server.mailbox_submitted(a)?;}
        std::fs::write(path.join("lease-replace"),b"")?;
        until(&mut server,&mut fixture,"lease-committed",true)?;
        assert_eq!(server.mailbox_frames[i].as_ref().unwrap().callback_count,1);
        assert!(server.pump().is_err());
        server.pump_mailbox()?;
        let b=m.begin().unwrap();server.admit_mailbox_frame(b)?;
        let j=server.mailbox_index(b)?;
        assert_eq!(server.mailbox_frames[j].as_ref().unwrap().callback_count,1);
        assert!(server.admit_mailbox_frame(b).is_err());
        assert!(server.pump_mailbox().is_err());
        assert!(server.discard_mailbox_frame(b).is_err());
        m.producer_ready(b).unwrap();server.mailbox_gpu_ready(b)?;
        if supersede{
            assert!(server.mailbox_preflight_submit(a).is_err());
            server.mailbox_preflight_submit(b)?;
            assert_eq!(m.discard_obsolete(),Some(a));server.discard_mailbox_frame(a)?;
            assert_eq!(server.mailbox_frames[j].as_ref().unwrap().callback_count,2);
            assert_eq!(server.frame_lease_stats().callbacks,0);
            assert!(server.complete_mailbox_frame(a).is_err());
            m.submit(b).unwrap();server.mailbox_submitted(b)?;
            m.presented(b,b.slot()).unwrap();server.complete_mailbox_frame(b)?;
            let deadline=Instant::now()+Duration::from_secs(8);
            while !path.join("lease-done").exists(){assert!(Instant::now()<deadline,"supersede: {}",std::fs::read_to_string(path.join("client.log")).unwrap_or_default());std::thread::sleep(Duration::from_millis(2));}
            let st=server.frame_lease_stats();
            assert_eq!((st.admitted,st.retired,st.discarded,st.requeued,st.callbacks),(2,1,1,1,2));
            assert!(!server.any_frame());
            println!("GRAFITO_REAL_MAILBOX_SUPERSEDE_PASS admitted=2 presented=1 discarded=1 transferred=1 ordered_callbacks=2 actual_wire=true scope=shm_fixture");
            return Ok(());
        }
        assert!(server.mailbox_submitted(b).is_err());
        assert!(server.discard_mailbox_frame(a).is_err());
        m.cancel_ready(b).unwrap();server.discard_mailbox_frame(b)?;
        assert!(server.complete_mailbox_frame(b).is_err());
        assert!(server.admit_mailbox_frame(b).is_err());
        let n=with_states(&root,|s|s.cached_state.get::<SurfaceAttributes>().current().frame_callbacks.len());
        assert_eq!(n,1);
        assert_eq!(server.frame_lease_stats().callbacks,0);
        m.presented(a,a.slot()).unwrap();server.complete_mailbox_frame(a)?;
        let deadline=Instant::now()+Duration::from_secs(8);
        while !path.join("lease-first-done").exists(){assert!(Instant::now()<deadline,"first: {}",std::fs::read_to_string(path.join("client.log")).unwrap_or_default());std::thread::sleep(Duration::from_millis(2));}
        std::fs::write(path.join("lease-third"),b"")?;
        until(&mut server,&mut fixture,"lease-third-committed",false)?;
        server.pump_mailbox()?;
        let c=m.begin().unwrap();server.admit_mailbox_frame(c)?;
        assert_eq!(server.mailbox_frames[server.mailbox_index(c)?].as_ref().unwrap().callback_count,2);
        m.producer_ready(c).unwrap();server.mailbox_gpu_ready(c)?;
        m.submit(c).unwrap();server.mailbox_submitted(c)?;
        m.presented(c,c.slot()).unwrap();server.complete_mailbox_frame(c)?;
        let deadline=Instant::now()+Duration::from_secs(8);
        while !path.join("lease-done").exists(){assert!(Instant::now()<deadline,"retry: {}",std::fs::read_to_string(path.join("client.log")).unwrap_or_default());std::thread::sleep(Duration::from_millis(2));}
        let st=server.frame_lease_stats();
        assert_eq!((st.admitted,st.retired,st.discarded,st.requeued,st.callbacks),(3,2,1,1,3));
        assert!(!server.any_frame());
        println!("GRAFITO_REAL_MAILBOX_COHORTS_PASS admitted=3 presented=2 discarded=1 requeued=1 callbacks=3 lease_held=true stale_rejected=true unresolved_rejected=true actual_wire=true scope=shm_fixture_not_live_kms");
        Ok(())
    }

}

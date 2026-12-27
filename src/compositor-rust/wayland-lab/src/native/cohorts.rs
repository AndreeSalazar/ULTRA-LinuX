// SPDX-License-Identifier: GPL-2.0-only
//! Wayland ownership boundary: callback pacing, leases and bounded frame cohorts.
use super::*;
use smithay::{desktop::PopupManager,reexports::wayland_server::protocol::wl_callback::WlCallback,
    wayland::compositor::{with_surface_tree_downward,SurfaceAttributes,TraversalAction}};
use ultra_compositor_core::{frame_transaction::FrameId,frame_mailbox::Ticket};
/// One accepted transaction, with a bounded snapshot of callback objects.
/// Dmabuf keeps the cache key alive; RendererBuffer keeps the protocol release
/// pending. Neither an fd clone nor a callback is a substitute for that lease.
const MAX_FRAME_CALLBACKS:usize=4096;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum FrameKey{Double(FrameId),Mailbox(Ticket)}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum BatchPhase{Rendering,Ready,Pending}
pub(super) struct FrameBatch{
    id:FrameKey,
    phase:BatchPhase,
    limit:usize,
    pub(super) buffers:Vec<RendererBuffer>,
    dma_keys:Vec<Dmabuf>,
    callbacks:Vec<(WlSurface,Vec<WlCallback>)>,
    pub(super) callback_count:usize,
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

#[derive(Default)]
pub(super) struct FrameCohorts{
    pub(super) pending_frame:Option<FrameBatch>,
    pub(super) mailbox_frames:[Option<FrameBatch>;2],
    mailbox_last:Option<Ticket>,
    lease_stats:FrameLeaseStats,
}
impl FrameCohorts{
    pub(super) fn note_dispatch(&mut self){
        self.lease_stats.dispatched_pending=self.lease_stats.dispatched_pending.saturating_add(1);
    }
}
impl NativeSession {
    pub(super) fn any_frame(&self)->bool{self.cohorts.pending_frame.is_some()||self.cohorts.mailbox_frames.iter().any(Option::is_some)}
    /// Experimental mailbox: only after all active producer fences have
    /// completed. The display may still own the earlier composed output.
    pub fn pump_mailbox(&mut self)->Result<bool>{
        if self.cohorts.pending_frame.is_some()||self.cohorts.mailbox_frames.iter().flatten().any(|b|b.phase==BatchPhase::Rendering){
            return Err("mailbox reconstruction while producer unresolved".into());
        }
        self.pump_scene()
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
        self.cohorts.lease_stats.admitted=self.cohorts.lease_stats.admitted.saturating_add(1);
        self.cohorts.lease_stats.dma_leases=self.cohorts.lease_stats.dma_leases.saturating_add(batch.buffers.len() as u64);
        self.cohorts.pending_frame=Some(batch);Ok(())
    }
    /// Sole production callback publication: parent output coordinator has
    /// already verified the exact framebuffer and marked its transaction visible.
    pub fn complete_frame(&mut self,id:FrameId)->Result<()>{
        if self.cohorts.pending_frame.as_ref().is_none_or(|b|b.id!=FrameKey::Double(id)){return Err("Wayland frame completion identity mismatch".into());}
        let mut batch=self.cohorts.pending_frame.take().unwrap();
        let count=batch.done(self.started.elapsed().as_millis() as u32,&self.display.handle());
        self.dirty|=batch.deferred;
        self.cohorts.lease_stats.callbacks=self.cohorts.lease_stats.callbacks.saturating_add(count);
        self.cohorts.lease_stats.retired=self.cohorts.lease_stats.retired.saturating_add(1);
        drop(batch); // protocol leases and cache keys retire BEFORE flush
        self.state.space.refresh();
        self.display.flush_clients()?;
        self.presented=self.presented.saturating_add(1);
        Ok(())
    }
    pub(super) fn mailbox_index(&self,id:Ticket)->Result<usize>{
        self.cohorts.mailbox_frames.iter().position(|b|b.as_ref().is_some_and(|b|b.id==FrameKey::Mailbox(id)))
            .ok_or_else(||"mailbox frame identity mismatch".into())
    }
    /// Only two in-flight cohorts, at most one producer and one accepted
    /// KMS commit; total callback snapshot budget shared across both.
    /// Caller owns the corresponding core Mailbox and verifies its tickets.
    pub fn admit_mailbox_frame(&mut self,id:Ticket)->Result<()>{
        if self.cohorts.pending_frame.is_some()||self.cohorts.mailbox_frames.iter().flatten().any(|b|b.phase==BatchPhase::Rendering){
            return Err("mailbox producer busy".into());
        }
        if self.cohorts.mailbox_last.is_some_and(|old|id.epoch()!=old.epoch()||id.serial()<=old.serial()){
            return Err("mailbox stale ticket or epoch".into());
        }
        if self.cohorts.mailbox_frames.iter().flatten().any(|b|matches!(b.id,FrameKey::Mailbox(t) if t.slot()==id.slot())){
            return Err("mailbox slot owned".into());
        }
        let index=self.cohorts.mailbox_frames.iter().position(Option::is_none).ok_or("mailbox cohorts full")?;
        let used=self.cohorts.mailbox_frames.iter().flatten().map(|b|b.callback_count).sum::<usize>();
        let mut batch=FrameBatch::new(FrameKey::Mailbox(id),MAX_FRAME_CALLBACKS.saturating_sub(used));
        for w in &self.dma_windows{
            if !w.visible.is_empty(){batch.buffers.push(w.lease.clone());batch.dma_keys.push(w.buffer.clone());}
        }
        self.snapshot_callbacks(&mut batch);
        self.cohorts.lease_stats.admitted=self.cohorts.lease_stats.admitted.saturating_add(1);
        self.cohorts.lease_stats.dma_leases=self.cohorts.lease_stats.dma_leases.saturating_add(batch.buffers.len() as u64);
        self.cohorts.mailbox_frames[index]=Some(batch);
        self.cohorts.mailbox_last=Some(id);
        Ok(())
    }
    /// Fence proof supplied by Vulkan owner for the exact ticket.
    pub fn mailbox_gpu_ready(&mut self,id:Ticket)->Result<()>{
        let i=self.mailbox_index(id)?;
        let b=self.cohorts.mailbox_frames[i].as_mut().unwrap();
        if b.phase!=BatchPhase::Rendering{return Err("mailbox GPU phase mismatch".into())}
        b.phase=BatchPhase::Ready;Ok(())
    }
    /// Side-effect-free preflight before any kernel ioctl. The core Mailbox
    /// additionally selects the newest ready ticket. No phase changes here.
    pub fn mailbox_preflight_submit(&self,id:Ticket)->Result<()>{
        let i=self.mailbox_index(id)?;
        if self.cohorts.mailbox_frames.iter().flatten().any(|b|b.phase==BatchPhase::Pending){return Err("mailbox KMS busy".into())}
        if self.cohorts.mailbox_frames[i].as_ref().unwrap().phase!=BatchPhase::Ready{return Err("mailbox submit phase mismatch".into())}
        if self.cohorts.mailbox_frames.iter().flatten().any(|b|b.phase==BatchPhase::Ready&&matches!(b.id,FrameKey::Mailbox(t) if t.serial()>id.serial())){
            return Err("mailbox older ready ticket".into());
        }
        Ok(())
    }
    /// Called only after accepted kernel commit; not after attempted ioctl.
    pub fn mailbox_submitted(&mut self,id:Ticket)->Result<()>{
        self.mailbox_preflight_submit(id)?;
        let i=self.mailbox_index(id)?;
        self.cohorts.mailbox_frames[i].as_mut().unwrap().phase=BatchPhase::Pending;Ok(())
    }
    /// The kernel owner already proved exact event + framebuffer identity.
    pub fn complete_mailbox_frame(&mut self,id:Ticket)->Result<()>{
        let i=self.mailbox_index(id)?;
        if self.cohorts.mailbox_frames[i].as_ref().unwrap().phase!=BatchPhase::Pending{return Err("mailbox completion phase mismatch".into())}
        let mut b=self.cohorts.mailbox_frames[i].take().unwrap();
        let count=b.done(self.started.elapsed().as_millis() as u32,&self.display.handle());
        self.dirty|=b.deferred;
        self.cohorts.lease_stats.callbacks=self.cohorts.lease_stats.callbacks.saturating_add(count);
        self.cohorts.lease_stats.retired=self.cohorts.lease_stats.retired.saturating_add(1);
        drop(b);
        self.state.space.refresh();
        self.display.flush_clients()?;
        self.presented=self.presented.saturating_add(1);Ok(())
    }
    /// Only a producer-complete, never accepted KMS frame can be discarded.
    /// Keep pacing callback requests alive for a later eligible frame.
    pub fn discard_mailbox_frame(&mut self,id:Ticket)->Result<()>{
        let i=self.mailbox_index(id)?;
        if self.cohorts.mailbox_frames[i].as_ref().unwrap().phase!=BatchPhase::Ready{return Err("mailbox discard phase mismatch".into())}
        let mut b=self.cohorts.mailbox_frames[i].take().unwrap();
        let younger=self.cohorts.mailbox_frames.iter_mut().flatten().find(|next|
            matches!(next.id,FrameKey::Mailbox(t) if t.epoch()==id.epoch()&&t.serial()>id.serial()));
        let n=b.requeue(&self.display.handle(),younger);
        self.cohorts.lease_stats.discarded=self.cohorts.lease_stats.discarded.saturating_add(1);
        self.cohorts.lease_stats.requeued=self.cohorts.lease_stats.requeued.saturating_add(n);
        self.dirty=true;
        drop(b);self.display.flush_clients()?;Ok(())
    }
    pub fn frame_lease_stats(&self)->FrameLeaseStats{self.cohorts.lease_stats}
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

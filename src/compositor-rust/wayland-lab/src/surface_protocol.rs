// SPDX-License-Identifier: GPL-2.0-only
//! Compositor, SHM, DMA-BUF y commit de superficies.
use super::*;

impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor
    }
    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        #[cfg(feature = "xwayland")]
        if let Some(x) = client.get_data::<smithay::xwayland::XWaylandClientData>() {
            return &x.compositor_state;
        }
        &client
            .get_data::<ClientState>()
            .expect("only lab clients admitted")
            .compositor
    }
    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        self.commits = self.commits.saturating_add(1);
        if matches!(&self.cursor_image,CursorImageStatus::Surface(cursor) if cursor==surface){
            self.policy.invalidate_output();
            return;
        }
        if is_sync_subsurface(surface) {
            return;
        }
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        if smithay::backend::renderer::utils::with_renderer_surface_state(&root,|s|s.buffer().is_some_and(|b|smithay::wayland::dmabuf::get_dmabuf(b).is_err())).unwrap_or(false){
            self.shm_epoch=self.shm_epoch.saturating_add(1);
        }
        let out = self.space.outputs().next().cloned();
        if let Some(output) = out {
            let mut map = layer_map_for_output(&output);
            if let Some(layer) = map
                .layer_for_surface(&root, WindowSurfaceType::TOPLEVEL)
                .cloned()
            {
                let configured = with_states(&root, |states| {
                    states
                        .data_map
                        .get::<LayerSurfaceData>()
                        .and_then(|d| d.lock().ok().map(|s| s.initial_configure_sent))
                        .unwrap_or(false)
                });
                let moved = map.arrange();
                if !configured {
                    layer.layer_surface().send_configure();
                }
                drop(map);
                if moved || !configured {
                    self.reflow();
                }
                self.policy.invalidate_output();
                return;
            }
        }
        if let Some(w) = self
            .windows
            .iter()
            .find(|w| window_surface(&w.window).as_ref() == Some(&root))
        {
            w.window.on_commit();
            if let Some(top) = w.window.toplevel() {
                if !initial(&root) {
                    top.send_configure();
                }
            }
            if self.layout.iter().any(|p| p.id == w.id) {
                self.policy.invalidate_output();
            }
        }
    }
}
impl BufferHandler for State {
    fn buffer_destroyed(&mut self, _: &wl_buffer::WlBuffer) {}
}
impl smithay::wayland::dmabuf::DmabufHandler for State {
    fn dmabuf_state(&mut self)->&mut smithay::wayland::dmabuf::DmabufState { &mut self.dmabuf }
    fn dmabuf_imported(&mut self,_:&smithay::wayland::dmabuf::DmabufGlobal,buffer:smithay::backend::allocator::dmabuf::Dmabuf,notifier:smithay::wayland::dmabuf::ImportNotifier){
        if self.dma_import.as_mut().is_some_and(|f|f(&buffer)){let _=notifier.successful::<State>();}else{notifier.failed();}
    }
}
smithay::delegate_dmabuf!(State);
impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }
}
impl OutputHandler for State {}

delegate_compositor!(State);

delegate_shm!(State);

delegate_output!(State);

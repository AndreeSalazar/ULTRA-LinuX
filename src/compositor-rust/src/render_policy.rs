// SPDX-License-Identifier: GPL-2.0-only
//! Pure compositor admission policy. Never grants DRM ownership or fence readiness.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScanoutBlocker {
    NotFullscreen, OtherSurfaces, Shm, Layer, Decoration, Edges, Capture,
    SoftwareCursor, GeometryOrFormat, PlaneFormat, TransactionUnavailable,
}
impl ScanoutBlocker {
    pub const fn label(self) -> &'static str {
        match self {
            Self::NotFullscreen => "not_fullscreen",
            Self::OtherSurfaces => "other_surfaces",
            Self::Shm => "shm",
            Self::Layer => "layer",
            Self::Decoration => "decoration",
            Self::Edges => "edges",
            Self::Capture => "capture",
            Self::SoftwareCursor => "software_cursor",
            Self::GeometryOrFormat => "geometry_or_format",
            Self::PlaneFormat => "plane_format",
            Self::TransactionUnavailable => "live_transaction_unavailable",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Scene {
    pub fullscreen: bool, pub single_surface: bool, pub shm: bool, pub top_layer: bool,
    pub decorations: bool, pub edges: bool, pub capture: bool, pub software_cursor: bool,
    pub exact_opaque_dma: bool, pub compatible_plane_format: bool,
}
impl Scene {
    /// The opaque client obscures desktop pixels, but not decorations or edge UI.
    pub const fn desktop_mesh_hidden(self) -> bool {
        self.fullscreen && self.single_surface && !self.shm && !self.top_layer
            && self.exact_opaque_dma && !self.decorations && !self.edges
    }
    /// Structural admission only. A live transaction still needs a fresh acquire,
    /// atomic commit, framebuffer identity and retirement. Never advertise bypass.
    pub const fn blocker(self) -> ScanoutBlocker {
        use ScanoutBlocker::*;
        if !self.fullscreen { NotFullscreen }
        else if self.capture { Capture }
        else if self.top_layer { Layer }
        else if self.shm { Shm }
        else if !self.single_surface { OtherSurfaces }
        else if self.decorations { Decoration }
        else if self.edges { Edges }
        else if self.software_cursor { SoftwareCursor }
        else if !self.exact_opaque_dma { GeometryOrFormat }
        else if !self.compatible_plane_format { PlaneFormat }
        else { TransactionUnavailable }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const GAME: Scene = Scene { fullscreen:true, single_surface:true, shm:false,
        top_layer:false, decorations:false, edges:false, capture:false, software_cursor:false,
        exact_opaque_dma:true, compatible_plane_format:true };
    #[test] fn opaque_game_never_claims_live_bypass() {
        assert!(GAME.desktop_mesh_hidden());
        assert_eq!(GAME.blocker(),ScanoutBlocker::TransactionUnavailable);
    }
    #[test] fn visible_shell_revokes_hidden_mesh() {
        for scene in [Scene {fullscreen:false,..GAME}, Scene {single_surface:false,..GAME},
            Scene {shm:true,..GAME},Scene {top_layer:true,..GAME},
            Scene {decorations:true,..GAME},Scene {edges:true,..GAME},
            Scene {exact_opaque_dma:false,..GAME}] {
            assert!(!scene.desktop_mesh_hidden());
            assert_ne!(scene.blocker(),ScanoutBlocker::TransactionUnavailable);
        }
    }
    #[test] fn composited_cursor_capture_and_plane_rejection() {
        let cursor=Scene {software_cursor:true,..GAME};
        assert!(cursor.desktop_mesh_hidden());
        assert_eq!(cursor.blocker(),ScanoutBlocker::SoftwareCursor);
        assert_eq!(Scene {capture:true,..cursor}.blocker(),ScanoutBlocker::Capture);
        assert_eq!(Scene {compatible_plane_format:false,..GAME}.blocker(),ScanoutBlocker::PlaneFormat);
    }
}

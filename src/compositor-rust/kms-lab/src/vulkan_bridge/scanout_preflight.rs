// SPDX-License-Identifier: GPL-2.0-only
//! Prueba TEST_ONLY del candidato cliente sin activacion.
use super::{Import,NativeBuffer};
use crate::{Card,Props,Res};
use drm::{buffer::{self,DrmFourcc,DrmModifier},control::{self,AtomicCommitFlags,Device as _,FbCmd2Flags}};
use std::collections::BTreeSet;

/// Validate a client's exact-size opaque DMA buffer against the current
/// primary plane without changing it. No live client scanout or release.
pub(super) fn test_client_scanout(
    card:&Card,plane:control::plane::Handle,w:u32,h:u32,
    pairs:&BTreeSet<(u32,u64)>,client:&grafito_wayland_lab::native::DmaWindow,
    description:(u32,u64,u32,u32),owned:[Option<buffer::Handle>;2],
)->Res<()>{
    let (fourcc,modifier,pitch,offset)=description;
    if !pairs.contains(&(fourcc,modifier)){return Err("primary plane format/modifier unsupported".into())}
    let fd=client.buffer.handles().next().ok_or("client DMA fd absent")?;
    let handle=card.prime_fd_to_buffer(fd)?;
    // PRIME returns the existing handle for a duplicate import in this
    // DRM file namespace. Never close one of our two live framebuffer handles.
    if owned.contains(&Some(handle)){return Err("client aliases compositor framebuffer".into())}
    let mut import=Import{card,handle:Some(handle),fb:None,blob:None};
    let spec=NativeBuffer{size:(w,h),format:DrmFourcc::try_from(fourcc)?,modifier:DrmModifier::from(modifier),handle,pitch,offset};
    let fb=card.add_planar_framebuffer(&spec,FbCmd2Flags::MODIFIERS)?;
    import.fb=Some(fb);
    let before=card.get_plane(plane)?.framebuffer();
    let fb_prop=Props::read(card,plane)?.get("FB_ID")?.0;
    let mut req=control::atomic::AtomicModeReq::new();
    req.add_raw_property(plane.into(),fb_prop,u32::from(fb) as u64);
    card.atomic_commit(AtomicCommitFlags::TEST_ONLY,req)?;
    if card.get_plane(plane)?.framebuffer()!=before{return Err("TEST_ONLY changed primary framebuffer".into())}
    // Explicit cleanup before continuing composition: this was never a live framebuffer.
    card.destroy_framebuffer(fb)?;import.fb=None;
    card.close_buffer(handle)?;import.handle=None;
    Ok(())
}

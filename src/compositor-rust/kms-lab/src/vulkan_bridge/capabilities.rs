// SPDX-License-Identifier: GPL-2.0-only
//! Negociacion y validacion de capacidades Vulkan.
use super::{Candidate,DMA,USAGE};
use crate::{modifier_blob,Res};
use ash::vk;
use std::collections::BTreeSet;

pub(super) fn eligible(
    pair: (u32, u64),
    m: vk::DrmFormatModifierPropertiesEXT,
    p: vk::ImageFormatProperties,
    e: vk::ExternalMemoryProperties,
    w: u32,
    h: u32,
) -> bool {
    let features = vk::FormatFeatureFlags::COLOR_ATTACHMENT | vk::FormatFeatureFlags::TRANSFER_DST;
    m.drm_format_modifier == pair.1
        && m.drm_format_modifier_plane_count == 1
        && m.drm_format_modifier_tiling_features.contains(features)
        && e.compatible_handle_types.contains(DMA)
        && e.external_memory_features
            .contains(vk::ExternalMemoryFeatureFlags::EXPORTABLE)
        && p.max_extent.width >= w
        && p.max_extent.height >= h
        && p.max_extent.depth >= 1
        && p.max_mip_levels >= 1
        && p.max_array_layers >= 1
        && p.sample_counts.contains(vk::SampleCountFlags::TYPE_1)
        && p.max_resource_size >= u64::from(w) * u64::from(h) * 4
}
pub(super) fn checked_layout(
    w: u32,
    h: u32,
    pitch: u64,
    offset: u64,
    size: u64,
    allocation: u64,
) -> Res<(u32, u32)> {
    if w == 0
        || h == 0
        || pitch < u64::from(w) * 4
        || size == 0
        || offset.checked_add(size).is_none_or(|end| end > allocation)
    {
        return Err("invalid exported image layout".into());
    }
    Ok((pitch.try_into()?, offset.try_into()?))
}
pub(super) fn candidates(
    inst: &ash::Instance,
    physical: vk::PhysicalDevice,
    pairs: &BTreeSet<(u32, u64)>,
    w: u32,
    h: u32,
) -> Res<Vec<Candidate>> {
    let mut result = Vec::new();
    for (fourcc, format) in [
        (modifier_blob::XR24, vk::Format::B8G8R8A8_UNORM),
        (modifier_blob::XB24, vk::Format::R8G8B8A8_UNORM),
    ] {
        let mut list = vk::DrmFormatModifierPropertiesListEXT::default();
        unsafe {
            inst.get_physical_device_format_properties2(
                physical,
                format,
                &mut vk::FormatProperties2::default().push_next(&mut list),
            );
        }
        let n = list.drm_format_modifier_count;
        if n > 4096 {
            return Err("excessive modifier count".into());
        }
        if n == 0 {
            continue;
        }
        let mut mods = vec![vk::DrmFormatModifierPropertiesEXT::default(); n as usize];
        let mut list = vk::DrmFormatModifierPropertiesListEXT::default()
            .drm_format_modifier_properties(&mut mods);
        unsafe {
            inst.get_physical_device_format_properties2(
                physical,
                format,
                &mut vk::FormatProperties2::default().push_next(&mut list),
            );
        }
        let actual = list.drm_format_modifier_count as usize;
        if actual > mods.len() {
            return Err("modifier list changed".into());
        }
        for m in mods.into_iter().take(actual) {
            let pair = (fourcc, m.drm_format_modifier);
            if !pairs.contains(&pair) || m.drm_format_modifier_plane_count != 1 {
                continue;
            }
            let mut external =
                vk::PhysicalDeviceExternalImageFormatInfo::default().handle_type(DMA);
            let mut modifier = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default()
                .drm_format_modifier(pair.1)
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            let info = vk::PhysicalDeviceImageFormatInfo2::default()
                .format(format)
                .ty(vk::ImageType::TYPE_2D)
                .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
                .usage(USAGE)
                .push_next(&mut external)
                .push_next(&mut modifier);
            let mut memory = vk::ExternalImageFormatProperties::default();
            let mut out = vk::ImageFormatProperties2::default().push_next(&mut memory);
            let p = match unsafe {
                inst.get_physical_device_image_format_properties2(physical, &info, &mut out)
            } {
                Ok(()) => out.image_format_properties,
                Err(vk::Result::ERROR_FORMAT_NOT_SUPPORTED) => continue,
                Err(e) => return Err(e.into()),
            };
            if eligible(pair, m, p, memory.external_memory_properties, w, h) {
                // Keep the previously selected pair; ask for TRANSFER_SRC only
                // if the *combined* external image usage is also exportable.
                let capture = if m.drm_format_modifier_tiling_features.contains(vk::FormatFeatureFlags::TRANSFER_SRC) {
                    let cap_info = info.usage(USAGE | vk::ImageUsageFlags::TRANSFER_SRC);
                    let mut cap_mem = vk::ExternalImageFormatProperties::default();
                    let mut cap_out = vk::ImageFormatProperties2::default().push_next(&mut cap_mem);
                    unsafe { inst.get_physical_device_image_format_properties2(physical, &cap_info, &mut cap_out) }.is_ok()
                        && eligible(pair, m, cap_out.image_format_properties, cap_mem.external_memory_properties, w, h)
                } else { false };
                result.push(Candidate {
                    fourcc,
                    modifier: pair.1,
                    format,
                    capture,
                });
            }
        }
    }
    result.sort_by_key(|c| (c.fourcc != modifier_blob::XR24, c.modifier));
    result.dedup();
    Ok(result)
}

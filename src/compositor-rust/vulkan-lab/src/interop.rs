// SPDX-License-Identifier: GPL-2.0-only
//! Read-only negotiation for the future Vulkan/DRM bridge.
//! No buffers allocated, no device master, no modeset.
use crate::Res;
use ash::vk;
const DMA: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT;
const MAX_MODIFIERS: u32 = 4096;
const INVALID_MODIFIER: u64 = (1 << 56) - 1;
const FORMATS: [(vk::Format, &str); 2] = [
    (vk::Format::B8G8R8A8_UNORM, "XR24"),
    (vk::Format::R8G8B8A8_UNORM, "XB24"),
];
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
struct Candidate {
    modifier: u64,
    planes: u32,
    dedicated: bool,
    width: u32,
    height: u32,
}
fn valid_candidate(
    m: vk::DrmFormatModifierPropertiesEXT,
    p: vk::ImageFormatProperties,
    e: vk::ExternalMemoryProperties,
    w: u32,
    h: u32,
) -> Option<Candidate> {
    let required = vk::FormatFeatureFlags::COLOR_ATTACHMENT | vk::FormatFeatureFlags::TRANSFER_SRC;
    // First bridge handles one plane only. Multi-plane layouts need explicit validation.
    if m.drm_format_modifier == INVALID_MODIFIER
        || m.drm_format_modifier_plane_count != 1
        || !m.drm_format_modifier_tiling_features.contains(required)
        || !e.compatible_handle_types.contains(DMA)
        || !e.external_memory_features.contains(
            vk::ExternalMemoryFeatureFlags::IMPORTABLE | vk::ExternalMemoryFeatureFlags::EXPORTABLE,
        )
        || !p.sample_counts.contains(vk::SampleCountFlags::TYPE_1)
        || p.max_extent.width < w
        || p.max_extent.height < h
        || p.max_extent.depth < 1
        || p.max_mip_levels < 1
        || p.max_array_layers < 1
        || p.max_resource_size < u64::from(w) * u64::from(h) * 4
    {
        return None;
    }
    Some(Candidate {
        modifier: m.drm_format_modifier,
        planes: m.drm_format_modifier_plane_count,
        dedicated: e
            .external_memory_features
            .contains(vk::ExternalMemoryFeatureFlags::DEDICATED_ONLY),
        width: p.max_extent.width,
        height: p.max_extent.height,
    })
}
pub fn probe(inst: &ash::Instance, p: vk::PhysicalDevice, w: u32, h: u32) -> Res<()> {
    // SAFETY: live instance and enumerated physical device, extension support
    // checked before chaining structs. Bounded driver-provided array size.
    unsafe {
        let ext = inst.enumerate_device_extension_properties(p)?;
        let has = |s: &std::ffi::CStr| {
            ext.iter()
                .any(|e| std::ffi::CStr::from_ptr(e.extension_name.as_ptr()) == s)
        };
        if !has(ash::ext::external_memory_dma_buf::NAME)
            || !has(ash::ext::image_drm_format_modifier::NAME)
            || !has(ash::khr::external_memory_fd::NAME)
        {
            println!("VULKAN_INTEROP_UNAVAILABLE missing_required_extensions");
            return Err("DMA-BUF modifier interoperability is not supported".into());
        }
        // Identity emitted for the selected physical device only.
        if has(ash::ext::physical_device_drm::NAME) {
            let mut d = vk::PhysicalDeviceDrmPropertiesEXT::default();
            let mut p2 = vk::PhysicalDeviceProperties2::default().push_next(&mut d);
            inst.get_physical_device_properties2(p, &mut p2);
            if d.has_primary != 0 {
                println!("INTEROP_PRIMARY {}:{}", d.primary_major, d.primary_minor);
            }
        }
        if has(ash::ext::pci_bus_info::NAME) {
            let mut pci = vk::PhysicalDevicePCIBusInfoPropertiesEXT::default();
            let mut p2 = vk::PhysicalDeviceProperties2::default().push_next(&mut pci);
            inst.get_physical_device_properties2(p, &mut p2);
            println!(
                "INTEROP_PCI {:04x}:{:02x}:{:02x}.{}",
                pci.pci_domain, pci.pci_bus, pci.pci_device, pci.pci_function
            );
        }
        let mut count = 0usize;
        for (format, fourcc) in FORMATS {
            let mut list = vk::DrmFormatModifierPropertiesListEXT::default();
            {
                let mut props = vk::FormatProperties2::default().push_next(&mut list);
                inst.get_physical_device_format_properties2(p, format, &mut props);
            }
            let n = list.drm_format_modifier_count;
            if n > MAX_MODIFIERS {
                return Err("modifier list exceeds bound".into());
            }
            if n == 0 {
                continue;
            }
            let mut mods = vec![vk::DrmFormatModifierPropertiesEXT::default(); n as usize];
            let mut list = vk::DrmFormatModifierPropertiesListEXT::default()
                .drm_format_modifier_properties(&mut mods);
            {
                let mut props = vk::FormatProperties2::default().push_next(&mut list);
                inst.get_physical_device_format_properties2(p, format, &mut props);
            }
            let actual = list.drm_format_modifier_count as usize;
            if actual > mods.len() {
                return Err("modifier list changed".into());
            }
            for m in mods.into_iter().take(actual) {
                let mut external =
                    vk::PhysicalDeviceExternalImageFormatInfo::default().handle_type(DMA);
                let mut modifier = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default()
                    .drm_format_modifier(m.drm_format_modifier)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE);
                let info = vk::PhysicalDeviceImageFormatInfo2::default()
                    .format(format)
                    .ty(vk::ImageType::TYPE_2D)
                    .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
                    .usage(
                        vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC,
                    )
                    .push_next(&mut external)
                    .push_next(&mut modifier);
                let mut memory = vk::ExternalImageFormatProperties::default();
                let properties;
                {
                    let mut out = vk::ImageFormatProperties2::default().push_next(&mut memory);
                    match inst.get_physical_device_image_format_properties2(p, &info, &mut out) {
                        Ok(()) => properties = out.image_format_properties,
                        Err(vk::Result::ERROR_FORMAT_NOT_SUPPORTED) => continue,
                        Err(e) => return Err(e.into()),
                    }
                }
                if let Some(c) =
                    valid_candidate(m, properties, memory.external_memory_properties, w, h)
                {
                    println!("VULKAN_MODIFIER fourcc={fourcc} modifier=0x{:016x} planes={} dedicated={} max={}x{}", c.modifier, c.planes, c.dedicated, c.width, c.height);
                    count += 1;
                }
            }
        }
        if count == 0 {
            println!("VULKAN_INTEROP_UNAVAILABLE no_eligible_single_plane_format");
            return Err("no eligible DMA-BUF format/modifier".into());
        }
        println!("VULKAN_INTEROP_CANDIDATES count={count} requested={w}x{h} scope=query_only");
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn eligible() -> (
        vk::DrmFormatModifierPropertiesEXT,
        vk::ImageFormatProperties,
        vk::ExternalMemoryProperties,
    ) {
        (
            vk::DrmFormatModifierPropertiesEXT {
                drm_format_modifier: 0,
                drm_format_modifier_plane_count: 1,
                drm_format_modifier_tiling_features: vk::FormatFeatureFlags::COLOR_ATTACHMENT
                    | vk::FormatFeatureFlags::TRANSFER_SRC,
            },
            vk::ImageFormatProperties {
                max_extent: vk::Extent3D {
                    width: 4096,
                    height: 2160,
                    depth: 1,
                },
                max_mip_levels: 1,
                max_array_layers: 1,
                sample_counts: vk::SampleCountFlags::TYPE_1,
                max_resource_size: 64 * 1024 * 1024,
            },
            vk::ExternalMemoryProperties {
                external_memory_features: vk::ExternalMemoryFeatureFlags::IMPORTABLE
                    | vk::ExternalMemoryFeatureFlags::EXPORTABLE,
                compatible_handle_types: DMA,
                export_from_imported_handle_types: DMA,
            },
        )
    }
    #[test]
    fn accept_exact_and_dedicated() {
        let (m, p, mut e) = eligible();
        assert_eq!(valid_candidate(m, p, e, 1920, 1080).unwrap().modifier, 0);
        e.external_memory_features |= vk::ExternalMemoryFeatureFlags::DEDICATED_ONLY;
        assert!(valid_candidate(m, p, e, 1920, 1080).unwrap().dedicated);
    }
    #[test]
    fn reject_unsafe_or_unsupported_combinations() {
        let (mut m, p, e) = eligible();
        assert!(valid_candidate(m, p, e, 7680, 4320).is_none());
        m.drm_format_modifier_plane_count = 2;
        assert!(valid_candidate(m, p, e, 1280, 720).is_none());
        let (mut m, p, e) = eligible();
        m.drm_format_modifier = INVALID_MODIFIER;
        assert!(valid_candidate(m, p, e, 1280, 720).is_none());
        let (m, p, mut e) = eligible();
        e.external_memory_features = vk::ExternalMemoryFeatureFlags::IMPORTABLE;
        assert!(valid_candidate(m, p, e, 1280, 720).is_none());
        e.compatible_handle_types = vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;
        assert!(valid_candidate(m, p, e, 1280, 720).is_none());
    }
}

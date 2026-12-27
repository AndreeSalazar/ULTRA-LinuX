// SPDX-License-Identifier: GPL-2.0-only
//! One mapping per coherent vertex allocation. Never map a client or scanout image.
use ash::vk;
use crate::{desktop_scene::Vertex, Res};
use std::{mem::size_of, ptr::NonNull};

pub(crate) struct VertexMap {
    memory: vk::DeviceMemory,
    capacity: usize,
    mapped: Option<NonNull<u8>>,
}

fn byte_range(capacity: usize, first: usize, end: usize) -> Option<std::ops::Range<usize>> {
    if first > end || end > capacity { return None; }
    Some(first.checked_mul(size_of::<Vertex>())?..end.checked_mul(size_of::<Vertex>())?)
}

impl VertexMap {
    /// The caller owns a live HOST_VISIBLE | HOST_COHERENT allocation of
    /// at least capacity vertices. Release this mapping before freeing it.
    pub(crate) unsafe fn open(dev: &ash::Device, memory: vk::DeviceMemory, capacity: usize) -> Res<Self> {
        let bytes = byte_range(capacity, 0, capacity).filter(|r| !r.is_empty())
            .ok_or("invalid vertex capacity")?.end;
        let mapped = match dev.map_memory(memory, 0, bytes as u64, vk::MemoryMapFlags::empty()) {
            Ok(ptr) => Some(NonNull::new(ptr.cast()).ok_or("null vertex mapping")?),
            // Address space pressure may still allow the smaller, original range.
            Err(vk::Result::ERROR_MEMORY_MAP_FAILED) => None,
            Err(e) => return Err(e.into()),
        };
        Ok(Self { memory, capacity, mapped })
    }

    /// Only before the first submit or after this slot's fence has retired.
    /// A cursor-only change preserves all bytes preceding first.
    pub(crate) unsafe fn write(&mut self, dev: &ash::Device, vertices: &[Vertex], first: usize) -> Res<usize> {
        let range = byte_range(self.capacity, first, vertices.len()).ok_or("vertex upload bounds")?;
        if range.is_empty() { return Ok(0); }
        let dst = match self.mapped {
            Some(p) => p.as_ptr(),
            None => dev.map_memory(self.memory, 0, range.end as u64, vk::MemoryMapFlags::empty())?.cast(),
        };
        std::ptr::copy_nonoverlapping(vertices.as_ptr().add(first).cast::<u8>(), dst.add(range.start), range.len());
        if self.mapped.is_none() { dev.unmap_memory(self.memory); }
        Ok(range.len())
    }

    pub(crate) unsafe fn close(self, dev: &ash::Device) {
        if self.mapped.is_some() { dev.unmap_memory(self.memory); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_tail_and_hidden_cursor_are_bounded() {
        assert_eq!(byte_range(300_000, 8, 10), Some(224..280));
        assert_eq!(byte_range(300_000, 8, 8), Some(224..224));
        assert_eq!(byte_range(300_000, 0, 300_000), Some(0..8_400_000));
        assert_eq!(byte_range(300_000, 0, 300_001), None);
        assert_eq!(byte_range(10, 6, 5), None);
        assert_eq!(byte_range(usize::MAX, 0, usize::MAX), None);
    }
}

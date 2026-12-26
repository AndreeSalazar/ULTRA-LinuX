// SPDX-License-Identifier: GPL-2.0-only
//! Explicit screenshot of the composed Vulkan frame. No resident staging
//! allocation, screen scraping service, continuous GPU readback or networking.
use crate::Res;
use ash::vk;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
const MAX_PIXELS: u64 = 3840 * 2160;

pub struct Capture {
    dev: ash::Device,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    x:u32,
    y:u32,
    w: u32,
    h: u32,
    bgra: bool,
    len: usize,
    /// Protect against destruction if the submission's bounded wait failed.
    pub in_flight: bool,
    pub saved: bool,
    pub clipboard_file: Option<File>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        unsafe {
            if self.in_flight {
                let _ = self.dev.device_wait_idle();
            }
            if self.buffer != vk::Buffer::null() {
                self.dev.destroy_buffer(self.buffer, None);
            }
            if self.memory != vk::DeviceMemory::null() {
                self.dev.free_memory(self.memory, None);
            }
        }
    }
}

impl Capture {
    pub fn new(
        dev: &ash::Device,
        memory: &vk::PhysicalDeviceMemoryProperties,
        w: u32,
        h: u32,
        format: vk::Format,
    ) -> Res<Self> {
        let rect=ultra_compositor_core::Rect::new(0,0,w,h).map_err(|_|"bad capture extent")?;
        Self::new_region(dev,memory,w,h,format,rect)
    }
    pub fn dimensions(&self)->(u32,u32){(self.w,self.h)}
    pub fn bytes_readback(&self)->u64{self.len as u64}
    pub fn new_region(dev:&ash::Device,memory:&vk::PhysicalDeviceMemoryProperties,screen_w:u32,screen_h:u32,format:vk::Format,rect:ultra_compositor_core::Rect)->Res<Self>{
        let full=ultra_compositor_core::Rect::new(0,0,screen_w,screen_h).map_err(|_|"bad capture screen")?;
        if !full.contains(rect){return Err("capture region outside output".into());}
        let (w,h)=(rect.width(),rect.height());
        let len = pixel_bytes(w, h)?;
        let bgra = match format {
            vk::Format::B8G8R8A8_UNORM => true,
            vk::Format::R8G8B8A8_UNORM => false,
            _ => return Err("unsupported capture pixel format".into()),
        };
        let mut this = Self {
            dev: dev.clone(),
            buffer: vk::Buffer::null(),
            memory: vk::DeviceMemory::null(),
            x:rect.x(),y:rect.y(),w,h,
            bgra,
            len,
            in_flight: false,
            saved: false,
            clipboard_file:None,
        };
        unsafe {
            this.buffer = dev.create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(len as u64)
                    .usage(vk::BufferUsageFlags::TRANSFER_DST)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE),
                None,
            )?;
            let req = dev.get_buffer_memory_requirements(this.buffer);
            let bits = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            let i = (0..memory.memory_type_count)
                .find(|&i| {
                    req.memory_type_bits & (1 << i) != 0
                        && memory.memory_types[i as usize].property_flags.contains(bits)
                })
                .ok_or("capture requires host-coherent staging memory")?;
            if req.size > MAX_PIXELS * 4 + 1024 * 1024 {
                return Err("capture allocation exceeds bound".into());
            }
            this.memory = dev.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(req.size)
                    .memory_type_index(i),
                None,
            )?;
            dev.bind_buffer_memory(this.buffer, this.memory, 0)?;
        }
        Ok(this)
    }

    /// Call only after render pass completion on the compositor's own image,
    /// before releasing image ownership to the foreign/KMS queue.
    pub unsafe fn record(
        &self,
        cmd: vk::CommandBuffer,
        image: vk::Image,
        range: vk::ImageSubresourceRange,
    ) {
        let to_copy = [vk::ImageMemoryBarrier::default()
            .image(image)
            .subresource_range(range)
            .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::TRANSFER_READ)];
        self.dev.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &to_copy,
        );
        let region = [vk::BufferImageCopy::default()
            .image_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .layer_count(1),
            )
            .image_offset(vk::Offset3D{x:self.x as i32,y:self.y as i32,z:0})
            .image_extent(vk::Extent3D {
                width: self.w,
                height: self.h,
                depth: 1,
            })];
        self.dev.cmd_copy_image_to_buffer(
            cmd,
            image,
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            self.buffer,
            &region,
        );
        let to_host = [vk::BufferMemoryBarrier::default()
            .buffer(self.buffer)
            .size(self.len as u64)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::HOST_READ)];
        self.dev.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::HOST,
            vk::DependencyFlags::empty(),
            &[],
            &to_host,
            &[],
        );
    }
    #[cfg(test)]
    pub fn test_pixels(&self)->Res<Vec<u8>>{
        if self.in_flight{return Err("capture fence not completed".into());}
        unsafe{
            let ptr=self.dev.map_memory(self.memory,0,self.len as u64,vk::MemoryMapFlags::empty())?;
            let bytes=std::slice::from_raw_parts(ptr.cast::<u8>(),self.len).to_vec();
            self.dev.unmap_memory(self.memory);Ok(bytes)
        }
    }
    /// Save only when the command submission's fence signalled successfully.
    pub fn save(&self) -> Res<(PathBuf,File)> {
        if self.in_flight {
            return Err("capture fence has not completed".into());
        }
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_dir())
            .ok_or("absolute HOME unavailable")?;
        let preferred = if home.join("Imágenes").is_dir() || !home.join("Pictures").is_dir() {
            home.join("Imágenes")
        } else {
            home.join("Pictures")
        };
        let dir = preferred.join("Capturas");
        fs::create_dir_all(&dir)?;
        let n = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = dir.join(format!("captura_grafito_{n}.png"));
        let mut file = OpenOptions::new()
            .mode(0o600)
            .write(true)
            .read(true)
            .create_new(true)
            .open(&path)?;
        let result = (|| -> Res<()> {
            // SAFETY: bound host-coherent allocation and signalled submission.
            let ptr = unsafe {
                self.dev.map_memory(
                    self.memory,
                    0,
                    self.len as u64,
                    vk::MemoryMapFlags::empty(),
                )?
            };
            let bytes = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), self.len) };
            let result = png(&mut file, bytes, self.w, self.h, self.bgra);
            unsafe { self.dev.unmap_memory(self.memory) };
            result?;
            file.flush()?;
            Ok(())
        })();
        if let Err(e) = result {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(e);
        }
        Ok((path,file))
    }
}

fn pixel_bytes(w: u32, h: u32) -> Res<usize> {
    if w == 0 || h == 0 || w > 3840 || h > 2160 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err("capture dimensions outside bound".into());
    }
    Ok(w as usize * h as usize * 4)
}

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = !0u32;
    for &part in parts {
        for &byte in part {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
            }
        }
    }
    !crc
}

fn chunk(out: &mut impl Write, kind: &[u8; 4], data: &[u8]) -> io::Result<()> {
    out.write_all(&(data.len() as u32).to_be_bytes())?;
    out.write_all(kind)?;
    out.write_all(data)?;
    out.write_all(&crc32(&[kind, data]).to_be_bytes())
}

/// RGB PNG (opaque scanout; ignore unused X/alpha). Streaming zlib stored
/// DEFLATE blocks: one scanline temporary buffer, no new package dependency.
pub(crate) fn png(
    out: &mut impl Write,
    pixels: &[u8],
    w: u32,
    h: u32,
    bgra: bool,
) -> io::Result<()> {
    if pixel_bytes(w, h).ok() != Some(pixels.len()) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "capture image bounds"));
    }
    out.write_all(b"\x89PNG\r\n\x1a\n")?;
    let mut header = [0u8; 13];
    header[0..4].copy_from_slice(&w.to_be_bytes());
    header[4..8].copy_from_slice(&h.to_be_bytes());
    header[8] = 8;
    header[9] = 2; // truecolor RGB
    chunk(out, b"IHDR", &header)?;
    chunk(out, b"IDAT", &[0x78, 0x01])?; // zlib, fastest / stored
    let mut a = 1u32;
    let mut b = 0u32;
    let row_len = 1 + w as usize * 3;
    let mut block = Vec::with_capacity(row_len + 5);
    for (i, row) in pixels.chunks_exact(w as usize * 4).enumerate() {
        block.clear();
        block.push(u8::from(i + 1 == h as usize)); // BFINAL, BTYPE=00
        let len = row_len as u16;
        block.extend_from_slice(&len.to_le_bytes());
        block.extend_from_slice(&(!len).to_le_bytes());
        block.push(0); // PNG filter None
        for px in row.chunks_exact(4) {
            let rgb=if bgra { [px[2], px[1], px[0]] } else { [px[0], px[1], px[2]] }; block.extend_from_slice(&rgb);
        }
        for &byte in &block[5..] {
            a = (a + u32::from(byte)) % 65521;
            b = (b + a) % 65521;
        }
        chunk(out, b"IDAT", &block)?;
    }
    chunk(out, b"IDAT", &((b << 16) | a).to_be_bytes())?;
    chunk(out, b"IEND", &[])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn png_check_scanline_order_and_crc() {
        let mut bytes = Vec::new();
        png(&mut bytes, &[1, 2, 3, 0, 4, 5, 6, 255], 2, 1, true).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(crc32(&[b"123456789"]), 0xcbf4_3926);
        let mut pos = 8;
        let mut idat = Vec::new();
        while pos < bytes.len() {
            let n = u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
            let kind = &bytes[pos + 4..pos + 8];
            let data = &bytes[pos + 8..pos + 8 + n];
            let crc = u32::from_be_bytes(bytes[pos + 8 + n..pos + 12 + n].try_into().unwrap());
            assert_eq!(crc, crc32(&[kind, data]));
            if kind == b"IDAT" {
                idat.extend_from_slice(data);
            }
            pos += 12 + n;
        }
        assert_eq!(&idat[..7], &[0x78, 0x01, 1, 7, 0, 248, 255]);
        assert_eq!(&idat[7..14], &[0, 3, 2, 1, 6, 5, 4]);
        assert_eq!(&idat[14..], &[0, 71, 0, 22]); // Adler32
        let mut rgba = Vec::new();
        png(&mut rgba, &[1, 2, 3, 255], 1, 1, false).unwrap();
        assert!(rgba.windows(4).any(|w| w == [0, 1, 2, 3]));
        assert!(png(&mut rgba, &[1, 2, 3], 1, 1, false).is_err());
    }
}

// SPDX-License-Identifier: GPL-2.0-only
//! Single-flight screenshot writer. No GPU, seat, protocol or client state.
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufWriter, Write},
    path::Path,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub(super) const MAX_PIXELS: u64 = 3840 * 2160;
pub(super) fn pixel_bytes(w: u32, h: u32) -> io::Result<usize> {
    if w == 0 || h == 0 || w > 3840 || h > 2160 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "capture dimensions outside bound",
        ));
    }
    Ok(w as usize * h as usize * 4)
}

pub struct Pixels {
    pub(super) bytes: Vec<u8>,
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) bgra: bool,
}

#[derive(Default)]
pub struct Writer {
    result: Option<Receiver<io::Result<File>>>,
}
impl Writer {
    pub fn busy(&self) -> bool {
        self.result.is_some()
    }
    pub fn start(&mut self, pixels: Pixels) -> io::Result<()> {
        self.spawn(move || {
            let home = std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .filter(|p| p.is_absolute() && p.is_dir())
                .ok_or_else(|| io::Error::other("absolute HOME unavailable"))?;
            let preferred = if home.join("Imágenes").is_dir() || !home.join("Pictures").is_dir() {
                home.join("Imágenes")
            } else {
                home.join("Pictures")
            };
            save(&preferred.join("Capturas"), pixels)
        })
    }
    fn spawn(
        &mut self,
        task: impl FnOnce() -> io::Result<File> + Send + 'static,
    ) -> io::Result<()> {
        if self.busy() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("grafito-png".into())
            .spawn(move || {
                let _ = tx.send(task());
            })?;
        self.result = Some(rx);
        Ok(())
    }
    pub fn poll(&mut self) -> Option<io::Result<File>> {
        let result = match self.result.as_ref()?.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(io::Error::other("capture worker stopped")),
            Ok(result) => result,
        };
        self.result = None;
        Some(result)
    }
    /// Only after the display has been restored. Never join a stuck disk write.
    pub fn finish(&mut self) -> Option<io::Result<File>> {
        Some(
            self.result
                .take()?
                .recv_timeout(Duration::from_millis(750))
                .unwrap_or_else(|err| Err(io::Error::other(err))),
        )
    }
}

fn save(dir: &Path, pixels: Pixels) -> io::Result<File> {
    fs::create_dir_all(dir)?;
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let path = dir.join(format!("captura_grafito_{n}.png"));
    let tmp = dir.join(format!(".grafito-{}-{n}.part", std::process::id()));
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let file = options.open(&tmp)?;
    let result = (|| {
        let mut out = BufWriter::with_capacity(64 * 1024, &file);
        png(&mut out, &pixels.bytes, pixels.w, pixels.h, pixels.bgra)?;
        out.flush()?;
        // Publish a complete inode without replacing any existing file.
        fs::hard_link(&tmp, &path)
    })();
    let _ = fs::remove_file(&tmp);
    result?;
    Ok(file)
}

const CRC_TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut x = i as u32;
        let mut bit = 0;
        while bit < 8 {
            x = (x >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(x & 1));
            bit += 1;
        }
        table[i] = x;
        i += 1;
    }
    table
};

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = !0u32;
    for &part in parts {
        for &byte in part {
            crc = (crc >> 8) ^ CRC_TABLE[((crc as u8) ^ byte) as usize];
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
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "capture image bounds",
        ));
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
            let rgb = if bgra {
                [px[2], px[1], px[0]]
            } else {
                [px[0], px[1], px[2]]
            };
            block.extend_from_slice(&rgb);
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
    fn queue_rejects_a_second_request_and_recovers_from_error() {
        let mut writer = Writer::default();
        let (tx, rx) = mpsc::channel();
        writer
            .spawn(move || {
                rx.recv().unwrap();
                Err(io::ErrorKind::PermissionDenied.into())
            })
            .unwrap();
        assert!(writer.poll().is_none());
        assert_eq!(
            writer.spawn(|| unreachable!()).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        tx.send(()).unwrap();
        assert_eq!(
            writer.finish().unwrap().unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(!writer.busy());
        assert!(writer.poll().is_none());
    }
    #[test]
    fn publishes_only_complete_images() {
        let dir = std::env::temp_dir().join(format!(
            "grafito-png-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let pixels = |bytes| Pixels {
            bytes,
            w: 1,
            h: 1,
            bgra: false,
        };
        assert!(save(&dir, pixels(vec![0; 3])).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let file = save(&dir, pixels(vec![0; 4])).unwrap();
        let files: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(files.len(), 1);
        let bytes = fs::read(&files[0]).unwrap();
        assert_eq!(file.metadata().unwrap().len(), bytes.len() as u64);
        assert_eq!(&bytes[bytes.len() - 8..bytes.len() - 4], b"IEND");
        drop(file);
        fs::remove_file(&files[0]).unwrap();
        fs::remove_dir(dir).unwrap();
    }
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

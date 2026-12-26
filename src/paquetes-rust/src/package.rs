//! ULTRA package v1: bounded, deterministic, regular files and same-dir links.
use crate::{valid_name, valid_sha, valid_version, Result};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Path,
};
const MAGIC: &[u8; 8] = b"UPKG\0\x01\r\n";
const MAX_MANIFEST: usize = 1024 * 1024;
const MAX_PAYLOAD: u64 = 256 * 1024 * 1024;
const MAX_ENTRIES: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub mode: u16,
    pub bytes: u64,
    pub hash: String,
    pub target: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub architecture: String,
    pub source_hash: String,
    pub entries: Vec<Entry>,
}
fn component(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
}
fn path_ok(s: &str) -> bool {
    s.starts_with("usr/") && s.len() <= 512 && s.split('/').all(component)
}
fn parse(text: &str) -> Result<Manifest> {
    let mut lines = text.lines();
    let head: Vec<_> = lines
        .next()
        .ok_or("empty package manifest")?
        .split('\t')
        .collect();
    if head.len() != 5
        || head[0] != "ULTRA-PKG-1"
        || !valid_name(head[1])
        || !valid_version(head[2])
        || !valid_name(head[3])
        || !valid_sha(head[4])
    {
        return Err("bad package header".into());
    }
    let mut entries = Vec::<Entry>::new();
    let mut total = 0u64;
    for line in lines {
        let fields: Vec<_> = line.split('\t').collect();
        if fields.len() != 6 || !path_ok(fields[4]) || entries.len() >= MAX_ENTRIES {
            return Err("bad package entry".into());
        }
        let size = fields[2].parse::<u64>().map_err(|_| "invalid size")?;
        let (mode, target) = match fields[0] {
            "F" if matches!(fields[1], "0644" | "0755")
                && valid_sha(fields[3])
                && fields[5] == "-" =>
            {
                (u16::from_str_radix(fields[1], 8).map_err(|_| "mode")?, None)
            }
            "L" if fields[1] == "0777" && size == 0 && fields[3] == "-" && component(fields[5]) => {
                (0o777, Some(fields[5].into()))
            }
            _ => return Err("unsafe package type, mode or link".into()),
        };
        if entries.last().is_some_and(|p| p.path.as_str() >= fields[4]) {
            return Err("unsorted or duplicate path".into());
        }
        total = total
            .checked_add(size)
            .filter(|n| *n <= MAX_PAYLOAD)
            .ok_or("payload limit")?;
        entries.push(Entry {
            path: fields[4].into(),
            mode,
            bytes: size,
            hash: fields[3].to_ascii_lowercase(),
            target,
        });
    }
    if entries.is_empty() {
        return Err("empty package".into());
    }
    let names: BTreeSet<_> = entries.iter().map(|e| e.path.as_str()).collect();
    let map: BTreeMap<_, _> = entries.iter().map(|e| (e.path.as_str(), e)).collect();
    for e in &entries {
        let parts: Vec<_> = e.path.split('/').collect();
        for n in 1..parts.len() {
            if names.contains(parts[..n].join("/").as_str()) {
                return Err("non-directory ancestor".into());
            }
        }
        if let Some(t) = &e.target {
            let parent = e.path.rsplit_once('/').ok_or("missing link parent")?.0;
            let full = format!("{parent}/{t}");
            if !map
                .get(full.as_str())
                .is_some_and(|item| item.target.is_none())
            {
                return Err("link target must be a local regular file".into());
            }
        }
    }
    Ok(Manifest {
        name: head[1].into(),
        version: head[2].into(),
        architecture: head[3].into(),
        source_hash: head[4].to_ascii_lowercase(),
        entries,
    })
}

fn read_exact(r: &mut impl Read, b: &mut [u8]) -> Result<()> {
    r.read_exact(b)
        .map_err(|e| format!("truncated package: {e}"))
}
fn verify_payload(reader: &mut impl Read, manifest: &Manifest) -> Result<()> {
    let mut buf = [0u8; 65536];
    for e in &manifest.entries {
        if e.target.is_some() {
            continue;
        }
        let mut remaining = e.bytes;
        let mut h = Sha256::new();
        while remaining > 0 {
            let sz = remaining.min(buf.len() as u64) as usize;
            read_exact(reader, &mut buf[..sz])?;
            h.update(&buf[..sz]);
            remaining -= sz as u64;
        }
        if format!("{:x}", h.finalize()) != e.hash {
            return Err(format!("hash mismatch: {}", e.path));
        }
    }
    if reader.read(&mut buf[..1]).map_err(|e| e.to_string())? != 0 {
        return Err("trailing package data".into());
    }
    Ok(())
}

pub fn verify(reader: &mut impl Read) -> Result<Manifest> {
    let mut magic = [0u8; 8];
    read_exact(reader, &mut magic)?;
    if &magic != MAGIC {
        return Err("bad package magic".into());
    }
    let mut length = [0u8; 4];
    read_exact(reader, &mut length)?;
    let len = u32::from_le_bytes(length) as usize;
    if len == 0 || len > MAX_MANIFEST {
        return Err("manifest size".into());
    }
    let mut raw = vec![0; len];
    read_exact(reader, &mut raw)?;
    let text = std::str::from_utf8(&raw).map_err(|_| "manifest UTF8")?;
    if text.contains('\r')
        || !text.ends_with('\n')
        || text.bytes().any(|b| b < 32 && b != b'\t' && b != b'\n')
    {
        return Err("manifest encoding".into());
    }
    let m = parse(text)?;
    verify_payload(reader, &m)?;
    Ok(m)
}
pub fn verify_source(path: &Path, expected: &str) -> Result<u64> {
    if !valid_sha(expected) {
        return Err("invalid expected SHA256".into());
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > MAX_PAYLOAD {
        return Err("invalid source size/type".into());
    }
    let mut r = file.take(MAX_PAYLOAD + 1);
    let mut h = Sha256::new();
    let mut buf = [0; 65536];
    let mut count = 0u64;
    loop {
        let n = r.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        count += n as u64;
        h.update(&buf[..n]);
    }
    if count > MAX_PAYLOAD || format!("{:x}", h.finalize()) != expected.to_ascii_lowercase() {
        return Err("source hash mismatch".into());
    }
    Ok(count)
}

/// Stage an already authenticated package in a *new* private directory on Unix.
/// Caller must obtain expected_sha from a trusted, verified catalog.
/// No scripts, existing root modifications, privilege elevation or activation.
#[cfg(unix)]
pub fn stage(path: &Path, output: &Path, expected_sha: &str) -> Result<Manifest> {
    use std::{
        fs::{self, DirBuilder, OpenOptions},
        io::{Cursor, Write},
        os::unix::fs::{symlink, DirBuilderExt, PermissionsExt},
    };
    if !valid_sha(expected_sha) {
        return Err("invalid expected package SHA".into());
    }
    let f = fs::File::open(path).map_err(|e| e.to_string())?;
    if !f.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("not regular package".into());
    }
    let mut contents = Vec::new();
    f.take(MAX_PAYLOAD + MAX_MANIFEST as u64 + 13)
        .read_to_end(&mut contents)
        .map_err(|e| e.to_string())?;
    if contents.len() as u64 > MAX_PAYLOAD + MAX_MANIFEST as u64 + 12
        || format!("{:x}", Sha256::digest(&contents)) != expected_sha.to_ascii_lowercase()
    {
        return Err("package SHA mismatch".into());
    }
    let manifest = verify(&mut Cursor::new(&contents))?;
    let len = u32::from_le_bytes(
        contents[8..12]
            .try_into()
            .map_err(|_| "bad manifest length")?,
    ) as usize;
    let mut cursor = 12 + len;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent).map_err(|e| e.to_string())?;
    let name = output.file_name().ok_or("missing stage directory name")?;
    let root = parent.join(name);
    DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .map_err(|e| format!("stage must be new: {e}"))?;
    // A failure after creating the directory leaves an incomplete stage, never an installed root.
    for entry in manifest.entries.iter().filter(|e| e.target.is_none()) {
        let path = root.join(&entry.path);
        fs::create_dir_all(path.parent().ok_or("missing parent")?).map_err(|e| e.to_string())?;
        let end = cursor
            .checked_add(entry.bytes as usize)
            .filter(|n| *n <= contents.len())
            .ok_or("bad payload offset")?;
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .map_err(|e| e.to_string())?;
        file.write_all(&contents[cursor..end])
            .map_err(|e| e.to_string())?;
        file.set_permissions(fs::Permissions::from_mode(entry.mode as u32))
            .map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        cursor = end;
    }
    // Links only after all files, and by parser contract targets are sibling regular files.
    for entry in manifest.entries.iter().filter(|e| e.target.is_some()) {
        let link = root.join(&entry.path);
        fs::create_dir_all(link.parent().ok_or("missing parent")?).map_err(|e| e.to_string())?;
        symlink(entry.target.as_deref().ok_or("missing target")?, link)
            .map_err(|e| e.to_string())?;
    }
    let mut marker = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(root.join(".ultra-stage-complete"))
        .map_err(|e| e.to_string())?;
    writeln!(
        marker,
        "{}\t{}",
        manifest.name,
        expected_sha.to_ascii_lowercase()
    )
    .map_err(|e| e.to_string())?;
    marker.sync_all().map_err(|e| e.to_string())?;
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn blob(entries: &str, payload: &[u8]) -> Vec<u8> {
        let m = format!(
            "ULTRA-PKG-1\tdemo\t1.0\tx86_64\t{}\n{entries}",
            "a".repeat(64)
        );
        [
            MAGIC.as_slice(),
            &(m.len() as u32).to_le_bytes(),
            m.as_bytes(),
            payload,
        ]
        .concat()
    }
    fn file(path: &str) -> String {
        format!("F\t0644\t3\t{:x}\t{path}\t-\n", Sha256::digest(b"abc"))
    }
    #[test]
    fn accepts_regular_and_local_link() {
        let b = blob(
            &format!("{}L\t0777\t0\t-\tusr/lib/b\ta\n", file("usr/lib/a")),
            b"abc",
        );
        assert_eq!(verify(&mut b.as_slice()).unwrap().entries.len(), 2);
    }
    #[test]
    fn rejects_corrupted_truncated_or_extra() {
        for payload in [b"abd".as_slice(), b"ab", b"abcd"] {
            assert!(verify(&mut blob(&file("usr/lib/a"), payload).as_slice()).is_err())
        }
    }
    #[test]
    fn rejects_paths_and_modes() {
        for p in [
            "usr/../x",
            "usr//x",
            "/usr/bin/x",
            "usr/bin/a\\b",
            "usr/bin/a:b",
            "usr/bin/..",
        ] {
            assert!(verify(&mut blob(&file(p), b"abc").as_slice()).is_err());
        }
        assert!(
            verify(&mut blob(&file("usr/bin/a").replace("0644", "4755"), b"abc").as_slice())
                .is_err()
        );
    }
    #[test]
    fn rejects_duplicate_parent_and_link_escape() {
        for e in [
            format!("{}{}", file("usr/a"), file("usr/a")),
            format!("{}{}", file("usr/a"), file("usr/a/b")),
            "L\t0777\t0\t-\tusr/lib/a\t../b\n".into(),
            "L\t0777\t0\t-\tusr/lib/a\ta\n".into(),
        ] {
            assert!(verify(&mut blob(&e, b"abcabc").as_slice()).is_err());
        }
    }
}

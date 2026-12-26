//! Inventory of the local pacman database; no pacman commands or version inference.
use crate::{valid_name, valid_version, Result, MAX_INPUT, MAX_PACKAGES};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::Path,
};

#[derive(Debug, PartialEq, Eq)]
pub struct Record {
    pub name: String,
    pub version: String,
    pub base: String,
    pub architecture: String,
    pub reason: String,
    pub size: Option<u64>,
    pub licenses: Vec<String>,
    pub depends: Vec<String>,
    pub optdepends: Vec<String>,
    pub provides: Vec<String>,
    pub conflicts: Vec<String>,
    pub replaces: Vec<String>,
    pub url: String,
}

fn fields(text: &str) -> Result<BTreeMap<String, Vec<String>>> {
    if text.len() > 65536 {
        return Err("oversized desc".into());
    }
    let mut map = BTreeMap::new();
    let mut current = None::<String>;
    for line in text.lines() {
        if line.is_empty() {
            current = None;
            continue;
        }
        if current.is_none() {
            let key = line
                .strip_prefix('%')
                .and_then(|s| s.strip_suffix('%'))
                .filter(|s| {
                    !s.is_empty()
                        && s.len() <= 64
                        && s.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')
                })
                .ok_or("invalid desc header")?;
            if map.insert(key.to_owned(), Vec::new()).is_some() {
                return Err("duplicate desc field".into());
            }
            if map.len() > 128 {
                return Err("too many desc fields".into());
            }
            current = Some(key.to_owned());
        } else if let Some(key) = &current {
            if line.len() > 4096 || line.chars().any(char::is_control) {
                return Err("invalid desc value".into());
            }
            let entry = map.get_mut(key).ok_or("missing field")?;
            if entry.len() >= 1024 {
                return Err("oversized desc field".into());
            }
            entry.push(line.to_owned());
        }
    }
    Ok(map)
}

fn one(map: &BTreeMap<String, Vec<String>>, key: &str, optional: bool) -> Result<String> {
    match map.get(key).map(Vec::as_slice) {
        Some([v]) => Ok(v.clone()),
        None if optional => Ok(String::new()),
        _ => Err(format!("missing/invalid %{key}%")),
    }
}

fn many(map: &BTreeMap<String, Vec<String>>, key: &str) -> Vec<String> {
    map.get(key).cloned().unwrap_or_default()
}

/// Dependency/provide name only. Version ordering, ABI and conflicts are not resolved here.
pub fn requirement_name(raw: &str) -> Result<&str> {
    let i = raw.find(['<', '>', '=']).unwrap_or(raw.len());
    let (name, rest) = raw.split_at(i);
    if !valid_name(name) {
        return Err(format!("invalid dependency name {name}"));
    }
    if !rest.is_empty() {
        let v = rest
            .strip_prefix(">=")
            .or_else(|| rest.strip_prefix("<="))
            .or_else(|| rest.strip_prefix(['=', '<', '>']))
            .ok_or("bad relation")?;
        if !valid_version(v) {
            return Err("bad dependency version".into());
        }
    }
    Ok(name)
}

pub fn parse_desc(text: &str) -> Result<Record> {
    let m = fields(text)?;
    let name = one(&m, "NAME", false)?;
    let version = one(&m, "VERSION", false)?;
    let base = one(&m, "BASE", true)?;
    let architecture = one(&m, "ARCH", false)?;
    let reason = one(&m, "REASON", true)?;
    if !valid_name(&name)
        || !valid_version(&version)
        || (!base.is_empty() && !valid_name(&base))
        || !valid_name(&architecture)
        || !matches!(reason.as_str(), "" | "0" | "1")
    {
        return Err("invalid package identity/reason".into());
    }
    let size = match one(&m, "SIZE", true)?.as_str() {
        "" => None,
        s => Some(s.parse().map_err(|_| "invalid size")?),
    };
    let record = Record {
        name,
        version,
        base,
        architecture,
        reason,
        size,
        licenses: many(&m, "LICENSE"),
        depends: many(&m, "DEPENDS"),
        optdepends: many(&m, "OPTDEPENDS"),
        provides: many(&m, "PROVIDES"),
        conflicts: many(&m, "CONFLICTS"),
        replaces: many(&m, "REPLACES"),
        url: one(&m, "URL", true)?,
    };
    for field in [
        &record.depends,
        &record.provides,
        &record.conflicts,
        &record.replaces,
    ] {
        for raw in field {
            requirement_name(raw)?;
        }
    }
    Ok(record)
}

pub fn load_desc(directory: &Path) -> Result<BTreeMap<String, Record>> {
    let md = fs::symlink_metadata(directory).map_err(|e| e.to_string())?;
    if !md.is_dir() || md.file_type().is_symlink() {
        return Err("not a plain metadata directory".into());
    }
    let mut records = BTreeMap::new();
    let mut total = 0;
    for entry in fs::read_dir(directory).map_err(|e| e.to_string())? {
        let e = entry.map_err(|e| e.to_string())?;
        if !e.file_type().map_err(|e| e.to_string())?.is_file()
            || e.path().extension().and_then(|p| p.to_str()) != Some("desc")
        {
            return Err("unexpected metadata directory entry".into());
        }
        let mut buf = Vec::new();
        fs::File::open(e.path())
            .map_err(|e| e.to_string())?
            .take(65537)
            .read_to_end(&mut buf)
            .map_err(|e| e.to_string())?;
        total += buf.len();
        if total > MAX_INPUT || records.len() >= MAX_PACKAGES {
            return Err("metadata inventory cap".into());
        }
        let r = parse_desc(std::str::from_utf8(&buf).map_err(|_| "invalid UTF-8")?)?;
        if records.insert(r.name.clone(), r).is_some() {
            return Err("duplicate package".into());
        }
    }
    if records.is_empty() {
        return Err("empty metadata inventory".into());
    }
    Ok(records)
}

pub fn name_candidates(
    records: &BTreeMap<String, Record>,
) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let mut index = BTreeMap::<String, BTreeSet<String>>::new();
    for (name, r) in records {
        index.entry(name.clone()).or_default().insert(name.clone());
        for p in &r.provides {
            index
                .entry(requirement_name(p)?.to_owned())
                .or_default()
                .insert(name.clone());
        }
    }
    Ok(index)
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: &str = "%NAME%\nfoo\n\n%VERSION%\n1:2.0-3\n\n%ARCH%\nx86_64\n\n";
    #[test]
    fn retains_relations() {
        let r=parse_desc(&format!("{BASE}%DEPENDS%\nlibfoo.so=2-64\nbar>=1:2\n\n%OPTDEPENDS%\nother: extra feature\n\n%PROVIDES%\nfoo-api=2\n\n%CONFLICTS%\nold<3\n")).unwrap();
        assert_eq!(r.depends, ["libfoo.so=2-64", "bar>=1:2"]);
        assert_eq!(r.optdepends, ["other: extra feature"]);
        assert_eq!(r.reason, "");
        assert_eq!(r.size, None);
    }
    #[test]
    fn rejects_bad_metadata() {
        assert!(parse_desc(&format!("{BASE}%NAME%\nx\n")).is_err());
        assert!(parse_desc(&format!("{BASE}%DEPENDS%\n../bad\n")).is_err());
        assert!(parse_desc(&format!("{BASE}%REASON%\n9\n")).is_err());
        assert!(parse_desc(&format!("{BASE}%DEPENDS%\nfoo==1\n")).is_err());
    }
    #[test]
    fn provider_names_not_version_resolution() {
        let r = parse_desc(&format!("{BASE}%PROVIDES%\nvirtual=1\n")).unwrap();
        let index = name_candidates(&BTreeMap::from([("foo".into(), r)])).unwrap();
        assert_eq!(index["virtual"], BTreeSet::from(["foo".into()]));
        assert_eq!(requirement_name("virtual>=100").unwrap(), "virtual");
    }
}

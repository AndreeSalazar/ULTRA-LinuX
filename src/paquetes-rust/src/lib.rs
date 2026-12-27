//! ULTRA PKG: bounded, deterministic planning. No execution or filesystem writes.
#![forbid(unsafe_code)]
use std::collections::{BTreeMap, BTreeSet};

pub mod arch_db;
pub mod package;
pub mod transition;

pub const MAX_INPUT: usize = 4 * 1024 * 1024;
const MAX_PACKAGES: usize = 4096;
const MAX_EDGES: usize = 128;
const MAX_DEPTH: usize = 128;
pub type Inventory = BTreeMap<String, String>;
pub type Result<T> = std::result::Result<T, String>;

fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-@".contains(&b))
}
fn valid_version(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+:-~".contains(&b))
}
fn valid_sha(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn input_ok(s: &str) -> Result<()> {
    if s.len() > MAX_INPUT {
        Err("input too large".into())
    } else {
        Ok(())
    }
}
pub fn inventory(text: &str) -> Result<Inventory> {
    input_ok(text)?;
    let mut out = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let mut fields = line.split_ascii_whitespace();
        let Some(name) = fields.next() else { continue };
        let ver = fields.next().unwrap_or("");
        if !valid_name(name) || !valid_version(ver) || fields.next().is_some() {
            return Err(format!("invalid inventory line {}", n + 1));
        }
        if out.insert(name.into(), ver.into()).is_some() {
            return Err(format!("duplicate package {name}"));
        }
        if out.len() > MAX_PACKAGES {
            return Err("too many packages".into());
        }
    }
    if out.is_empty() {
        return Err("empty inventory".into());
    }
    Ok(out)
}
pub fn direct_names(text: &str) -> Result<BTreeSet<String>> {
    input_ok(text)?;
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let name = line.trim();
        if name.is_empty() || name.starts_with('#') {
            continue;
        }
        if !valid_name(name) || !out.insert(name.into()) {
            return Err(format!("invalid/duplicate direct package {name}"));
        }
        if out.len() > MAX_PACKAGES {
            return Err("too many direct packages".into());
        }
    }
    if out.is_empty() {
        return Err("empty direct list".into());
    }
    Ok(out)
}
#[derive(Debug, PartialEq, Eq)]
pub struct Audit {
    pub matched: Vec<String>,
    pub missing: Vec<String>,
    pub other: Vec<String>,
}
pub fn audit(inventory: &Inventory, direct: &BTreeSet<String>) -> Audit {
    Audit {
        matched: direct
            .iter()
            .filter(|p| inventory.contains_key(*p))
            .cloned()
            .collect(),
        missing: direct
            .iter()
            .filter(|p| !inventory.contains_key(*p))
            .cloned()
            .collect(),
        other: inventory
            .keys()
            .filter(|p| !direct.contains(*p))
            .cloned()
            .collect(),
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Ultra,
    Upstream,
    Arch,
    Unknown,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    pub name: String,
    pub version: String,
}
#[derive(Clone, Debug)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub origin: Origin,
    pub source: String,
    pub sha256: String,
    pub license: String,
    pub dependencies: Vec<Pin>,
    pub conflicts: BTreeSet<String>,
}
pub type Catalog = BTreeMap<String, Package>;
fn pin(s: &str) -> Result<Pin> {
    let (name, version) = s
        .split_once('=')
        .ok_or("dependency must be exact name=version")?;
    if !valid_name(name) || !valid_version(version) {
        return Err("invalid dependency pin".into());
    }
    Ok(Pin {
        name: name.into(),
        version: version.into(),
    })
}
fn list(s: &str) -> Result<Vec<&str>> {
    if s == "-" {
        return Ok(vec![]);
    }
    let parts: Vec<_> = s.split(',').collect();
    if parts.len() > MAX_EDGES
        || parts.iter().any(|p| p.is_empty())
        || parts.iter().collect::<BTreeSet<_>>().len() != parts.len()
    {
        return Err("invalid dependency/conflict list".into());
    }
    Ok(parts)
}
/// TSV v1: name, version, origin, source, SHA256, license, exact deps, conflicts.
/// '-' in source/hash/license is allowed only for unqualified inventory origin;
/// plans fail closed for Arch/unknown packages, never execute URLs or paths.
pub fn catalog(text: &str) -> Result<Catalog> {
    input_ok(text)?;
    let mut out = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<_> = line.split('\t').collect();
        if f.len() != 8 || !valid_name(f[0]) || !valid_version(f[1]) {
            return Err(format!("invalid catalog line {}", n + 1));
        }
        let origin = match f[2] {
            "ultra" => Origin::Ultra,
            "upstream" => Origin::Upstream,
            "arch" => Origin::Arch,
            "unknown" => Origin::Unknown,
            _ => return Err("invalid origin".into()),
        };
        if matches!(origin, Origin::Ultra | Origin::Upstream)
            && (!valid_sha(f[4])
                || f[5] == "-"
                || f[5].is_empty()
                || f[3].len() > 2048
                || f[3]
                    .bytes()
                    .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
                || !f[3].starts_with("https://")
                || f[3].len() <= 8)
        {
            return Err(format!("source/hash/license missing for {}", f[0]));
        }
        if f[5].len() > 128 || f[5].bytes().any(|b| b.is_ascii_control()) {
            return Err("invalid license".into());
        }
        let dependencies = list(f[6])?
            .into_iter()
            .map(pin)
            .collect::<Result<Vec<_>>>()?;
        if dependencies
            .iter()
            .map(|p| &p.name)
            .collect::<BTreeSet<_>>()
            .len()
            != dependencies.len()
        {
            return Err("duplicate dependency name".into());
        }
        let conflicts = list(f[7])?
            .into_iter()
            .map(|p| {
                if valid_name(p) {
                    Ok(p.to_string())
                } else {
                    Err("invalid conflict".into())
                }
            })
            .collect::<Result<BTreeSet<_>>>()?;
        let p = Package {
            name: f[0].into(),
            version: f[1].into(),
            origin,
            source: f[3].into(),
            sha256: f[4].to_ascii_lowercase(),
            license: f[5].into(),
            dependencies,
            conflicts,
        };
        if out.insert(p.name.clone(), p).is_some() {
            return Err("duplicate catalog name".into());
        }
        if out.len() > MAX_PACKAGES {
            return Err("catalog too large".into());
        }
    }
    if out.is_empty() {
        return Err("empty catalog".into());
    }
    Ok(out)
}

fn visit<'a>(
    name: &str,
    version: Option<&str>,
    cat: &'a Catalog,
    visiting: &mut BTreeSet<String>,
    done: &mut BTreeSet<String>,
    output: &mut Vec<&'a Package>,
    depth: usize,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err("dependency depth exceeded".into());
    }
    let p = cat
        .get(name)
        .ok_or_else(|| format!("missing dependency {name}"))?;
    if version.is_some_and(|v| v != p.version) {
        return Err(format!("version mismatch {name}"));
    }
    if !matches!(p.origin, Origin::Ultra | Origin::Upstream) {
        return Err(format!("unqualified source {name} (Arch/unknown)"));
    }
    if done.contains(name) {
        return Ok(());
    }
    if !visiting.insert(name.into()) {
        return Err(format!("dependency cycle at {name}"));
    }
    // Sort visits for deterministic output regardless of recipe ordering.
    let mut deps = p.dependencies.iter().collect::<Vec<_>>();
    deps.sort_by(|a, b| a.name.cmp(&b.name));
    for d in deps {
        visit(
            &d.name,
            Some(&d.version),
            cat,
            visiting,
            done,
            output,
            depth + 1,
        )?;
    }
    visiting.remove(name);
    done.insert(name.into());
    output.push(p);
    Ok(())
}
/// Pure dry-run; no package is installed and supplied hashes are metadata only.
pub fn plan<'a>(cat: &'a Catalog, roots: &[String]) -> Result<Vec<&'a Package>> {
    if roots.is_empty() || roots.len() > MAX_PACKAGES {
        return Err("invalid root count".into());
    }
    let mut roots = roots.to_vec();
    roots.sort();
    roots.dedup();
    let mut visiting = BTreeSet::new();
    let mut done = BTreeSet::new();
    let mut output = Vec::new();
    for root in roots {
        if !valid_name(&root) {
            return Err("invalid root name".into());
        }
        visit(&root, None, cat, &mut visiting, &mut done, &mut output, 0)?;
    }
    for p in &output {
        if let Some(c) = p.conflicts.iter().find(|c| done.contains(*c)) {
            return Err(format!("conflict {} / {c}", p.name));
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(n: &str, v: &str, origin: &str, deps: &str, conf: &str) -> String {
        format!(
            "{n}\t{v}\t{origin}\thttps://example.invalid/{n}\t{}\tMIT\t{deps}\t{conf}\n",
            "a".repeat(64)
        )
    }
    #[test]
    fn inventory_epoch_and_crlf() {
        let x = inventory("a 1:2.0-1\r\nb 2.0+git-3\r\n").unwrap();
        assert_eq!(x["a"], "1:2.0-1");
    }
    #[test]
    fn rejects_duplicate_inventory() {
        assert!(inventory("a 1\na 2").is_err());
    }
    #[test]
    fn rejects_traversal_and_extra_fields() {
        for s in ["../x 1", "a 1 2", "a 1/2", "-a 1", "a"] {
            assert!(inventory(s).is_err());
        }
    }
    #[test]
    fn input_bound() {
        assert!(inventory(&"x".repeat(MAX_INPUT + 1)).is_err());
    }
    #[test]
    fn compare_exact_inventory() {
        let a = audit(
            &inventory("a 2\nb 3").unwrap(),
            &direct_names("a\nc").unwrap(),
        );
        assert_eq!(a.matched, ["a"]);
        assert_eq!(a.missing, ["c"]);
        assert_eq!(a.other, ["b"]);
    }
    #[test]
    fn plan_topological() {
        let c = catalog(
            &(row("a", "1", "ultra", "b=2,c=1", "-")
                + &row("b", "2", "upstream", "c=1", "-")
                + &row("c", "1", "upstream", "-", "-")),
        )
        .unwrap();
        assert_eq!(
            plan(&c, &["a".into()])
                .unwrap()
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["c", "b", "a"]
        );
    }
    #[test]
    fn missing_and_wrong_version() {
        let c = catalog(&row("a", "1", "ultra", "b=2", "-")).unwrap();
        assert!(plan(&c, &["a".into()]).unwrap_err().contains("missing"));
        let c =
            catalog(&(row("a", "1", "ultra", "b=2", "-") + &row("b", "3", "upstream", "-", "-")))
                .unwrap();
        assert!(plan(&c, &["a".into()])
            .unwrap_err()
            .contains("version mismatch"));
    }
    #[test]
    fn cycle() {
        let c =
            catalog(&(row("a", "1", "ultra", "b=1", "-") + &row("b", "1", "ultra", "a=1", "-")))
                .unwrap();
        assert!(plan(&c, &["a".into()]).unwrap_err().contains("cycle"));
    }
    #[test]
    fn conflict() {
        let c = catalog(&(row("a", "1", "ultra", "b=1", "b") + &row("b", "1", "ultra", "-", "-")))
            .unwrap();
        assert!(plan(&c, &["a".into()]).unwrap_err().contains("conflict"));
    }
    #[test]
    fn denies_arch_and_unknown() {
        for o in ["arch", "unknown"] {
            let c = catalog(&(row("a", "1", "ultra", "b=1", "-") + &row("b", "1", o, "-", "-")))
                .unwrap();
            assert!(plan(&c, &["a".into()]).unwrap_err().contains("unqualified"));
        }
    }
    #[test]
    fn malformed_catalog() {
        assert!(catalog(&row("a", "1", "upstream", "b>=2", "-")).is_err());
        assert!(catalog(&row("a", "1", "upstream", "b=2,b=3", "-")).is_err());
        assert!(
            catalog(&row("a", "1", "upstream", "-", "-").replace(&"a".repeat(64), "bad")).is_err()
        );
    }
    #[test]
    fn exact_pin_is_checked_even_on_shared_dependency() {
        let c = catalog(
            &(row("a", "1", "ultra", "b=1,c=1", "-")
                + &row("b", "1", "upstream", "-", "-")
                + &row("c", "1", "upstream", "b=2", "-")),
        )
        .unwrap();
        assert!(plan(&c, &["a".into()])
            .unwrap_err()
            .contains("version mismatch"));
    }
    #[test]
    fn direct_duplicate_rejected() {
        assert!(direct_names("a\na").is_err());
    }
}

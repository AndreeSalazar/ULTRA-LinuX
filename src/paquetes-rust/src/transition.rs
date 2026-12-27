//! Transitional plans do not replace or resolve the Arch-owned baseline.
//! Exact ABI frontier pins are visible and never emitted as native candidates.
use crate::{
    valid_name, valid_version, Catalog, Inventory, Origin, Package, Result, MAX_DEPTH, MAX_INPUT,
    MAX_PACKAGES,
};
use std::collections::BTreeSet;

pub fn snapshot_inventory(text: &str) -> Result<Inventory> {
    if text.len() > MAX_INPUT {
        return Err("snapshot too large".into());
    }
    let mut out = Inventory::new();
    let mut expected = None;
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        if expected.is_some() {
            return Err("data after snapshot summary".into());
        }
        if line.starts_with("ULTRA_PKG_DB ") {
            let count = line
                .strip_prefix("ULTRA_PKG_DB packages=")
                .and_then(|x| x.split_ascii_whitespace().next())
                .and_then(|x| x.parse::<usize>().ok())
                .ok_or("invalid snapshot summary")?;
            expected = Some(count);
            continue;
        }
        let f: Vec<_> = line.split('\t').collect();
        match f.first().copied() {
            Some("PACKAGE") if f.len() == 8 => {
                if !valid_name(f[1])
                    || !valid_version(f[2])
                    || out.insert(f[1].into(), f[2].into()).is_some()
                    || out.len() > MAX_PACKAGES
                {
                    return Err("invalid or duplicate snapshot package".into());
                }
            }
            Some("LICENSE" | "OPTIONAL" | "PROVIDES" | "CONFLICTS" | "REPLACES")
                if f.len() == 3 =>
            {
                if !out.contains_key(f[1]) {
                    return Err("orphan snapshot record".into());
                }
            }
            Some("DEPENDS") if f.len() == 5 => {
                if !out.contains_key(f[1]) {
                    return Err("orphan snapshot dependency".into());
                }
            }
            _ => return Err("malformed snapshot record".into()),
        }
    }
    if out.is_empty() || expected != Some(out.len()) {
        return Err("incomplete snapshot".into());
    }
    Ok(out)
}
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    BorrowedExact,
    AddCandidate,
    ReplaceCandidate,
    SameVersionCandidate,
}
#[derive(Debug)]
pub struct Step<'a> {
    pub package: &'a Package,
    pub installed: Option<&'a str>,
    pub action: Action,
}
struct Planner<'a> {
    cat: &'a Catalog,
    base: &'a Inventory,
    visiting: BTreeSet<String>,
    done: BTreeSet<String>,
    steps: Vec<Step<'a>>,
}
impl<'a> Planner<'a> {
    fn visit(&mut self, name: &str, version: Option<&str>, root: bool, depth: usize) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err("dependency depth exceeded".into());
        }
        let p = self
            .cat
            .get(name)
            .ok_or_else(|| format!("missing dependency {name}"))?;
        if version.is_some_and(|v| v != p.version) {
            return Err(format!("version mismatch {name}"));
        }
        let installed = self.base.get(name).map(String::as_str);
        let action = match p.origin {
            Origin::Unknown => return Err(format!("unknown origin {name}")),
            Origin::Arch => {
                if root {
                    return Err(format!("Arch package cannot be a native root: {name}"));
                }
                if installed != Some(p.version.as_str()) {
                    return Err(format!(
                        "baseline pin mismatch {name} expected={} found={}",
                        p.version,
                        installed.unwrap_or("absent")
                    ));
                }
                Action::BorrowedExact
            }
            Origin::Ultra | Origin::Upstream => match installed {
                None => Action::AddCandidate,
                Some(v) if v == p.version => Action::SameVersionCandidate,
                Some(_) => Action::ReplaceCandidate,
            },
        };
        if self.done.contains(name) {
            return Ok(());
        }
        if !self.visiting.insert(name.into()) {
            return Err(format!("dependency cycle at {name}"));
        }
        let mut deps = p.dependencies.iter().collect::<Vec<_>>();
        deps.sort_by(|a, b| a.name.cmp(&b.name));
        for dep in deps {
            self.visit(&dep.name, Some(&dep.version), false, depth + 1)?
        }
        self.visiting.remove(name);
        self.done.insert(name.into());
        self.steps.push(Step {
            package: p,
            installed,
            action,
        });
        Ok(())
    }
}
/// Read-only, deterministic, exact-version plan. Borrowed catalog records may
/// have incomplete dependencies: this is a declared frontier, not an ABI proof.
pub fn plan_transition<'a>(
    cat: &'a Catalog,
    base: &'a Inventory,
    roots: &[String],
) -> Result<Vec<Step<'a>>> {
    if roots.is_empty() || roots.len() > MAX_PACKAGES {
        return Err("invalid root count".into());
    }
    let mut p = Planner {
        cat,
        base,
        visiting: BTreeSet::new(),
        done: BTreeSet::new(),
        steps: vec![],
    };
    let mut roots = roots.to_vec();
    roots.sort();
    roots.dedup();
    for root in roots {
        if !valid_name(&root) {
            return Err("invalid root".into());
        }
        p.visit(&root, None, true, 0)?;
    }
    for s in &p.steps {
        if let Some(c) = s
            .package
            .conflicts
            .iter()
            .find(|c| p.done.contains(*c) || base.contains_key(*c))
        {
            return Err(format!(
                "conflict with planned or installed package {} / {c}",
                s.package.name
            ));
        }
    }
    Ok(p.steps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{catalog, inventory, plan};
    fn row(n: &str, v: &str, o: &str, d: &str, c: &str) -> String {
        format!(
            "{n}\t{v}\t{o}\thttps://example.invalid/a\t{}\tMIT\t{d}\t{c}\n",
            "a".repeat(64)
        )
    }
    fn fixture() -> Catalog {
        catalog(&(row("app", "2", "upstream", "lib=1", "-") + &row("lib", "1", "arch", "-", "-")))
            .unwrap()
    }
    #[test]
    fn exact_frontier() {
        let c = fixture();
        let b = inventory("app 1\nlib 1").unwrap();
        let s = plan_transition(&c, &b, &["app".into()]).unwrap();
        assert_eq!(s[0].action, Action::BorrowedExact);
        assert_eq!(s[1].action, Action::ReplaceCandidate);
        assert!(plan(&c, &["app".into()]).is_err());
    }
    #[test]
    fn missing_and_mismatch() {
        let c = fixture();
        for x in ["app 1", "lib 2"] {
            assert!(plan_transition(&c, &inventory(x).unwrap(), &["app".into()])
                .unwrap_err()
                .contains("baseline pin mismatch"));
        }
    }
    #[test]
    fn cannot_promote_arch_root_even_if_visited() {
        let c = fixture();
        let b = inventory("lib 1").unwrap();
        assert!(plan_transition(&c, &b, &["app".into(), "lib".into()]).is_err());
    }
    #[test]
    fn unknown_conflict_cycle() {
        let b = inventory("lib 1\nold 9").unwrap();
        let c = catalog(
            &(row("app", "2", "upstream", "lib=1", "old") + &row("lib", "1", "arch", "-", "-")),
        )
        .unwrap();
        assert!(plan_transition(&c, &b, &["app".into()])
            .unwrap_err()
            .contains("conflict"));
        let c = catalog(
            &(row("app", "2", "upstream", "lib=1", "-") + &row("lib", "1", "unknown", "-", "-")),
        )
        .unwrap();
        assert!(plan_transition(&c, &b, &["app".into()])
            .unwrap_err()
            .contains("unknown"));
        let c = catalog(
            &(row("app", "2", "upstream", "lib=1", "-") + &row("lib", "1", "arch", "app=2", "-")),
        )
        .unwrap();
        assert!(plan_transition(&c, &b, &["app".into()])
            .unwrap_err()
            .contains("cycle"));
    }
    #[test]
    fn snapshot_validation() {
        let x = "PACKAGE\ta\t1\ta\tx86_64\t1\t10\thttps://a\nULTRA_PKG_DB packages=1 edges=0\n";
        assert_eq!(snapshot_inventory(x).unwrap()["a"], "1");
        for bad in [
            x.replace("packages=1", "packages=2"),
            x.replace("ULTRA_PKG_DB", "bad"),
            format!("{x}PACKAGE\tb\t1\tb\tx86_64\t1\t10\thttps://b\n"),
        ] {
            assert!(snapshot_inventory(&bad).is_err());
        }
    }
}

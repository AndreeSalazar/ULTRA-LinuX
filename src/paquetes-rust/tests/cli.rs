use std::{path::PathBuf, process::Command};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ultra-pkg"))
        .current_dir(repo())
        .args(args)
        .output()
        .unwrap()
}
#[test]
fn actual_historical_manifest_comparison() {
    let result = run(&[
        "auditar",
        "evidencias/main-integrado/2026-10-25/sistema-paquetes.txt",
        "src/paquetes-rust/direct-pc.txt",
    ]);
    assert!(result.status.success());
    let out = String::from_utf8(result.stdout).unwrap();
    assert!(out.starts_with("ULTRA_PKG_AUDIT total=562 direct=100 matched=86 missing=14 other=476"));
    assert_eq!(out.lines().count(), 577);
}
#[test]
fn actual_manifest_search() {
    let result = run(&[
        "buscar",
        "evidencias/main-integrado/2026-10-25/sistema-paquetes.txt",
        "vulkan",
    ]);
    assert!(result.status.success());
    assert!(String::from_utf8(result.stdout).unwrap().contains("vulkan"));
}
#[test]
fn plan_cli_is_deterministic_and_refuses_arch() {
    let p = "src/paquetes-rust/tests/fixtures/dry-run.tsv";
    let result = run(&["plan", p, "demo"]);
    assert!(result.status.success());
    let out = String::from_utf8(result.stdout).unwrap();
    assert!(out.starts_with("PLAN\tbase\t1\tUpstream"));
    assert!(out.contains("ULTRA_PKG_PLAN packages=2 mode=read_only hashes_not_verified"));
    let bad = run(&["plan", p, "legacy"]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(bad.stdout.is_empty());
    assert!(String::from_utf8(bad.stderr)
        .unwrap()
        .contains("unqualified source legacy"));
}

#[test]
fn actual_db_cli_preserves_provider_and_constraint_without_claiming_resolution() {
    let result = run(&["importar-db", "src/paquetes-rust/tests/fixtures/local-db"]);
    assert!(result.status.success(), "{:?}", result);
    let out = String::from_utf8(result.stdout).unwrap();
    assert!(out.contains("DEPENDS\tfoo\tapi>=5\tPROVIDER_NAME\tbar"));
    assert!(out.contains("packages=2 edges=1 provider_edges=1 unresolved_names=0"));
    assert!(out.contains("versions_not_resolved"));
}

#[test]
fn transition_real_snapshot_compression_family() {
    let cat = "src/paquetes-rust/recipes/catalogo-transicion.tsv";
    let snapshot = "evidencias/ultra-pkg-2026-12-26/inventario.tsv";
    let r = run(&["transicion", cat, snapshot, "make", "zstd", "bzip2"]);
    assert!(r.status.success(), "{:?}", r);
    let out = String::from_utf8(r.stdout).unwrap();
    assert!(out.contains("native=6 borrowed=4 baseline=582"));
    assert!(out.contains("TRANSITION\tADD_CANDIDATE\tmake\t-\t4.4.1-u1"));
    assert!(out.contains("TRANSITION\tBASE_ARCH_EXACT\tglibc\t"));
    let strict = run(&["plan", cat, "zstd"]);
    assert!(!strict.status.success() && strict.stdout.is_empty());
}

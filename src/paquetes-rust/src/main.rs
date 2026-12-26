#![forbid(unsafe_code)]
use std::{env, fs::File, io::Read};
use ultra_pkg::{audit, catalog, direct_names, inventory, plan, Result, MAX_INPUT};
fn read(path: &str) -> Result<String> {
    let file = File::open(path).map_err(|e| format!("{path}: {e}"))?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("not a regular file".into());
    }
    let mut buf = Vec::new();
    file.take((MAX_INPUT + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    if buf.len() > MAX_INPUT {
        return Err("input too large".into());
    }
    String::from_utf8(buf).map_err(|_| "invalid UTF-8".into())
}
fn run(args: &[String]) -> Result<()> {
    match args {
        [cmd,file] if cmd=="inventario" => {
            let map=inventory(&read(file)?)?;
            for (n,v) in &map {println!("{n}\t{v}");}
            println!("ULTRA_PKG_INVENTORY count={} scope=manifest_only",map.len());
        }
        [cmd,file,query] if cmd=="buscar" => {
            if query.is_empty() || query.len()>128 {return Err("invalid query".into());}
            let query=query.to_ascii_lowercase(); let map=inventory(&read(file)?)?;
            for (n,v) in map.iter().filter(|(n,_)|n.to_ascii_lowercase().contains(&query)){println!("{n}\t{v}");}
        }
        [cmd,file,direct] if cmd=="auditar" => {
            let map=inventory(&read(file)?)?; let names=direct_names(&read(direct)?)?;
            let a=audit(&map,&names);
            println!("ULTRA_PKG_AUDIT total={} direct={} matched={} missing={} other={} scope=manifest_comparison",map.len(),names.len(),a.matched.len(),a.missing.len(),a.other.len());
            for p in a.matched {println!("DIRECT_PRESENT\t{p}");}
            for p in a.missing {println!("DIRECT_ABSENT\t{p}");}
            for p in a.other {println!("OTHER_MANIFEST\t{p}");}
        }
        [cmd,file,roots @ ..] if cmd=="plan" => {
            let cat=catalog(&read(file)?)?;
            let order=plan(&cat,roots)?;
            for p in &order {println!("PLAN\t{}\t{}\t{:?}\t{}",p.name,p.version,p.origin,p.sha256);}
            println!("ULTRA_PKG_PLAN packages={} mode=read_only hashes_not_verified",order.len());
        }
        _ => return Err("uso: ultra-pkg inventario MANIFIESTO | buscar MANIFIESTO TEXTO | auditar MANIFIESTO DIRECTOS | plan CATALOGO NOMBRE...".into()),
    }
    Ok(())
}
fn main() {
    if let Err(e) = run(&env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("ULTRA_PKG_REJECT {e}");
        std::process::exit(2);
    }
}

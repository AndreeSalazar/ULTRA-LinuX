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
        [cmd] if cmd=="--version" || cmd=="version" => {
            println!("ULTRA PKG {} (experimental; no activation)",env!("CARGO_PKG_VERSION"));
        }
        [cmd] if cmd=="--help" => {
            println!("ULTRA PKG: inventario, buscar, auditar, importar-db, plan, transicion, verificar-fuente, verificar-paquete; laboratorio Linux: preparar, componer. No activa el sistema.");
        }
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
        [cmd,file,sha] if cmd=="verificar-fuente" => {
            let size=ultra_pkg::package::verify_source(std::path::Path::new(file),sha)?;
            println!("ULTRA_PKG_SOURCE_SHA256_PASS bytes={size}");
        }
        [cmd,file] if cmd=="verificar-paquete" => {
            let mut f=File::open(file).map_err(|e|e.to_string())?;
            if !f.metadata().map_err(|e|e.to_string())?.is_file(){return Err("not a regular package".into())}
            let m=ultra_pkg::package::verify(&mut f)?;
            println!("ULTRA_PKG_PACKAGE_PASS name={} version={} arch={} entries={} source_sha256={} scope=integrity_only_not_signature",m.name,m.version,m.architecture,m.entries.len(),m.source_hash);
        }

        #[cfg(unix)]
        [cmd,output,rest @ ..] if cmd=="componer" => {
            if rest.is_empty() || rest.len()%2!=0{return Err("componer necesita pares ARCHIVO SHA256".into())}
            let inputs=rest.as_chunks::<2>().0.iter().map(|p|(std::path::PathBuf::from(&p[0]),p[1].clone())).collect::<Vec<_>>();
            let manifests=ultra_pkg::package::compose(std::path::Path::new(output),&inputs)?;
            let entries:usize=manifests.iter().map(|m|m.entries.len()).sum();
            println!("ULTRA_PKG_COMPOSE_PASS packages={} entries={} scope=new_directory_only",manifests.len(),entries);
        }

        #[cfg(unix)]
        [cmd,file,output,sha] if cmd=="preparar" => {
            let m=ultra_pkg::package::stage(std::path::Path::new(file),std::path::Path::new(output),sha)?;
            println!("ULTRA_PKG_STAGE_PASS name={} version={} entries={} scope=new_directory_only",m.name,m.version,m.entries.len());
        }

        [cmd,dir] if cmd=="importar-db" => {
            use ultra_pkg::arch_db::{load_desc,name_candidates,requirement_name};
            let records=load_desc(std::path::Path::new(dir))?;
            let index=name_candidates(&records)?;
            let mut edges=0usize;
            let mut unresolved=0usize;
            let mut provided=0usize;
            let mut explicit=0usize;
            let mut dependency=0usize;
            let mut unspecified=0usize;
            for r in records.values(){
                match r.reason.as_str() {"0"=>explicit+=1,"1"=>dependency+=1,_=>unspecified+=1}
                println!("PACKAGE\t{}\t{}\t{}\t{}\t{}\t{}\t{}",r.name,r.version,r.base,r.architecture,r.reason,r.size.map(|s|s.to_string()).unwrap_or_default(),r.url);
                for (kind,items) in [("LICENSE",&r.licenses),("OPTIONAL",&r.optdepends),("PROVIDES",&r.provides),("CONFLICTS",&r.conflicts),("REPLACES",&r.replaces)] {
                    for item in items {println!("{kind}\t{}\t{item}",r.name);}
                }
                for raw in &r.depends{
                    edges+=1;
                    let name=requirement_name(raw)?;
                    let candidates=index.get(name);
                    let kind=if records.contains_key(name) {"NAME"} else if candidates.is_some(){provided+=1;"PROVIDER_NAME"} else {unresolved+=1;"UNRESOLVED_NAME"};
                    let targets=candidates.map(|c|c.iter().cloned().collect::<Vec<_>>().join(",")).unwrap_or_default();
                    println!("DEPENDS\t{}\t{raw}\t{kind}\t{targets}",r.name);
                }
            }
            println!("ULTRA_PKG_DB packages={} edges={edges} provider_edges={provided} unresolved_names={unresolved} explicit={explicit} dependency={dependency} unspecified={unspecified} scope=metadata_only versions_not_resolved",records.len());
        }

        [cmd,file,snapshot,roots @ ..] if cmd=="transicion" => {
            use ultra_pkg::transition::{plan_transition,snapshot_inventory,Action};
            use sha2::{Digest,Sha256};
            let raw=read(snapshot)?;
            let base=snapshot_inventory(&raw)?;
            let cat=catalog(&read(file)?)?;
            let steps=plan_transition(&cat,&base,roots)?;
            let mut borrowed=0;
            for s in &steps {
                let p=s.package;
                let action=match s.action {
                    Action::BorrowedExact=>{borrowed+=1;"BASE_ARCH_EXACT"}
                    Action::AddCandidate=>"ADD_CANDIDATE",
                    Action::ReplaceCandidate=>"REPLACE_CANDIDATE",
                    Action::SameVersionCandidate=>"SAME_VERSION_CANDIDATE",
                };
                println!("TRANSITION\t{action}\t{}\t{}\t{}\t{}",p.name,s.installed.unwrap_or("-"),p.version,p.sha256);
            }
            println!("ULTRA_PKG_TRANSITION native={} borrowed={borrowed} baseline={} snapshot_sha256={:x} scope=read_only_declared_frontier_not_abi",steps.len()-borrowed,base.len(),Sha256::digest(raw.as_bytes()));
        }
        [cmd,file,roots @ ..] if cmd=="plan" => {
            let cat=catalog(&read(file)?)?;
            let order=plan(&cat,roots)?;
            for p in &order {println!("PLAN\t{}\t{}\t{:?}\t{}",p.name,p.version,p.origin,p.sha256);}
            println!("ULTRA_PKG_PLAN packages={} mode=read_only hashes_not_verified",order.len());
        }
        _ => return Err("uso: ultra-pkg inventario MANIFIESTO | buscar MANIFIESTO TEXTO | auditar MANIFIESTO DIRECTOS | verificar-fuente ARCHIVO SHA256 | verificar-paquete ARCHIVO | preparar ARCHIVO NUEVO_DIR SHA256 (Linux) | componer NUEVO_DIR ARCHIVO SHA256... (Linux) | importar-db DESC_DIR | transicion CATALOGO SNAPSHOT_TSV NOMBRE... | plan CATALOGO NOMBRE...".into()),
    }
    Ok(())
}
fn main() {
    if let Err(e) = run(&env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("ULTRA_PKG_REJECT {e}");
        std::process::exit(2);
    }
}

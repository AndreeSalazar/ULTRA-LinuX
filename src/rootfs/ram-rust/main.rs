/*! ULTRA RAM — read-only, on-demand memory accounting, GPL-2.0-only.
 * No process arguments, private file contents, root requirement, or resident daemon.
 */
use std::{collections::BTreeMap,env,fs,io,path::Path};
fn parse_kib(text:&str)->BTreeMap<String,u64>{
    text.lines().filter_map(|line|{
        let(k,v)=line.split_once(':')?;let mut parts=v.split_whitespace();
        let n=parts.next()?.parse::<u64>().ok()?;
        if parts.next()!=Some("kB"){return None}Some((k.to_owned(),n))
    }).collect()
}
fn mib(k:u64)->f64{k as f64/1024.0}
#[derive(Default)]struct Group{pss:u64,count:u32}
#[derive(Default)]struct Totals{groups:BTreeMap<String,Group>,read:u32,unread:u32}
fn groups(proc:&Path)->io::Result<Totals>{
    let mut out=Totals::default();
    for e in fs::read_dir(proc)?.flatten(){
        let name=e.file_name();let Some(pid)=name.to_str().and_then(|n|n.parse::<u32>().ok())else{continue};
        if pid==std::process::id(){continue}
        let path=e.path();
        let pss=fs::read_to_string(path.join("smaps_rollup")).ok().and_then(|s|parse_kib(&s).get("Pss").copied());
        let comm=fs::read_to_string(path.join("comm")).ok();
        if let(Some(pss),Some(comm))=(pss,comm){
            let clean:String=comm.trim().chars().filter(|c|!c.is_control()).take(48).collect();
            let row=out.groups.entry(clean).or_default();row.pss=row.pss.saturating_add(pss);row.count+=1;out.read+=1;
        }else{out.unread+=1}
    }
    Ok(out)
}
fn report(limit:usize)->io::Result<()>{
    let m=parse_kib(&fs::read_to_string("/proc/meminfo")?);
    let val=|k:&str|m.get(k).copied().unwrap_or(0);
    let total=*m.get("MemTotal").ok_or_else(||io::Error::other("MemTotal ausente"))?;
    let avail=*m.get("MemAvailable").ok_or_else(||io::Error::other("MemAvailable ausente"))?;
    println!("ULTRA / RAM · diagnóstico Rust sin servicio residente\n");
    println!("RAM total       {:>9.1} MiB",mib(total));
    println!("Disponible      {:>9.1} MiB",mib(avail));
    println!("En uso (estim.) {:>9.1} MiB  (total - disponible)",mib(total.saturating_sub(avail)));
    println!("Libre sin caché {:>9.1} MiB",mib(val("MemFree")));
    println!("\nKernel y memoria recuperable  (no sumar estas categorías)");
    for(k,title)in[("Cached","Caché de archivos"),("Buffers","Buffers"),("SReclaimable","Slab recuperable"),("Slab","Slab total"),("AnonPages","Páginas anónimas"),("Shmem","Memoria compartida"),("KernelStack","Pilas kernel"),("PageTables","Tablas de páginas")]{
        if m.contains_key(k){println!("  {title:<22} {:>9.1} MiB",mib(val(k)));}
    }
    println!("\nSwap: {:.1} / {:.1} MiB usados",mib(val("SwapTotal").saturating_sub(val("SwapFree"))),mib(val("SwapTotal")));
    let a=groups(Path::new("/proc"))?;
    let mut rows:Vec<_>=a.groups.iter().collect();rows.sort_unstable_by(|x,y|y.1.pss.cmp(&x.1.pss).then_with(||x.0.cmp(y.0)));
    println!("\nPROCESOS · PSS proporcional (memoria compartida repartida)");
    println!("Leídos: {} · no legibles/finalizados: {}",a.read,a.unread);
    println!("{:<26} {:>8} {:>10}","Proceso","Cantidad","PSS MiB");
    for(name,g)in rows.iter().take(limit){println!("{:<26} {:>8} {:>10.1}",name,g.count,mib(g.pss));}
    println!("PSS accesible total: {:.1} MiB",mib(rows.iter().map(|(_,g)|g.pss).sum()));
    if a.unread>0{println!("Cobertura parcial por permisos o procesos que terminaron; no equivale al total del sistema.");}
    println!("PSS no es VRAM ni consumo del kernel. No se cambia ninguna configuración.");
    Ok(())
}
fn main(){
    let args:Vec<_>=env::args().skip(1).collect();
    let limit=match args.as_slice(){[]=>Some(15),[x]=>x.parse::<usize>().ok().filter(|n|(1..=50).contains(n)),_=>None};
    let Some(n)=limit else{eprintln!("Uso: ultra-ram [1..50]");std::process::exit(2)};
    if let Err(e)=report(n){eprintln!("ULTRA RAM: {e}");std::process::exit(1)}
}
#[cfg(test)]mod tests{use super::*;#[test]fn parses_only_kib(){let m=parse_kib("MemTotal: 1024 kB\nMemAvailable: 512 kB\nHugePages_Total: 0\nPss: 17 kB\n");assert_eq!(m["MemTotal"],1024);assert_eq!(m["Pss"],17);assert!(!m.contains_key("HugePages_Total"));}#[test]fn missing_values_are_not_invented(){assert!(parse_kib("invalid\nCached: no kB\n").is_empty());}#[test]fn proportional_units(){assert_eq!(mib(2048),2.0);}}
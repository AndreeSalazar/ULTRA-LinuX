/*! ULTRA Archivos: bounded filesystem engine. No daemon, no dependencies, no unsafe.
 * GPL-2.0-only — Eddi Salazar / ULTRA-LinuX.
 * Names travel as hex-encoded native bytes; no labels, paths or queries become shell commands.
 */
use std::{env,ffi::{OsStr,OsString},fs,io::{self,Write},path::{Path,PathBuf},process::Command,time::UNIX_EPOCH};
#[cfg(unix)] use std::os::unix::ffi::OsStrExt;
const PAGE_MAX:usize=500;
const ENTRY_MAX:usize=250_000;

fn raw(s:&OsStr)->Vec<u8>{
    #[cfg(unix)] { s.as_bytes().to_vec() }
    #[cfg(not(unix))] { s.to_string_lossy().as_bytes().to_vec() }
}
fn hex(s:&OsStr)->String{ use std::fmt::Write; let mut v=String::new(); for b in raw(s){let _=write!(v,"{b:02x}");} v }
fn err(s:&str)->io::Error{io::Error::new(io::ErrorKind::InvalidInput,s)}
fn absolute(p:&Path)->io::Result<PathBuf>{if p.is_absolute(){Ok(p.to_owned())}else{Ok(env::current_dir()?.join(p))}}
fn name_ok(n:&OsStr)->bool{
    let p=Path::new(n); let mut c=p.components();
    matches!(c.next(),Some(std::path::Component::Normal(_)))&&c.next().is_none()&&!raw(n).contains(&0)
}
fn present(p:&Path)->io::Result<bool>{match fs::symlink_metadata(p){Ok(_)=>Ok(true),Err(e) if e.kind()==io::ErrorKind::NotFound=>Ok(false),Err(e)=>Err(e)}}
#[derive(Debug)]struct Row{path:PathBuf,name:OsString,kind:u8,key:String}
fn scan(dir:&Path,query:&str,hidden:bool,offset:usize,limit:usize,out:&mut impl Write)->io::Result<()>{
    if limit==0||limit>PAGE_MAX{return Err(err("limite 1..500"))}
    let q=query.to_lowercase(); let mut rows=Vec::new();let mut omitted=0usize;
    let mut scanned=0usize; let mut capped=false;
    for ent in fs::read_dir(dir)?{
        scanned+=1;if scanned>ENTRY_MAX{capped=true;break}
        let e=match ent{Ok(e)=>e,Err(_)=>{omitted+=1;continue}};
        let name=e.file_name(); let bytes=raw(&name);
        if !hidden&&bytes.first()==Some(&b'.'){continue}
        let key=name.to_string_lossy().to_lowercase();
        if !q.is_empty()&&!key.contains(&q){continue}
        let ft=match e.file_type(){Ok(t)=>t,Err(_)=>{omitted+=1;continue}};
        let kind=if ft.is_dir(){0}else if ft.is_symlink(){2}else if ft.is_file(){1}else{3};
        rows.push(Row{path:e.path(),name,kind,key});
    }
    rows.sort_unstable_by(|a,b|(a.kind!=0,&a.key,&a.name).cmp(&(b.kind!=0,&b.key,&b.name)));
    writeln!(out,"ULTRA1\t{}\t{}\t{}",rows.len(),omitted,u8::from(capped))?;
    for r in rows.iter().skip(offset).take(limit){
        // Only the visible page gets metadata. Never traverses children or follows symlinks.
        let(meta_size,mtime)=fs::symlink_metadata(&r.path).ok().map(|m|(if r.kind==1{m.len()}else{0},m.modified().ok().and_then(|t|t.duration_since(UNIX_EPOCH).ok()).map(|d|d.as_secs()).unwrap_or(0))).unwrap_or((0,0));
        writeln!(out,"{}\t{}\t{}\t{}",r.kind,meta_size,mtime,hex(&r.name))?;
    }
    Ok(())
}
fn destination(src:&Path,parent:&Path)->io::Result<PathBuf>{
    let name=src.file_name().ok_or_else(||err("origen sin nombre"))?;
    if !name_ok(name){return Err(err("nombre inválido"))}
    Ok(parent.join(name))
}
fn checked_target(src:&Path,dst:&Path)->io::Result<()>{
    let meta=fs::symlink_metadata(src)?;
    if present(dst)?{return Err(io::Error::new(io::ErrorKind::AlreadyExists,"destino existe; no se sobrescribe"))}
    if meta.is_dir(){
        let source=fs::canonicalize(src)?;
        let parent=dst.parent().ok_or_else(||err("destino sin carpeta"))?;
        if fs::canonicalize(parent)?.starts_with(&source){return Err(err("no se puede copiar o mover dentro de sí misma"))}
    }
    Ok(())
}
fn run_checked(cmd:&str,args:&[&OsStr])->io::Result<()>{
    let o=Command::new(cmd).args(args).output()?;
    if o.status.success(){Ok(())}else{Err(io::Error::other(String::from_utf8_lossy(&o.stderr).trim().to_owned()))}
}
fn move_no_clobber(src:&Path,dst:&Path)->io::Result<()>{
    checked_target(src,dst)?;
    run_checked("/usr/bin/mv",&[OsStr::new("--no-clobber"),OsStr::new("--no-target-directory"),OsStr::new("--"),src.as_os_str(),dst.as_os_str()])?;
    if !present(dst)?||present(src)?{return Err(io::Error::other("movimiento no completado; el origen se conserva si hay conflicto"))}
    Ok(())
}
fn copy_stage(parent:&Path)->io::Result<PathBuf>{
    let seed=std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    for n in 0..128{
        let p=parent.join(format!(".ultra-copy-{}-{seed}-{n}",std::process::id()));
        let mut builder=fs::DirBuilder::new();
        #[cfg(unix)] {use std::os::unix::fs::DirBuilderExt;builder.mode(0o700);}
        match builder.create(&p){
            Ok(())=>return Ok(p),
            Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>continue,
            Err(e)=>return Err(e)
        }
    }
    Err(io::Error::other("no se pudo preparar la copia"))
}
fn transfer(src:&Path,dst:&Path,moving:bool)->io::Result<()>{
    if moving{return move_no_clobber(src,dst)}
    checked_target(src,dst)?;
    // Copy onto a private staging name on the destination filesystem.
    // GNU mv's no-clobber install never merges an existing destination.
    // No partial destination is exposed if cp fails.
    let parent=dst.parent().ok_or_else(||err("destino sin carpeta"))?;
    let stage=copy_stage(parent)?;
    let item=stage.join("item");
    let result=(||{
        run_checked("/usr/bin/cp",&[OsStr::new("--archive"),OsStr::new("--no-target-directory"),OsStr::new("--"),src.as_os_str(),item.as_os_str()])?;
        move_no_clobber(&item,dst)
    })();
    // The stage belongs to this invocation, not the user's destination.
    // Preserve a failed copy's source and never remove the destination.
    let cleanup=fs::remove_dir_all(&stage);
    match (result,cleanup){(Err(e),_)=>Err(e),(Ok(()),Err(e))=>Err(e),(Ok(()),Ok(()))=>Ok(())}
}
fn logic(a:&[OsString])->io::Result<()>{
    let op=a.first().and_then(|s|s.to_str()).ok_or_else(||err("operación ausente"))?;
    match(op,a.len()){
        ("lista",6)=>{
            let d=absolute(Path::new(&a[1]))?;
            let query=a[2].to_string_lossy();if query.len()>4096{return Err(err("consulta demasiado larga"))}
            let hidden=match a[3].to_str(){Some("0")=>false,Some("1")=>true,_=>return Err(err("ocultos inválido"))};
            let parse=|i:usize|a[i].to_str().and_then(|s|s.parse::<usize>().ok()).ok_or_else(||err("página inválida"));
            scan(&d,&query,hidden,parse(4)?,parse(5)?,&mut io::BufWriter::new(io::stdout().lock()))
        },
        ("mkdir",3)=>{if !name_ok(&a[2]){return Err(err("nombre inválido"))}fs::create_dir(absolute(Path::new(&a[1]))?.join(&a[2]))},
        ("renombrar",3)=>{if !name_ok(&a[2]){return Err(err("nombre inválido"))}let s=absolute(Path::new(&a[1]))?;let dst=s.parent().ok_or_else(||err("sin padre"))?.join(&a[2]);transfer(&s,&dst,true)},
        ("copiar"|"mover",3)=>{let s=absolute(Path::new(&a[1]))?;let d=absolute(Path::new(&a[2]))?;if !d.is_dir(){return Err(err("destino no es carpeta"))}transfer(&s,&destination(&s,&d)?,op=="mover")},
        ("papelera",2)=>{let s=absolute(Path::new(&a[1]))?;if s.parent().is_none(){return Err(err("no se puede enviar la raíz a la papelera"))}run_checked("/usr/bin/gio",&[OsStr::new("trash"),OsStr::new("--"),s.as_os_str()])},
        _=>Err(err("uso: lista DIR CONSULTA 0|1 OFFSET LIMIT; mkdir DIR NOMBRE; copiar|mover SRC DIR; renombrar SRC NOMBRE; papelera SRC"))
    }
}
fn main(){let a:Vec<_>=env::args_os().skip(1).collect();if let Err(e)=logic(&a){eprintln!("{e}");std::process::exit(1)}}
#[cfg(test)]mod tests{
    use super::*;
    fn fixture()->PathBuf{let p=env::temp_dir().join(format!("ultra-files-test-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));fs::create_dir(&p).unwrap();p}
    #[test] fn only_single_component(){assert!(name_ok(OsStr::new("archivo ñ.txt")));for n in ["","..",".","a/b","/raiz"]{assert!(!name_ok(OsStr::new(n)), "{n}")}}
    #[test] fn listing_is_bounded_and_filtered(){let p=fixture();fs::create_dir(p.join("Carpeta")).unwrap();fs::write(p.join("A.txt"),b"abc").unwrap();fs::write(p.join(".hidden"),b"h").unwrap();let mut out=Vec::new();scan(&p,"",false,0,1,&mut out).unwrap();let v=String::from_utf8(out).unwrap();assert!(v.starts_with("ULTRA1\t2\t0\t0\n0\t"));let mut out=Vec::new();scan(&p,"A.TXT",false,0,10,&mut out).unwrap();assert!(String::from_utf8(out).unwrap().contains("\t3\t"));assert!(scan(&p,"",true,0,501,&mut Vec::new()).is_err());fs::remove_dir_all(p).unwrap()}
    #[test] fn rejects_existing_destination(){let p=fixture();let s=p.join("source");let d=p.join("target");fs::write(&s,b"source").unwrap();fs::write(&d,b"keep").unwrap();assert!(checked_target(&s,&d).is_err());assert_eq!(fs::read(&d).unwrap(),b"keep");fs::remove_dir_all(p).unwrap()}
    #[test] fn rejects_descendant(){let p=fixture();let s=p.join("source");fs::create_dir(&s).unwrap();assert!(checked_target(&s,&s.join("nested")).is_err());fs::remove_dir_all(p).unwrap()}
    #[test] fn raw_names(){assert_eq!(hex(OsStr::new("a\tb\n")),"6109620a")}
    #[cfg(unix)]#[test]fn folder_copy_move_symlink_no_merge(){
        let p=fixture();let s=p.join("origen con espacios");let d=p.join("destino");let e=p.join("movida");
        fs::create_dir_all(s.join("nested")).unwrap();fs::write(s.join("nested/datos"),b"exacto").unwrap();
        std::os::unix::fs::symlink("nested/datos",s.join("link")).unwrap();
        transfer(&s,&d,false).unwrap();assert_eq!(fs::read(d.join("nested/datos")).unwrap(),b"exacto");
        assert!(fs::symlink_metadata(d.join("link")).unwrap().is_symlink());assert!(s.exists());
        assert!(transfer(&s,&d,false).is_err());assert!(transfer(&s,&d,true).is_err());
        assert!(transfer(&s,&s.join("nested/descendiente"),false).is_err());
        transfer(&d,&e,true).unwrap();assert!(!d.exists());assert!(e.join("nested/datos").is_file());
        assert!(!fs::read_dir(&p).unwrap().any(|x|x.unwrap().file_name().to_string_lossy().starts_with(".ultra-copy-")));
        fs::remove_dir_all(p).unwrap()
    }
    #[cfg(unix)]#[test]fn copy_move_and_rename(){let p=fixture();let s=p.join("source");let d=p.join("dest");let e=p.join("renamed");fs::write(&s,b"datos").unwrap();transfer(&s,&d,false).unwrap();assert_eq!(fs::read(&d).unwrap(),b"datos");assert!(transfer(&s,&d,false).is_err());transfer(&d,&e,true).unwrap();assert!(!d.exists());assert_eq!(fs::read(&e).unwrap(),b"datos");fs::remove_dir_all(p).unwrap()}
}
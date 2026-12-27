// SPDX-License-Identifier: GPL-2.0-only
//! Accessible, local help center. No raw terminal mode or additional dependencies.
use std::io::{self, IsTerminal, Write};
use std::process::{Command, Stdio};
const CATALOG: &str=include_str!("../desktop/atajos.tsv");
const SECTIONS: [&str;6]=["Inicio rápido","Ventanas y escritorios","Captura y portapapeles","Archivos y dispositivos","Juegos y diagnóstico","Apariencia y recuperación"];
#[derive(Clone,Debug)]
struct Entry<'a>{page:usize,kind:&'a str,key:&'a str,title:&'a str,detail:&'a str}
fn entries()->Vec<Entry<'static>> {
    CATALOG.lines().filter(|s| !s.is_empty()).map(|line|{
        let f:Vec<_>=line.split('\t').collect();
        assert_eq!(f.len(),5,"catalogo invalido");
        let page=f[0].parse::<usize>().unwrap();
        assert!((1..=SECTIONS.len()).contains(&page));
        Entry{page,kind:f[1],key:f[2],title:f[3],detail:f[4]}
    }).collect()
}
fn fold(s:&str)->String { s.to_lowercase().chars().map(|c|match c{
    'á'=>'a','é'=>'e','í'=>'i','ó'=>'o','ú'=>'u','ü'=>'u',_=>c}).collect() }
fn find<'a>(rows:&'a [Entry],q:&str)->Vec<&'a Entry<'a>>{
    let q=fold(q);rows.iter().filter(|e|fold(&format!("{} {} {} {}",e.key,e.title,e.detail,e.kind)).contains(&q)).collect()
}
fn width()->usize{
    Command::new("/usr/bin/stty").arg("size").stdin(Stdio::inherit()).stderr(Stdio::null()).output().ok()
        .and_then(|o|String::from_utf8(o.stdout).ok())
        .and_then(|s|s.split_whitespace().nth(1)?.parse::<usize>().ok()).unwrap_or(78).clamp(36,104)
}
fn wrap(text:&str,max:usize)->Vec<String>{
    let mut result=Vec::new(); let mut line=String::new();
    for word in text.split_whitespace(){
        if !line.is_empty()&&line.chars().count()+1+word.chars().count()>max{result.push(std::mem::take(&mut line));}
        if !line.is_empty(){line.push(' ');}
        line.push_str(word);
    }
    if !line.is_empty(){result.push(line);}result
}
const C:&str="\x1b[38;2;90;216;255m";const V:&str="\x1b[38;2;192;59;255m";const G:&str="\x1b[38;2;158;168;185m";const R:&str="\x1b[0m";
fn heading(page:&str,w:usize,color:bool){
    if color {println!("{C}  ULTRA  /  CENTRO DE AYUDA{R}");println!("{V}  {page}{R}");println!("{G}  {}{R}","─".repeat(w.saturating_sub(4)));}
    else{println!("ULTRA / CENTRO DE AYUDA\n{page}");}
}
fn print_entry(e:&Entry,w:usize,color:bool){
    let key=e.key;let label=format!("{}  {}",e.title,e.kind.to_uppercase());
    if w>=68{
        let n=29usize;let pad=" ".repeat(n.saturating_sub(key.chars().count()));
        if color{println!("  {C}{key}{R}{pad}{label}");}else{println!("  {key}{pad}{label}")}
        for line in wrap(e.detail,w-35){println!("  {}{G}{line}{R}"," ".repeat(n));}
    }else{
        if color{println!("  {C}{key}{R}  {V}{}{R}",e.kind);}else{println!("  {key} ({})",e.kind);}
        for line in wrap(&format!("{} · {}",e.title,e.detail),w-6){println!("    {line}");}
    }
}
pub fn text(){
    let rows=entries();
    heading("Referencias rápidas",78,false);
    for (i,name) in SECTIONS.iter().enumerate(){
        println!("\n{name}");
        for e in rows.iter().filter(|e|e.page==i+1){println!("  {} — {}: {}",e.key,e.title,e.detail);}
    }
}
// Only the terminal we own is adjusted. Save/restore its exact mode.
struct EchoGuard(Option<String>);
impl EchoGuard {
    fn enter()->Self {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal(){return Self(None)}
        let saved=Command::new("/usr/bin/stty").arg("-g").stdin(Stdio::inherit())
            .stderr(Stdio::null()).output().ok()
            .filter(|o|o.status.success()).and_then(|o|String::from_utf8(o.stdout).ok())
            .map(|s|s.trim().to_owned()).filter(|s|!s.is_empty());
        if saved.is_some(){
            let _=Command::new("/usr/bin/stty").args(["echo","icanon"]).stdin(Stdio::inherit())
                .stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
        Self(saved)
    }
}
impl Drop for EchoGuard {
    fn drop(&mut self){
        if let Some(saved)=&self.0 {
            let _=Command::new("/usr/bin/stty").arg(saved).stdin(Stdio::inherit())
                .stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
    }
}
pub fn ui()->io::Result<()>{

    if !io::stdout().is_terminal() || !io::stdin().is_terminal(){text();return Ok(())}
    let _echo=EchoGuard::enter();
    let rows=entries();let mut state=String::new();
    loop{
        let w=width();print!("\x1b[2J\x1b[H");
        if state.is_empty(){
            heading("01  /  Guía de escritorio",w,true);
            println!("  {G}Comienza con los atajos que ya conoces.{R}\n");
            for (i,name) in SECTIONS.iter().enumerate(){
                let n=rows.iter().filter(|e|e.page==i+1).count();
                println!("  {C}{:02}{R}  {:<29} {G}{n} accesos{R}",i+1,name);
            }
            println!("\n  {G}Super = tecla Windows. COMÚN = convenciones familiares.{R}");
        }else if let Ok(p)=state.parse::<usize>(){
            heading(SECTIONS[p-1],w,true);
            for e in rows.iter().filter(|e|e.page==p){print_entry(e,w,true);}
        }else{
            let q=state.trim_start_matches('/');
            heading(&format!("Buscar / {q}"),w,true);
            let matches=find(&rows,q);
            if matches.is_empty(){println!("  No hay coincidencias. Prueba otra palabra.");}
            for e in matches.into_iter().take(10){print_entry(e,w,true);}
        }
        print!("\n  {C}[1-6]{R} sección + Enter  {C}[/ texto]{R} buscar  {C}[0]{R} inicio  {C}[Q]{R} salir\n  {V}❯{R} ");
        io::stdout().flush()?;
        let mut input=String::new();if io::stdin().read_line(&mut input)?==0{break}
        let input=input.trim();
        if input.eq_ignore_ascii_case("q"){break}
        if input.is_empty()||input=="0"{state.clear();continue}
        if let Ok(p)=input.parse::<usize>(){if (1..=6).contains(&p){state=input.into();continue}}
        let q=input.trim_start_matches('/').trim();if !q.is_empty(){state=format!("/{}",q.chars().take(100).collect::<String>());}
    }
    Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn catalog_sections_and_search(){let a=entries();assert_eq!(SECTIONS.len(),6);assert!(a.len()>=40);assert!(find(&a,"diagnostico").iter().any(|e|e.title.contains("GTA")));assert!(find(&a,"PORTAPAPELES").len()>=2);}
    #[test]fn wrap_width(){assert_eq!(wrap("uno dos tres cuatro",8),vec!["uno dos","tres","cuatro"]);}
    #[test]fn common_keys_are_present(){let a=entries();for key in ["Super + I","Alt + F4","Ctrl + Shift + Esc","Ctrl + Alt + T","Super + Shift + S"]{assert!(a.iter().any(|e|e.key==key && e.kind=="Común"));}}
}

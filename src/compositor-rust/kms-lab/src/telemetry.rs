// SPDX-License-Identifier: GPL-2.0-only
//! Point-in-time kernel metrics. No helper daemon, GPU polling or process scans.
use std::{fs,time::{Instant,Duration}};
/// /proc/uptime is monotonic boot time, shared with the supervisor.
fn uptime_ms(text:&str)->Option<u64>{
    let (whole,frac)=text.split_whitespace().next()?.split_once('.')?;
    if frac.len()!=2{return None;}
    whole.parse::<u64>().ok()?.checked_mul(1000)?.checked_add(frac.parse::<u64>().ok()?.checked_mul(10)?)
}
pub fn startup_mark(stage:&str) {
    if let Some(start)=std::env::var("GRAFITO_BOOT_START_MS").ok().and_then(|v|v.parse::<u64>().ok()).filter(|n|*n>0){
        if let Some(elapsed)=fs::read_to_string("/proc/uptime").ok().and_then(|s|uptime_ms(&s)).and_then(|now|now.checked_sub(start)){
            println!("GRAFITO_STARTUP_STAGE stage={stage} elapsed_ms={elapsed} clock=boottime");
        }
    }
}
pub struct Sampler{
    next:Instant,
    next_pss:Instant,
    cpu:Option<(u64,u64)>,
    pub cpu_percent:Option<u8>,
    pub used_mib:Option<u32>,
    pub pss_kib:Option<u64>,
    pub appearance:Option<(bool,usize)>,
    pub sensitivity:u16,
}
fn cpu(text:&str)->Option<(u64,u64)>{
    let mut it=text.lines().next()?.split_whitespace();
    if it.next()? !="cpu"{return None;}
    let mut n=[0u64;8];for v in &mut n{*v=it.next()?.parse().ok()?;}
    Some((n.into_iter().sum(),n[3].checked_add(n[4])?))
}
fn kb(text:&str,key:&str)->Option<u64>{
    text.lines().find_map(|l|{
        let (k,v)=l.split_once(':')?;
        if k==key {v.split_whitespace().next()?.parse().ok()}else{None}
    })
}
impl Sampler{
    pub fn new()->Self{Self{next:Instant::now(),next_pss:Instant::now(),cpu:None,cpu_percent:None,used_mib:None,pss_kib:None,appearance:None,sensitivity:150}}
    pub fn poll(&mut self)->bool{
        if Instant::now()<self.next{return false;}
        self.next=Instant::now()+Duration::from_secs(2);
        let before=(self.cpu_percent,self.used_mib);
        if let Some((total,idle))=fs::read_to_string("/proc/stat").ok().and_then(|s|cpu(&s)){
            if let Some((a,b))=self.cpu{
                if total>a&&idle>=b&&idle-b<=total-a{
                    self.cpu_percent=Some(((total-a-(idle-b))*100/(total-a)).min(100) as u8);
                }
            }
            self.cpu=Some((total,idle));
        }else{self.cpu_percent=None;}
        self.used_mib=fs::read_to_string("/proc/meminfo").ok().and_then(|s|Some(kb(&s,"MemTotal")?.saturating_sub(kb(&s,"MemAvailable")?)/1024)).and_then(|x|x.try_into().ok());
        // smaps_rollup is considerably cheaper than summing every mapping;
        // sample compositor only, never pretend this includes other clients.
        if Instant::now()>=self.next_pss{self.next_pss=Instant::now()+Duration::from_secs(10);self.pss_kib=fs::read_to_string("/proc/self/smaps_rollup").ok().and_then(|s|kb(&s,"Pss"));}
        if let Some(home)=std::env::var_os("HOME"){
            let config=std::path::Path::new(&home).join(".config");
            let gain=config.join("grafito-pointer-sensitivity");
            if fs::symlink_metadata(&gain).is_ok_and(|m|m.is_file()&&m.len()<=16){
                if let Ok(s)=fs::read_to_string(gain){
                    if let Ok(v)=s.trim().parse::<u16>(){if (100..=200).contains(&v){self.sensitivity=v;}}
                }
            }
            let path=config.join("grafito-appearance");
            if fs::symlink_metadata(&path).is_ok_and(|m|m.is_file()&&m.len()<=128){
                if let Ok(text)=fs::read_to_string(path){
                    let mut glass=None;let mut accent=None;
                    for line in text.lines(){if let Some((k,v))=line.split_once('='){
                        match k{"glass"=>glass=match v{"0"=>Some(false),"1"=>Some(true),_=>None},"accent"=>accent=v.parse::<usize>().ok().filter(|n|*n<5),_=>{}}
                    }}
                    self.appearance=glass.zip(accent);
                }
            }
        }
        before!=(self.cpu_percent,self.used_mib)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn uptime_precision(){assert_eq!(uptime_ms("12.34 56.78"),Some(12340));assert_eq!(uptime_ms("bad"),None);assert_eq!(uptime_ms("1.2"),None);}
    #[test]fn parse_kernel_metrics(){
        assert_eq!(cpu("cpu 10 0 5 50 2 1 1 0 99 9\ncpu0 0"),Some((69,52)));
        assert_eq!(kb("MemTotal: 10240 kB\nMemAvailable: 5120 kB","MemAvailable"),Some(5120));
        assert!(cpu("cpu 0").is_none());
    }
}

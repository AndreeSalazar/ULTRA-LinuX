// SPDX-License-Identifier: GPL-2.0-only
//! Bounded Xcursor theme images and client cursors, rendered at physical size.
//! Keep the pointer separate from the cached desktop mesh.
use crate::desktop_scene::Vertex;
use grafito_wayland_lab::native::{CursorFrame, CursorIcon};
use std::{collections::HashMap,fs::OpenOptions,io::Read,os::unix::fs::OpenOptionsExt,path::{Path,PathBuf}};

const MAX_DIM:u32=128;
const MAX_XCURSOR_BYTES:usize=16*1024*1024;
const IMAGE_TYPE:u32=0xfffd0002;
#[derive(Clone,Debug)]
struct Image{w:u32,h:u32,hot:(i32,i32),scale:u32,argb:Vec<u32>}
pub struct Theme{
    roots:Vec<PathBuf>,
    names:Vec<String>,
    size:u32,
    images:HashMap<CursorIcon,Image>,
}
impl Theme{
    pub fn new()->Self{
        let valid=|s:&str| !s.is_empty()&&s.len()<=96&&s!="."&&s!=".."&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"_.-".contains(&b));
        let mut names=Vec::new();
        if let Ok(name)=std::env::var("XCURSOR_THEME"){if valid(&name){names.push(name);}}
        for n in ["ULTRA-Nucleo","BreezeX_Cursor","BreezeX","breeze_cursors","default","Adwaita"] {
            if !names.iter().any(|s|s==n){names.push(n.into());}
        }
        let mut roots=Vec::new();
        if let Some(home)=std::env::var_os("HOME"){
            roots.push(PathBuf::from(&home).join(".icons"));
            roots.push(PathBuf::from(home).join(".local/share/icons"));
        }
        if let Some(path)=std::env::var_os("XCURSOR_PATH"){
            roots.extend(std::env::split_paths(&path).filter(|p|p.is_absolute()).take(16));
        }
        if let Some(data_home)=std::env::var_os("XDG_DATA_HOME"){roots.push(PathBuf::from(data_home).join("icons"));}
        roots.push(PathBuf::from("/usr/local/share/icons"));
        roots.push(PathBuf::from("/usr/share/icons"));
        let size=std::env::var("XCURSOR_SIZE").ok().and_then(|v|v.parse::<u32>().ok()).filter(|n|(16..=48).contains(n)).unwrap_or(24);
        Self{roots,names,size,images:HashMap::new()}
    }
    fn named(&mut self,icon:CursorIcon)->&Image{
        self.images.entry(icon).or_insert_with(||{
            let names=std::iter::once(icon.name()).chain(icon.alt_names().iter().copied());
            for theme in &self.names{
                for root in &self.roots{
                    for name in names.clone(){
                        let path=root.join(theme).join("cursors").join(name);
                        if let Some(image)=load(&path,self.size){
                            eprintln!("GRAFITO_CURSOR_THEME theme={theme} shape={} pixels={}x{}",icon.name(),image.w,image.h);
                            return image;
                        }
                    }
                }
            }
            fallback(icon,self.size)
        })
    }
    pub fn append(&mut self,out:&mut Vec<Vertex>,frame:&CursorFrame,pos:(i32,i32),output:(u32,u32)){
        let start=out.len();
        match frame{
            CursorFrame::Hidden=>(),
            CursorFrame::Named(icon)=>append_image(out,self.named(*icon),pos,output),
            CursorFrame::Image{width,height,hotspot,scale,argb}=>{
                if checked(*width,*height,*scale,argb.len()){
                    append_pixels(out,*width,*height,*hotspot,*scale,argb,pos,output);
                }
            }
        }
        if out.len()-start>24_576 {
            out.truncate(start);append_image(out,&fallback(CursorIcon::Default,self.size),pos,output);
        }
    }
}
fn checked(w:u32,h:u32,scale:u32,count:usize)->bool{
    (1..=MAX_DIM).contains(&w)&&(1..=MAX_DIM).contains(&h)&&(1..=4).contains(&scale)&&count==w as usize*h as usize
}
fn get(b:&[u8],off:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(off..off.checked_add(4)?)?.try_into().ok()?))}
fn load(path:&Path,size:u32)->Option<Image>{
    let file=OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK|libc::O_CLOEXEC).open(path).ok()?;
    if !file.metadata().ok()?.is_file(){return None;}
    let mut bytes=Vec::new();file.take((MAX_XCURSOR_BYTES+1) as u64).read_to_end(&mut bytes).ok()?;
    if bytes.len()>MAX_XCURSOR_BYTES{return None;}
    parse(&bytes,size)
}
fn parse(b:&[u8],size:u32)->Option<Image>{
    if b.get(0..4)?!=b"Xcur"{return None;}
    let header=get(b,4)? as usize;
    let ntoc=get(b,12)? as usize;
    if !(16..=4096).contains(&header)||ntoc>4096||header.checked_add(ntoc.checked_mul(12)?)?>b.len(){return None;}
    let mut best:Option<(u32,usize,u32)>=None;
    for i in 0..ntoc{
        let toc=header+i*12;
        if get(b,toc)?!=IMAGE_TYPE{continue;}
        let nominal=get(b,toc+4)?;
        let off=get(b,toc+8)? as usize;
        let dist=nominal.abs_diff(size);
        if nominal==0||nominal>MAX_DIM||best.is_some_and(|(d,_,_)|dist>=d){continue;}
        if off<header+ntoc*12||off.checked_add(36)?>b.len(){continue;}
        if get(b,off+4)?!=IMAGE_TYPE||get(b,off+8)?!=nominal{continue;}
        best=Some((dist,off,nominal));
    }
    let(_,off,_)=best?;
    let chunk=get(b,off)? as usize;
    if !(36..=4096).contains(&chunk){return None;}
    let w=get(b,off+16)?;let h=get(b,off+20)?;
    let x=get(b,off+24)?;let y=get(b,off+28)?;
    if !(1..=MAX_DIM).contains(&w)||!(1..=MAX_DIM).contains(&h)||x>=w||y>=h{return None;}
    let start=off.checked_add(chunk)?;let end=start.checked_add(w as usize*h as usize*4)?;
    let argb=b.get(start..end)?.chunks_exact(4).map(|s|u32::from_le_bytes(s.try_into().unwrap())).collect();
    Some(Image{w,h,hot:(x as i32,y as i32),scale:1,argb})
}
fn fallback(icon:CursorIcon,size:u32)->Image{
    // Compact pixel grid with a dark 1px border; no resampling of desktop UI.
    // For unavailable themes preserve semantic text, resize and crosshair forms.
    let n=16usize;let mut mask=vec![false;n*24];
    let mut hot=(0,0);
    let mut set=|x:usize,y:usize|{if x<n&&y<24{mask[y*n+x]=true;}};
    match icon{
        CursorIcon::Pointer|CursorIcon::Grab|CursorIcon::Grabbing=>{
            hot=(6,2);
            for y in 2..16{set(6,y);set(7,y);}
            for y in 8..18{for x in 8..12{set(x,y);}}
            for y in 12..19{for x in 4..13{set(x,y);}}
            for y in 17..21{for x in 6..12{set(x,y);}}
        }
        CursorIcon::Text|CursorIcon::VerticalText=>{
            hot=(8,11);
            for y in 3..21{set(7,y);set(8,y);}
            for x in 4..12{set(x,3);set(x,20);}
        }
        CursorIcon::Move|CursorIcon::AllScroll|CursorIcon::Crosshair|CursorIcon::Cell=>{
            hot=(8,11);
            for y in 3..21{set(7,y);set(8,y);}
            for x in 1..15{set(x,10);set(x,11);}
        }
        CursorIcon::NResize|CursorIcon::SResize|CursorIcon::NsResize|CursorIcon::RowResize=>{
            hot=(8,11);
            for y in 4..20{set(7,y);set(8,y);}
            for i in 0..5{for x in 7-i..=8+i{set(x,3+i);set(x,20-i);}}
        }
        CursorIcon::EResize|CursorIcon::WResize|CursorIcon::EwResize|CursorIcon::ColResize=>{
            hot=(8,11);
            for x in 2..14{set(x,10);set(x,11);}
            for i in 0..4{for y in 10-i..=11+i{set(1+i,y);set(14-i,y);}}
        }
        CursorIcon::NeResize|CursorIcon::SwResize|CursorIcon::NeswResize|CursorIcon::NwResize|CursorIcon::SeResize|CursorIcon::NwseResize=>{
            hot=(8,11);
            let invert=matches!(icon,CursorIcon::NeResize|CursorIcon::SwResize|CursorIcon::NeswResize);
            for i in 1..15{let x=if invert{15-i}else{i};set(x,4+i);set(x,5+i);}
            for i in 0..5{let x=if invert{13-i}else{2+i};set(x,5);set(if invert{13}else{2},5+i);set(15-x,19);set(if invert{2}else{13},19-i);}
        }
        _=>{
            // Arrow with a visible angled shaft, rather than the old triangle.
            for y in 1..17{for x in 1..=(y.min(12)/2+1){set(x,y);}}
            for y in 8..14{for x in 1..=(y-1){set(x,y);}}
            for y in 13..22{let x=4+(y-13)/3;for j in 0..3{set(x+j,y);}}
        }
    }
    let w=((size*n as u32)/24).max(12);let h=size;
    let mut argb=Vec::with_capacity((w*h) as usize);
    for y in 0..h{for x in 0..w{
        let sy=(y*24/h) as usize;let sx=(x*n as u32/w) as usize;
        let inside=mask[sy*n+sx];
        let border=!inside&&(sy.saturating_sub(1)..=(sy+1).min(23)).any(|yy|(sx.saturating_sub(1)..=(sx+1).min(n-1)).any(|xx|mask[yy*n+xx]));
        argb.push(if inside{0xfff5f8fc}else if border{0xff10141c}else{0});
    }}
    Image{w,h,hot:((hot.0*w as i32)/n as i32,(hot.1*h as i32)/24),scale:1,argb}
}
fn append_image(out:&mut Vec<Vertex>,img:&Image,pos:(i32,i32),output:(u32,u32)){
    append_pixels(out,img.w,img.h,img.hot,img.scale,&img.argb,pos,output);
}
fn append_pixels(out:&mut Vec<Vertex>,w:u32,h:u32,hot:(i32,i32),scale:u32,argb:&[u32],pos:(i32,i32),output:(u32,u32)){
    if !checked(w,h,scale,argb.len())||output.0==0||output.1==0{return;}
    let scale=scale as f32;let origin=(pos.0 as f32-hot.0 as f32,pos.1 as f32-hot.1 as f32);
    for y in 0..h{
        let mut x=0;
        while x<w{
            let pixel=argb[(y*w+x) as usize];let mut end=x+1;
            while end<w&&argb[(y*w+end) as usize]==pixel{end+=1;}
            let a=((pixel>>24)&255) as f32;
            if a>0.0{
                // Xcursor/wl_shm ARGB uses premultiplied alpha, this pipeline
                // uses SRC_ALPHA, so convert back to straight RGB first.
                let color=[(((pixel>>16)&255)as f32/a).min(1.),(((pixel>>8)&255)as f32/a).min(1.),((pixel&255)as f32/a).min(1.),a/255.];
                let l=(origin.0+x as f32/scale)*2./output.0 as f32-1.;
                let r=(origin.0+end as f32/scale)*2./output.0 as f32-1.;
                let t=(origin.1+y as f32/scale)*2./output.1 as f32-1.;
                let b=(origin.1+(y+1) as f32/scale)*2./output.1 as f32-1.;
                for pos in [[l,t],[r,t],[r,b],[l,t],[r,b],[l,b]] {out.push(Vertex{pos,color,uv:[u16::MAX;2]});}
            }
            x=end;
        }
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn xcursor_decode_checked_bounds_and_hotspot(){
        let mut bytes=b"Xcur".to_vec();
        for v in [16u32,0x10000,1,IMAGE_TYPE,24,28,36,IMAGE_TYPE,24,1,2,1,1,0,0,0xffaabbcc,0x80402010]{bytes.extend(v.to_le_bytes());}
        let p=parse(&bytes,24).expect("valid example");assert_eq!((p.w,p.h,p.hot),(2,1,(1,0)));assert_eq!(p.argb,[0xffaabbcc,0x80402010]);
        bytes.pop();assert!(parse(&bytes,24).is_none());
    }
    #[test]fn native_pixel_geometry_ignores_desktop_ui_scale(){
        let mut vertices=Vec::new();append_pixels(&mut vertices,2,1,(1,0),1,&[0x80402010,0x80402010],(500,300),(1920,1080));
        assert_eq!(vertices.len(),6);assert!((vertices[0].pos[0]+1.-499.*2./1920.).abs()<0.00001);
        assert!((vertices[1].pos[0]-vertices[0].pos[0]-4./1920.).abs()<0.00001);
        assert_eq!(vertices[0].color,[0.5,0.25,0.125,128./255.]);
    }
    #[test]fn fallback_and_hidden(){
        let p=fallback(CursorIcon::Default,24);assert_eq!(p.h,24);assert!(p.argb.contains(&0xff10141c));assert!(p.argb.contains(&0xfff5f8fc));
        let mut t=Theme::new();let mut out=Vec::new();t.append(&mut out,&CursorFrame::Hidden,(0,0),(1920,1080));assert!(out.is_empty());
    }
}

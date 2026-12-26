// SPDX-License-Identifier: GPL-2.0-only
//! One bounded, opaque static image in device-local Vulkan memory.
use crate::{client_overlay::Overlay,Res};
use ash::vk;
use std::{io::Read,os::unix::fs::OpenOptionsExt,path::Path};
pub const WIDTH:u32=1920;
pub const HEIGHT:u32=1080;
const BYTES:usize=WIDTH as usize*HEIGHT as usize*4;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Choice{Lumen,Marea,Custom,Prisma}
fn choice(s:&str)->Choice{
    match s.trim(){"marea"=>Choice::Marea,"custom"=>Choice::Custom,"prisma"=>Choice::Prisma,_=>Choice::Lumen}
}
fn small(path:&Path,max:usize)->Res<Vec<u8>>{
    let file=std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(path)?;
    let meta=file.metadata()?;
    if !meta.is_file()||meta.len()>max as u64{return Err("invalid bounded wallpaper file".into());}
    let mut data=Vec::with_capacity(meta.len() as usize);
    file.take(max as u64+1).read_to_end(&mut data)?;
    if data.len()>max{return Err("wallpaper file exceeded bound".into());}
    Ok(data)
}
fn opaque(data:&[u8])->bool{data.len()==BYTES&&data.chunks_exact(4).all(|p|p[3]==255)}
pub fn fit(w:u32,h:u32)->(u32,u32,u32,u32){
    if w==0||h==0{return (0,0,0,0);}
    let (fw,fh)=if u64::from(w)*u64::from(HEIGHT)<=u64::from(h)*u64::from(WIDTH){
        (w,((u64::from(w)*u64::from(HEIGHT)/u64::from(WIDTH)) as u32).max(1))
    }else{(((u64::from(h)*u64::from(WIDTH)/u64::from(HEIGHT)) as u32).max(1),h)};
    ((w-fw)/2,(h-fh)/2,fw,fh)
}
pub struct Wallpaper{
    image:Overlay,
    pending:Option<Vec<u8>>,
    rect:(u32,u32,u32,u32),
}
impl Wallpaper{
    pub unsafe fn load(dev:&ash::Device,mem:&vk::PhysicalDeviceMemoryProperties,pass:vk::RenderPass,w:u32,h:u32)->Res<Option<Self>>{
        let pref=std::env::var_os("HOME").map(|p|std::path::PathBuf::from(p).join(".config/grafito-wallpaper"));
        let mode=pref.as_deref().and_then(|p|small(p,32).ok()).and_then(|b|String::from_utf8(b).ok()).map_or(Choice::Lumen,|s|choice(&s));
        let path=match mode{
            Choice::Lumen=>std::env::var_os("GRAFITO_WALLPAPER_LUMEN").map(std::path::PathBuf::from),
            Choice::Marea=>std::env::var_os("GRAFITO_WALLPAPER_MAREA").map(std::path::PathBuf::from),
            Choice::Custom=>std::env::var_os("HOME").map(|p|std::path::PathBuf::from(p).join(".config/grafito-wallpaper-custom.rgba")),
            Choice::Prisma=>return Ok(None),
        };
        let Some(path)=path else{return Ok(None)};
        let pixels=small(&path,BYTES)?;
        if !opaque(&pixels){return Err("wallpaper RGBA length or alpha invalid".into());}
        let image=Overlay::new_with_atlas(dev,mem,pass,w,h,WIDTH,HEIGHT)?;
        println!("GRAFITO_WALLPAPER_READY mode={mode:?} native_asset=1920x1080 bytes={BYTES}");
        Ok(Some(Self{image,pending:Some(pixels),rect:fit(w,h)}))
    }
    pub unsafe fn upload(&mut self,cmd:vk::CommandBuffer)->Res<()>{
        if let Some(p)=self.pending.as_deref(){self.image.upload(cmd,p,1)?;}
        Ok(())
    }
    pub unsafe fn record(&self,cmd:vk::CommandBuffer){
        let (x,y,w,h)=self.rect;self.image.record_rect(cmd,x,y,w,h);
    }
    pub unsafe fn finish_upload(&mut self){
        if self.pending.take().is_some(){
            self.image.release_static_staging();
            println!("GRAFITO_WALLPAPER_UPLOAD_PASS uploads=1 staging_released=true cpu_pixels_released=true bytes={BYTES}");
        }
    }
    #[cfg(test)]
    pub unsafe fn fixture(dev:&ash::Device,mem:&vk::PhysicalDeviceMemoryProperties,pass:vk::RenderPass,w:u32,h:u32)->Res<Self>{
        let mut pixels=vec![0u8;BYTES];
        for p in pixels.chunks_exact_mut(4){p.copy_from_slice(&[31,61,101,255]);}
        Ok(Self{image:Overlay::new_with_atlas(dev,mem,pass,w,h,WIDTH,HEIGHT)?,pending:Some(pixels),rect:fit(w,h)})
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn aspect_and_choice(){assert_eq!(fit(1920,1080),(0,0,1920,1080));assert_eq!(fit(1280,800),(0,40,1280,720));assert_eq!(fit(2560,1080),(320,0,1920,1080));assert_eq!(choice("marea
"),Choice::Marea);assert_eq!(choice("../evil"),Choice::Lumen);assert_eq!(choice("prisma"),Choice::Prisma);assert_eq!(choice("custom"),Choice::Custom);assert!(!opaque(&[255;4]));}
}

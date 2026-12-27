// SPDX-License-Identifier: GPL-2.0-only
//! Physical layout shared by compositor rendering and hit testing. No allocation.
use crate::Rect;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Button { Minimize, Maximize, Close }
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Hit { Move, Minimize, Maximize, Close, Border }
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Frame { pub outer:Rect,pub titlebar:Rect,pub body:Rect,pub buttons:[Rect;3],pub border:u32 }
impl Frame{
    pub fn new(outer:Rect)->Option<Self>{
        // One physical-pixel edge, 36px header. Minimum width protects text and controls.
        if outer.width()<128||outer.height()<75{return None;}
        let b=2;let h=36;
        let titlebar=Rect::new(outer.x()+b,outer.y()+b,outer.width()-2*b,h).ok()?;
        let body=Rect::new(outer.x()+b,outer.y()+b+h,outer.width()-2*b,outer.height()-h-2*b).ok()?;
        let x=titlebar.x()+4;
        let y=titlebar.y()+3;
        // Logical order stays minimize, maximize, close. The rendered lights
        // and the pointer dispatcher both use these same physical rectangles.
        let buttons=[Rect::new(x+28,y,26,30).ok()?,Rect::new(x+56,y,26,30).ok()?,Rect::new(x,y,26,30).ok()?];
        Some(Self{outer,titlebar,body,buttons,border:b})
    }
    pub fn hit(self,x:i32,y:i32)->Option<Hit>{
        let (x,y)=(u32::try_from(x).ok()?,u32::try_from(y).ok()?);
        let point=Rect::new(x,y,1,1).ok()?;
        if !self.outer.contains(point)||self.body.contains(point){return None;}
        for (r,hit) in self.buttons.into_iter().zip([Hit::Minimize,Hit::Maximize,Hit::Close]){
            if r.contains(point){return Some(hit);}
        }
        if self.titlebar.contains(point){Some(Hit::Move)}else{Some(Hit::Border)}
    }
}
/// Subtract one occluding rectangle from a visible region without overlap.
pub fn subtract(r:Rect,cover:Rect)->[Option<Rect>;4]{
    if !r.overlaps(cover){return [Some(r),None,None,None];}
    let x=r.x().max(cover.x());let y=r.y().max(cover.y());
    let x2=(r.x()+r.width()).min(cover.x()+cover.width());let y2=(r.y()+r.height()).min(cover.y()+cover.height());
    [Rect::new(r.x(),r.y(),r.width(),y-r.y()).ok(),
     Rect::new(r.x(),y2,r.width(),r.y()+r.height()-y2).ok(),
     Rect::new(r.x(),y,x-r.x(),y2-y).ok(),
     Rect::new(x2,y,r.x()+r.width()-x2,y2-y).ok()]
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn body_and_buttons_share_exact_geometry(){
        let frame=Frame::new(Rect::new(25,40,700,500).unwrap()).unwrap();
        assert_eq!(frame.body,Rect::new(27,78,696,460).unwrap());
        for (i,hit) in [Hit::Minimize,Hit::Maximize,Hit::Close].into_iter().enumerate(){
            let b=frame.buttons[i];assert_eq!(frame.hit((b.x()+16) as i32,(b.y()+15) as i32),Some(hit));
        }
        assert_eq!(frame.hit(35,50),Some(Hit::Close));
        assert_eq!(frame.hit(135,50),Some(Hit::Move));
        let small=Frame::new(Rect::new(0,0,128,75).unwrap()).unwrap();
        for b in small.buttons{assert!(small.titlebar.contains(b));}
        assert_eq!(small.hit(106,16),Some(Hit::Move));assert_eq!(frame.hit(35,100),None);
        assert!(Frame::new(Rect::new(0,0,100,100).unwrap()).is_none());
    }
    #[test]fn subtract_has_exact_area(){
        let r=Rect::new(10,10,100,100).unwrap();let c=Rect::new(35,45,40,30).unwrap();
        let parts=subtract(r,c);let area:u32=parts.iter().flatten().map(|r|r.width()*r.height()).sum();
        assert_eq!(area,8800);assert!(parts.iter().flatten().all(|x|!x.overlaps(c)&&r.contains(*x)));
    }
}

// SPDX-License-Identifier: GPL-2.0-only
//! Relative pointer protocol and constrained motion. No host pointer warping.
use super::*;
use smithay::{
    input::pointer::{PointerHandle,RelativeMotionEvent},
    wayland::{
        pointer_constraints::{PointerConstraint,PointerConstraintsHandler,with_pointer_constraint},
        seat::WaylandFocus,
    },
};

fn root_surface(surface:&WlSurface)->WlSurface{
    // A child wl_subsurface may own a constraint; its toplevel must own focus.
    let mut root=surface.clone();
    // Wayland forbids subsurface cycles; bound traversal regardless.
    for _ in 0..64 { match get_parent(&root){Some(parent)=>root=parent,None=>break} }
    root
}

impl State{
    fn focused_pointer_surface(&self,surface:&WlSurface)->bool{
        self.seat.get_keyboard().and_then(|k|k.current_focus())
            .and_then(|focus|focus.wl_surface().map(|s|s.into_owned()))
            .is_some_and(|focus|root_surface(&focus)==root_surface(surface))
    }
    fn activate_constraint(&mut self,pointer:&PointerHandle<Self>,surface:&WlSurface,
                           origin:Point<f64,Logical>,pos:Point<f64,Logical>){
        if pointer.current_focus().as_ref()!=Some(surface)||!self.focused_pointer_surface(surface)||
            self.drag.is_some()||self.client_drag {return;}
        let activated=with_pointer_constraint(surface,pointer,|constraint|{
            let Some(c)=constraint else{return false;};
            if !c.is_active()&&c.region().is_none_or(|r|r.contains((pos-origin).to_i32_round())){
                c.activate();true
            }else{false}
        });
        if activated {
            self.policy.invalidate_output();
            eprintln!("GRAFITO_POINTER_CONSTRAINT_ACTIVE");
        }
    }
    pub(super) fn release_unfocused_constraint(&mut self,focus:Option<&KeyboardFocus>){
        let Some(pointer)=self.seat.get_pointer()else{return;};
        let Some(surface)=pointer.current_focus()else{return;};
        if focus.and_then(|k|k.wl_surface()).is_some_and(|s|root_surface(&s)==root_surface(&surface)){return;}
        let released=with_pointer_constraint(&surface,&pointer,|constraint|{
            if let Some(c)=constraint{if c.is_active(){c.deactivate();return true;}}
            false
        });
        if released{self.policy.invalidate_output();eprintln!("GRAFITO_POINTER_CONSTRAINT_RELEASED");}
    }
    /// A layout change can hide a captured client without a keyboard enter/leave.
    pub(super) fn release_hidden_constraint(&mut self){
        let Some(pointer)=self.seat.get_pointer()else{return;};
        let Some(surface)=pointer.current_focus()else{return;};
        let (x,y)=self.input.position();
        let pos:Point<f64,Logical>=(f64::from(x),f64::from(y)).into();
        if self.surface_under(pos).as_ref().is_none_or(|(under,_)|under!=&surface){
            self.release_unfocused_constraint(None);
        }
    }
    /// (constrained, locked), derived from the current focused surface.
    pub(super) fn pointer_capture(&self)->(bool,bool){
        let Some(pointer)=self.seat.get_pointer()else{return (false,false);};
        let Some(surface)=pointer.current_focus()else{return (false,false);};
        with_pointer_constraint(&surface,&pointer,|constraint|{
            if let Some(c)=constraint.filter(|c|c.is_active()){
                (true,matches!(&*c,PointerConstraint::Locked(_)))
            }else{(false,false)}
        })
    }
    /// Send raw and gain-adjusted movement from the same physical SYN_REPORT.
    /// Relative events never depend on the clamped desktop coordinate.
    pub(super) fn route_relative(&mut self,raw:(i32,i32),delta:(i32,i32),gain:u16,time:u32)->bool{
        let (x,y)=self.input.position();
        let old:Point<f64,Logical>=(f64::from(x),f64::from(y)).into();
        let next_x=(i64::from(x)+i64::from(delta.0)).clamp(0,i64::from(self.output_size.0-1)) as i32;
        let next_y=(i64::from(y)+i64::from(delta.1)).clamp(0,i64::from(self.output_size.1-1)) as i32;
        let next:Point<f64,Logical>=(f64::from(next_x),f64::from(next_y)).into();
        if raw==(0,0){return true;}
        if self.drag.is_some(){
            return self.route_input(InputEvent::Move{x:next_x,y:next_y},time);
        }
        let Some(pointer)=self.seat.get_pointer()else{return false;};
        let under=self.surface_under(old);
        // Release a stale constraint if its surface lost focus/visibility.
        if let Some(surface)=pointer.current_focus(){
            if under.as_ref().is_none_or(|(s,_)|s!=&surface)||!self.focused_pointer_surface(&surface){
                let changed=with_pointer_constraint(&surface,&pointer,|c|{
                    if let Some(c)=c{if c.is_active(){c.deactivate();return true;}}
                    false
                });
                if changed{self.policy.invalidate_output();}
            }
        }
        let mut locked=false;
        let mut confined=false;
        let mut region=None;
        if let Some((surface,origin))=&under{
            self.activate_constraint(&pointer,surface,*origin,old);
            with_pointer_constraint(surface,&pointer,|c|{
                if let Some(c)=c.filter(|c|c.is_active()){
                    match &*c{
                        PointerConstraint::Locked(_)=>locked=true,
                        PointerConstraint::Confined(_)=>{confined=true;region=c.region().cloned();}
                    }
                }
            });
        }
        // Wayland sends this only to relative-pointer objects of the focused
        // client; XWayland uses the same protocol for its raw XInput events.
        pointer.relative_motion(self,under.clone(),&RelativeMotionEvent{
            delta:(f64::from(raw.0)*f64::from(gain)/100.0,
                   f64::from(raw.1)*f64::from(gain)/100.0).into(),
            delta_unaccel:(f64::from(raw.0),f64::from(raw.1)).into(),
            utime:(mono_ns()/1000) as u64,
        });
        if locked {
            pointer.frame(self);
            return true; // no absolute motion, no position or focus drift
        }
        if confined {
            let allowed=under.as_ref().is_some_and(|(surface,origin)|{
                self.surface_under(next).as_ref().is_some_and(|(s,_)|s==surface)&&
                region.as_ref().is_none_or(|r|r.contains((next-*origin).to_i32_round()))
            });
            if !allowed{pointer.frame(self);return true;}
        }
        let result=self.route_input(InputEvent::Move{x:next_x,y:next_y},time);
        if let Some((surface,origin))=self.surface_under(next){
            self.activate_constraint(&pointer,&surface,origin,next);
        }
        result
    }
}
impl PointerConstraintsHandler for State{
    fn new_constraint(&mut self,surface:&WlSurface,pointer:&PointerHandle<Self>){
        let (x,y)=self.input.position();
        let pos:Point<f64,Logical>=(f64::from(x),f64::from(y)).into();
        if let Some((under,origin))=self.surface_under(pos){
            if &under==surface{self.activate_constraint(pointer,surface,origin,pos);}
        }
    }
    fn cursor_position_hint(&mut self,_:&WlSurface,_:&PointerHandle<Self>,_:Point<f64,Logical>){
        // Hints are advisory; not an input or permission to synthesize a warp.
    }
}
smithay::delegate_pointer_constraints!(State);
smithay::delegate_relative_pointer!(State);

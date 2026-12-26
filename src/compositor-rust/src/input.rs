// SPDX-License-Identifier: GPL-2.0-only
//! Device-independent input events; no Wayland, evdev or OS dependencies.
//! Codes follow the lab's portable numerical event contract, not an ABI promise.
use crate::{Desktop, LayoutBuffer, Placement, Rect, WindowId};

pub const KEY_MAX: u16 = 767;
pub const BUTTON_FIRST: u16 = 0x110;
pub const BUTTON_LAST: u16 = 0x117;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputEvent {
    Move { x: i32, y: i32 },
    Button { code: u16, pressed: bool },
    Key { code: u16, pressed: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Routed {
    pub event: InputEvent,
    pub pointer: (i32, i32),
    pub target: Option<WindowId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputError {
    OutOfRange,
    DuplicateTransition,
    Output,
}

pub struct InputRouter {
    pointer: (i32, i32),
    keys: [bool; KEY_MAX as usize + 1],
    buttons: [bool; (BUTTON_LAST - BUTTON_FIRST + 1) as usize],
}

impl Default for InputRouter {
    fn default() -> Self {
        Self {
            pointer: (0, 0),
            keys: [false; KEY_MAX as usize + 1],
            buttons: [false; (BUTTON_LAST - BUTTON_FIRST + 1) as usize],
        }
    }
}

impl InputRouter {
    pub fn position(&self)->(i32,i32){self.pointer}
    /// Plan input routing using current visible geometry. The OS adapter additionally
    /// verifies client surface hit-testing and implements the protocol's implicit grab.
    pub fn route(
        &mut self,
        event: InputEvent,
        desktop: &Desktop,
        output: Rect,
    ) -> Result<Routed, InputError> {
        #[cfg(feature = "alloc")]
        {
            let placements = desktop.placements(output).map_err(|_| InputError::Output)?;
            self.route_cached(event, &placements, desktop.focused(), output)
        }
        #[cfg(not(feature = "alloc"))]
        {
            let mut buffer = LayoutBuffer::default();
            self.route_into(event, desktop, output, &mut buffer)
        }
    }
    /// Reuse geometry storage; no allocation even without the alloc feature.
    pub fn route_into(
        &mut self,
        event: InputEvent,
        desktop: &Desktop,
        output: Rect,
        buffer: &mut LayoutBuffer,
    ) -> Result<Routed, InputError> {
        desktop
            .layout_into(output, buffer)
            .map_err(|_| InputError::Output)?;
        self.route_cached(event, buffer.as_slice(), desktop.focused(), output)
    }
    /// Hot path: caller refreshes layout only after geometry/workspace changes.
    /// No heap allocation or tiling computation during event routing.
    pub fn route_cached(
        &mut self,
        event: InputEvent,
        placements: &[Placement],
        focused: Option<WindowId>,
        output: Rect,
    ) -> Result<Routed, InputError> {
        let left = i32::try_from(output.x()).map_err(|_| InputError::Output)?;
        let top = i32::try_from(output.y()).map_err(|_| InputError::Output)?;
        let right =
            i32::try_from(output.x() + output.width() - 1).map_err(|_| InputError::Output)?;
        let bottom =
            i32::try_from(output.y() + output.height() - 1).map_err(|_| InputError::Output)?;
        let event = match event {
            InputEvent::Move { x, y } => {
                self.pointer = (x.clamp(left, right), y.clamp(top, bottom));
                InputEvent::Move {
                    x: self.pointer.0,
                    y: self.pointer.1,
                }
            }
            InputEvent::Button { code, pressed } => {
                if !(BUTTON_FIRST..=BUTTON_LAST).contains(&code) {
                    return Err(InputError::OutOfRange);
                }
                transition(&mut self.buttons[(code - BUTTON_FIRST) as usize], pressed)?;
                event
            }
            InputEvent::Key { code, pressed } => {
                if code == 0 || code > KEY_MAX {
                    return Err(InputError::OutOfRange);
                }
                transition(&mut self.keys[code as usize], pressed)?;
                event
            }
        };
        let target = if matches!(event, InputEvent::Key { .. }) {
            focused
        } else {
            placements.iter().rev().find_map(|p| {
                let r = p.rect;
                let (x, y) = self.pointer;
                let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
                (r.x() <= x && x < r.x() + r.width() && r.y() <= y && y < r.y() + r.height())
                    .then_some(p.id)
            })
        };
        Ok(Routed {
            event,
            pointer: self.pointer,
            target,
        })
    }
}

/// Portable geometry for a compositor-owned move/resize gesture. The OS
/// adapter owns the button grab and never forwards the captured click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowDrag {
    pub id: WindowId,
    pub button:u16,
    start:(i32,i32),
    initial:Rect,
    left:bool,
    top:bool,
}
impl WindowDrag{
    pub fn new(id:WindowId,button:u16,start:(i32,i32),rect:Rect)->Option<Self>{
        if !matches!(button,272|273)||id==0{return None;}
        let left=i64::from(start.0)<i64::from(rect.x())+i64::from(rect.width()/2);
        let top=i64::from(start.1)<i64::from(rect.y())+i64::from(rect.height()/2);
        Some(Self{id,button,start,initial:rect,left,top})
    }
    pub fn geometry(self,p:(i32,i32),area:Rect)->Result<Rect,crate::Error>{
        let dx=i64::from(p.0)-i64::from(self.start.0);
        let dy=i64::from(p.1)-i64::from(self.start.1);
        let l=i64::from(area.x());let t=i64::from(area.y());
        let r=l+i64::from(area.width());let b=t+i64::from(area.height());
        let w=i64::from(self.initial.width()).min(r-l);let h=i64::from(self.initial.height()).min(b-t);
        let mut x=i64::from(self.initial.x()).clamp(l,r-w);
        let mut y=i64::from(self.initial.y()).clamp(t,b-h);
        if self.button==272 {
            x=(x+dx).clamp(l,r-w);y=(y+dy).clamp(t,b-h);
            return Rect::new(x as u32,y as u32,w as u32,h as u32);
        }
        let mut right=x+w;let mut bottom=y+h;
        let minw=160i64.min(w);let minh=100i64.min(h);
        if self.left{x=(x+dx).clamp(l,right-minw);}else{right=(right+dx).clamp(x+minw,r);}
        if self.top{y=(y+dy).clamp(t,bottom-minh);}else{bottom=(bottom+dy).clamp(y+minh,b);}
        Rect::new(x as u32,y as u32,(right-x) as u32,(bottom-y) as u32)
    }
}

fn transition(previous: &mut bool, next: bool) -> Result<(), InputError> {
    if *previous == next {
        return Err(InputError::DuplicateTransition);
    }
    *previous = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Workspace;
    fn setup() -> (Desktop, Rect, InputRouter) {
        let mut d = Desktop::default();
        d.map(1, Workspace::new(1).unwrap()).unwrap();
        d.map(2, Workspace::new(1).unwrap()).unwrap();
        (
            d,
            Rect::new(0, 0, 1280, 720).unwrap(),
            InputRouter::default(),
        )
    }
    #[test]
    fn motion_clamps_and_routes_to_visible_tile() {
        let (d, r, mut i) = setup();
        assert_eq!(
            i.route(InputEvent::Move { x: 100, y: 100 }, &d, r)
                .unwrap()
                .target,
            Some(1)
        );
        assert_eq!(
            i.route(InputEvent::Move { x: 900, y: 100 }, &d, r)
                .unwrap()
                .target,
            Some(2)
        );
        let a = i.route(InputEvent::Move { x: -1, y: 9999 }, &d, r).unwrap();
        assert_eq!(a.pointer, (0, 719));
        assert_eq!(a.target, None);
    }
    #[test]
    fn key_tracks_focus_and_rejects_repeats_or_invalid_codes() {
        let (mut d, r, mut i) = setup();
        let down = InputEvent::Key {
            code: 30,
            pressed: true,
        };
        assert_eq!(i.route(down, &d, r).unwrap().target, Some(2));
        assert_eq!(i.route(down, &d, r), Err(InputError::DuplicateTransition));
        d.focus(1).unwrap();
        assert_eq!(
            i.route(
                InputEvent::Key {
                    code: 30,
                    pressed: false
                },
                &d,
                r
            )
            .unwrap()
            .target,
            Some(1)
        );
        assert_eq!(
            i.route(
                InputEvent::Key {
                    code: 768,
                    pressed: true
                },
                &d,
                r
            ),
            Err(InputError::OutOfRange)
        );
    }
    #[test]
    fn buttons_validate_and_release() {
        let (d, r, mut i) = setup();
        i.route(InputEvent::Move { x: 100, y: 100 }, &d, r).unwrap();
        assert_eq!(
            i.route(
                InputEvent::Button {
                    code: 0x110,
                    pressed: true
                },
                &d,
                r
            )
            .unwrap()
            .target,
            Some(1)
        );
        assert_eq!(
            i.route(
                InputEvent::Button {
                    code: 0x110,
                    pressed: false
                },
                &d,
                r
            )
            .unwrap()
            .target,
            Some(1)
        );
        assert_eq!(
            i.route(
                InputEvent::Button {
                    code: 0x110,
                    pressed: false
                },
                &d,
                r
            ),
            Err(InputError::DuplicateTransition)
        );
        assert_eq!(
            i.route(
                InputEvent::Button {
                    code: 13,
                    pressed: true
                },
                &d,
                r
            ),
            Err(InputError::OutOfRange)
        );
    }
    #[test]
    fn nonactive_workspace_cannot_receive_pointer() {
        let (mut d, r, mut i) = setup();
        d.switch(Workspace::new(2).unwrap());
        assert_eq!(
            i.route(InputEvent::Move { x: 100, y: 100 }, &d, r)
                .unwrap()
                .target,
            None
        );
        assert_eq!(
            i.route(
                InputEvent::Key {
                    code: 30,
                    pressed: true
                },
                &d,
                r
            )
            .unwrap()
            .target,
            None
        );
    }
    #[test]
    fn cached_route_matches_rebuilt_layout() {
        let (mut d, r, mut a) = setup();
        let mut b = InputRouter::default();
        for ws in [1, 2, 1] {
            d.switch(Workspace::new(ws).unwrap());
            let mut layout = LayoutBuffer::default();
            d.layout_into(r, &mut layout).unwrap();
            for n in 0..1000 {
                let e = InputEvent::Move {
                    x: n * 37 % 1400 - 60,
                    y: n * 53 % 800 - 40,
                };
                assert_eq!(
                    a.route(e, &d, r),
                    b.route_cached(e, &layout, d.focused(), r)
                );
            }
        }
    }
}

#[cfg(test)]
mod drag_tests{
    use super::*;
    #[test]fn move_and_resize_stay_in_work_area(){
        let area=Rect::new(30,54,1220,568).unwrap();
        let orig=Rect::new(100,100,600,400).unwrap();
        let m=WindowDrag::new(1,272,(200,200),orig).unwrap();
        assert_eq!(m.geometry((300,250),area).unwrap(),Rect::new(200,150,600,400).unwrap());
        assert_eq!(m.geometry((i32::MAX,i32::MIN),area).unwrap(),Rect::new(650,54,600,400).unwrap());
        let d=WindowDrag::new(1,273,(650,450),orig).unwrap();
        assert_eq!(d.geometry((550,400),area).unwrap(),Rect::new(100,100,500,350).unwrap());
        assert_eq!(d.geometry((i32::MIN,i32::MIN),area).unwrap(),Rect::new(100,100,160,100).unwrap());
        let left=WindowDrag::new(1,273,(110,110),orig).unwrap();
        assert_eq!(left.geometry((210,210),area).unwrap(),Rect::new(200,200,500,300).unwrap());
    }
}

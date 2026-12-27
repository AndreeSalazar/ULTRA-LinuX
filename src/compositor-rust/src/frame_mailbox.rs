// SPDX-License-Identifier: GPL-2.0-only
//! Bounded latest-ready mailbox used by the strict KMS laboratory adapter.
//! A producer completion must be proved by its caller. This model never
//! performs DRM, Vulkan, waits, FD operations, or wl_buffer.release.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ticket { epoch:u64, serial:u64, slot:usize }
impl Ticket {
    pub const fn epoch(self)->u64 {self.epoch}
    pub const fn slot(self)->usize {self.slot}
    pub const fn serial(self)->u64 {self.serial}
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    Free, Rendering(Ticket), Ready(Ticket), Pending(Ticket), Visible(Option<Ticket>),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error { Capacity, Busy, Stale, WrongStage, WrongFramebuffer, Overflow, Epoch }
/// The original visible slot is retired only by matching completion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Retired {pub slot:usize,pub ticket:Option<Ticket>}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mailbox {
    slots:[Stage;3],
    epoch:u64,
    serial:u64,
    displayed_serial:u64,
    front:usize,
    pending:Option<Ticket>,
}
impl Mailbox {
    /// Call only after validating ownership of the initial compositor framebuffer.
    pub fn new(epoch:u64)->Result<Self,Error>{
        if epoch==0{return Err(Error::Epoch)}
        Ok(Self{slots:[Stage::Visible(None),Stage::Free,Stage::Free],epoch,serial:0,displayed_serial:0,front:0,pending:None})
    }
    pub const fn states(&self)->&[Stage;3]{&self.slots}
    pub const fn visible(&self)->usize{self.front}
    pub const fn pending(&self)->Option<Ticket>{self.pending}
    /// Stop/cancel only a producer-completed frame that was never submitted.
    /// Never use this to reclaim an unresolved GPU or kernel transaction.
    pub fn cancel_ready(&mut self,t:Ticket)->Result<(),Error>{
        self.require(t,Stage::Ready(t))?;
        self.slots[t.slot]=Stage::Free;Ok(())
    }
    pub fn begin(&mut self)->Result<Ticket,Error>{
        let slot=self.slots.iter().position(|s|*s==Stage::Free).ok_or(Error::Capacity)?;
        let serial=self.serial.checked_add(1).ok_or(Error::Overflow)?;
        let t=Ticket{epoch:self.epoch,serial,slot};self.serial=serial;
        self.slots[slot]=Stage::Rendering(t);
        Ok(t)
    }
    fn require(&self,t:Ticket,expected:Stage)->Result<(),Error>{
        if t.epoch!=self.epoch{return Err(Error::Epoch)}
        let state=self.slots.get(t.slot).ok_or(Error::Stale)?;
        let same=match *state{
            Stage::Rendering(id)|Stage::Ready(id)|Stage::Pending(id)|Stage::Visible(Some(id))=>id==t,
            _=>false
        };
        if !same{return Err(Error::Stale)}
        if *state!=expected{return Err(Error::WrongStage)}
        Ok(())
    }
    /// Caller must have confirmed successful producer fence for this exact ticket.
    pub fn producer_ready(&mut self,t:Ticket)->Result<(),Error>{
        self.require(t,Stage::Rendering(t))?;self.slots[t.slot]=Stage::Ready(t);Ok(())
    }
    fn ready_newest(&self)->Option<Ticket>{
        self.slots.iter().filter_map(|s| match s{
            Stage::Ready(t) if t.serial>self.displayed_serial=>Some(*t),_=>None
        }).max_by_key(|t|t.serial)
    }
    /// No second kernel commit while existing commit ownership is ambiguous.
    pub fn next(&self)->Option<Ticket>{
        if self.pending.is_some(){return None}
        self.ready_newest()
    }
    /// Explicitly discard ONLY a producer-completed image that can no longer
    /// advance visual state. Keep the newest ready image. Pending, visible and
    /// rendering slots cannot be selected. Adapter retires its unpresented
    /// resources under the corresponding producer-completed contract.
    pub fn discard_obsolete(&mut self)->Option<Ticket>{
        let cutoff=self.ready_newest().map_or(self.displayed_serial,|t|t.serial)
            .max(self.pending.map_or(0,|t|t.serial));
        let obsolete=self.slots.iter().find_map(|s|match s{
            Stage::Ready(t) if t.serial<cutoff||t.serial<=self.displayed_serial=>Some(*t),
            _=>None
        })?;
        self.slots[obsolete.slot]=Stage::Free;Some(obsolete)
    }
    pub fn submit(&mut self,t:Ticket)->Result<(),Error>{
        if self.pending.is_some(){return Err(Error::Busy)}
        self.require(t,Stage::Ready(t))?;
        if self.next()!=Some(t){return Err(Error::Stale)}
        self.slots[t.slot]=Stage::Pending(t);self.pending=Some(t);Ok(())
    }
    /// Use ONLY for an explicitly rejected KMS submission: never on timeout
    /// or a lost event, where hardware could still be using the image.
    pub fn rejected(&mut self,t:Ticket)->Result<(),Error>{
        self.require(t,Stage::Pending(t))?;
        if self.pending!=Some(t){return Err(Error::Stale)}
        self.pending=None;self.slots[t.slot]=Stage::Ready(t);Ok(())
    }
    /// Hardware framebuffer and transaction event must match; only now may
    /// the old visible framebuffer be retired.
    pub fn presented(&mut self,t:Ticket,observed_slot:usize)->Result<Retired,Error>{
        self.require(t,Stage::Pending(t))?;
        if self.pending!=Some(t)||t.serial<=self.displayed_serial{return Err(Error::Stale)}
        if observed_slot!=t.slot{return Err(Error::WrongFramebuffer)}
        let old=match self.slots[self.front]{Stage::Visible(v)=>Retired{slot:self.front,ticket:v},_=>return Err(Error::WrongStage)};
        self.slots[self.front]=Stage::Free;
        self.slots[t.slot]=Stage::Visible(Some(t));
        self.front=t.slot;self.pending=None;self.displayed_serial=t.serial;
        Ok(old)
    }
}
/// Advisory policy driven by continuous, validated fixed-refresh observations.
/// A third buffer is not automatically better: it can add work and latency.
/// The caller must separately validate allocation/driver/output capabilities.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Advice{Double,Triple}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Evidence{
    pub fixed_clock_valid:bool,
    pub continuous:bool,
    pub period_ns:u64,
    pub work_ns:u64,
    pub missed_refresh:bool,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Advisor{advice:Advice,slow:u8,fast:u16}
impl Default for Advisor{fn default()->Self{Self{advice:Advice::Double,slow:0,fast:0}}}
impl Advisor{
    pub const fn advice(&self)->Advice{self.advice}
    pub const fn streaks(&self)->(u8,u16){(self.slow,self.fast)}
    pub fn observe(&mut self,e:Evidence)->Advice{
        if !e.fixed_clock_valid||!e.continuous||e.period_ns==0{
            *self=Self::default();return self.advice;
        }
        // Four consecutive measured work-over-period AND missed vblanks.
        // A 60fps client on 75Hz alone must not trigger triple buffering.
        if e.work_ns>e.period_ns&&e.missed_refresh{
            self.slow=self.slow.saturating_add(1);self.fast=0;
            if self.slow>=4{self.advice=Advice::Triple;}
        }else if e.work_ns<=e.period_ns.saturating_mul(3)/4&&!e.missed_refresh{
            self.slow=0;self.fast=self.fast.saturating_add(1);
            if self.fast>=120{self.advice=Advice::Double;}
        }else{self.slow=0;self.fast=0;}
        self.advice
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn q()->Mailbox{Mailbox::new(2).unwrap()}
    #[test]fn cancellation_only_reclaims_ready(){
        let mut m=q();let a=m.begin().unwrap();assert_eq!(m.cancel_ready(a),Err(Error::WrongStage));
        m.producer_ready(a).unwrap();m.submit(a).unwrap();assert_eq!(m.cancel_ready(a),Err(Error::WrongStage));
        let b=m.begin().unwrap();m.producer_ready(b).unwrap();m.cancel_ready(b).unwrap();
        assert_eq!(m.pending(),Some(a));assert_eq!(m.visible(),0);assert_eq!(m.states()[b.slot()],Stage::Free);
    }
    #[test]fn adaptive_hysteresis_does_not_react_to_content_cadence(){
        let mut a=Advisor::default();
        let fast_miss=Evidence{fixed_clock_valid:true,continuous:true,period_ns:13_338_000,work_ns:4_000_000,missed_refresh:true};
        for _ in 0..500{assert_eq!(a.observe(fast_miss),Advice::Double);}
        let slow=Evidence{work_ns:14_000_000,..fast_miss};
        for _ in 0..3{assert_eq!(a.observe(slow),Advice::Double);}
        assert_eq!(a.observe(slow),Advice::Triple);
        let fast=Evidence{work_ns:5_000_000,missed_refresh:false,..slow};
        for _ in 0..119{assert_eq!(a.observe(fast),Advice::Triple);}
        assert_eq!(a.observe(fast),Advice::Double);
        for _ in 0..4{a.observe(slow);}
        assert_eq!(a.observe(Evidence{fixed_clock_valid:false,..slow}),Advice::Double);
        for _ in 0..3{a.observe(slow);}
        assert_eq!(a.observe(Evidence{continuous:false,..slow}),Advice::Double);
    }
    #[test]fn later_ready_discards_only_resolved_old_image(){
        let mut m=q();let older=m.begin().unwrap();let newer=m.begin().unwrap();
        m.producer_ready(newer).unwrap();
        assert_eq!(m.discard_obsolete(),None);
        assert_eq!(m.begin(),Err(Error::Capacity));
        m.producer_ready(older).unwrap();
        assert_eq!(m.next(),Some(newer));
        assert_eq!(m.submit(older),Err(Error::Stale));
        assert_eq!(m.discard_obsolete(),Some(older));
        assert_eq!(m.states()[older.slot()],Stage::Free);
        assert_eq!(m.states()[0],Stage::Visible(None));
        m.submit(newer).unwrap();
        assert_eq!(m.presented(newer,older.slot()),Err(Error::WrongFramebuffer));
        assert_eq!(m.presented(newer,newer.slot()).unwrap(),Retired{slot:0,ticket:None});
    }
    #[test]fn pending_and_visible_are_protected_until_exact_event(){
        let mut m=q();let a=m.begin().unwrap();m.producer_ready(a).unwrap();m.submit(a).unwrap();
        let b=m.begin().unwrap();m.producer_ready(b).unwrap();
        assert_eq!(m.next(),None);assert_eq!(m.submit(b),Err(Error::Busy));
        assert_eq!(m.discard_obsolete(),None);assert_eq!(m.begin(),Err(Error::Capacity));
        assert_eq!(m.presented(a,a.slot()).unwrap().slot,0);
        m.submit(b).unwrap();
        assert_eq!(m.presented(a,a.slot()),Err(Error::WrongStage));
        assert_eq!(m.states()[a.slot()],Stage::Visible(Some(a)));
        assert_eq!(m.presented(b,b.slot()).unwrap().ticket,Some(a));
    }
    #[test]fn rejected_commit_releases_no_visible_and_can_supersede(){
        let mut m=q();let a=m.begin().unwrap();m.producer_ready(a).unwrap();m.submit(a).unwrap();
        let b=m.begin().unwrap();m.producer_ready(b).unwrap();
        m.rejected(a).unwrap();assert_eq!(m.states()[0],Stage::Visible(None));
        assert_eq!(m.discard_obsolete(),Some(a));assert_eq!(m.next(),Some(b));
    }
    #[test]fn out_of_order_producer_after_newer_present_never_rolls_back(){
        let mut m=q();let a=m.begin().unwrap();let b=m.begin().unwrap();
        m.producer_ready(b).unwrap();m.submit(b).unwrap();m.presented(b,b.slot()).unwrap();
        m.producer_ready(a).unwrap();assert_eq!(m.next(),None);
        assert_eq!(m.discard_obsolete(),Some(a));assert_eq!(m.states()[b.slot()],Stage::Visible(Some(b)));
    }
    #[test]fn repeated_ticket_and_old_epoch_cannot_touch_reused_slot(){
        let mut m=q();let a=m.begin().unwrap();let b=m.begin().unwrap();
        m.producer_ready(a).unwrap();m.producer_ready(b).unwrap();m.discard_obsolete();
        let c=m.begin().unwrap();assert_eq!(a.slot(),c.slot());assert_ne!(a.serial(),c.serial());
        assert_eq!(m.producer_ready(a),Err(Error::Stale));
        assert_eq!(m.producer_ready(Ticket{epoch:1,..c}),Err(Error::Epoch));
        assert_eq!(m.states()[c.slot()],Stage::Rendering(c));
    }
}

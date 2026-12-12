
use std::ffi::c_void;
type Ptr = *mut c_void;
#[derive(Default)]
struct Recovery {
    attempts: usize,
    pending: bool,
    generation: u64,
}
impl Recovery {
    fn schedule(&mut self, limit: usize) -> (u32,u64,usize) {
        if self.pending { return (1,self.generation,0); }
        if self.attempts >= limit { return (0,self.generation,0); }
        let offset=self.attempts;
        self.attempts+=1;
        self.pending=true;
        self.generation=self.generation.wrapping_add(1);
        (2,self.generation,offset)
    }
    fn fire(&mut self,ticket:u64)->bool {
        if !self.pending || ticket!=self.generation { return false; }
        self.pending=false;true
    }
    fn cancel(&mut self,reset:bool) {
        self.generation=self.generation.wrapping_add(1);
        self.pending=false;
        if reset {self.attempts=0;}
    }
}
#[no_mangle]pub extern "C" fn nw_recovery_new()->Ptr{Box::into_raw(Box::new(Recovery::default())).cast()}
#[no_mangle]pub unsafe extern "C" fn nw_recovery_free(p:Ptr){if !p.is_null(){drop(Box::from_raw(p.cast::<Recovery>()));}}
#[no_mangle]pub unsafe extern "C" fn nw_recovery_attempts(p:Ptr)->usize{p.cast::<Recovery>().as_ref().map_or(0,|r|r.attempts)}
#[no_mangle]pub unsafe extern "C" fn nw_recovery_pending(p:Ptr)->bool{p.cast::<Recovery>().as_ref().is_some_and(|r|r.pending)}
#[no_mangle]pub unsafe extern "C" fn nw_recovery_schedule(p:Ptr,limit:usize,ticket:*mut u64,offset:*mut usize)->u32{
    if ticket.is_null()||offset.is_null(){return 0;}
    let Some(r)=p.cast::<Recovery>().as_mut()else{return 0;};
    let (decision,t,o)=r.schedule(limit);*ticket=t;*offset=o;decision
}
#[no_mangle]pub unsafe extern "C" fn nw_recovery_fire(p:Ptr,ticket:u64)->bool{p.cast::<Recovery>().as_mut().is_some_and(|r|r.fire(ticket))}
#[no_mangle]pub unsafe extern "C" fn nw_recovery_cancel(p:Ptr,reset:bool){if let Some(r)=p.cast::<Recovery>().as_mut(){r.cancel(reset);}}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn callbacks_are_unique_and_budget_is_bounded(){
        let mut r=Recovery::default();
        let (d,a,o)=r.schedule(3);assert_eq!((d,o),(2,0));
        assert_eq!(r.schedule(3).0,1);
        assert!(r.fire(a));assert!(!r.fire(a));
        let (_,b,o)=r.schedule(3);assert_eq!(o,1);assert!(!r.fire(a));
        r.cancel(false);assert!(!r.fire(b));
        let (_,c,o)=r.schedule(3);assert_eq!(o,2);assert!(r.fire(c));
        assert_eq!(r.schedule(3).0,0);
        r.cancel(true);assert_eq!(r.schedule(3).2,0);
    }
}

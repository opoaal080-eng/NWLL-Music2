
use std::collections::{BTreeMap,HashSet};
use std::ffi::{c_void,c_char,CStr,CString};
type Ptr=*mut c_void;
#[derive(Default)]
struct Registry { active:BTreeMap<CString,i64>, retired:HashSet<i64> }
impl Registry {
    fn owns(&mut self,key:&CStr,task:i64,exists:bool)->bool{
        if task<0||self.retired.contains(&task){return false;}
        if let Some(&id)=self.active.get(key){return id==task;}
        if !exists{return false;}
        self.active.insert(key.to_owned(),task);true
    }
}
unsafe fn key<'a>(p:*const c_char)->Option<&'a CStr>{if p.is_null(){None}else{Some(CStr::from_ptr(p))}}
#[no_mangle]pub extern "C" fn nw_download_registry_new()->Ptr{Box::into_raw(Box::new(Registry::default())).cast()}
#[no_mangle]pub unsafe extern "C" fn nw_download_registry_free(p:Ptr){if !p.is_null(){drop(Box::from_raw(p.cast::<Registry>()));}}
#[no_mangle]pub unsafe extern "C" fn nw_download_registry_count(p:Ptr)->usize{p.cast::<Registry>().as_ref().map_or(0,|r|r.active.len())}
#[no_mangle]pub unsafe extern "C" fn nw_download_registry_key(p:Ptr,index:usize)->*const c_char{
    p.cast::<Registry>().as_ref().and_then(|r|r.active.keys().nth(index)).map_or(std::ptr::null(),|k|k.as_ptr())
}
#[no_mangle]pub unsafe extern "C" fn nw_download_registry_get(p:Ptr,k:*const c_char)->i64{
    let(Some(r),Some(k))=(p.cast::<Registry>().as_ref(),key(k))else{return -1;};
    r.active.get(k).copied().unwrap_or(-1)
}
#[no_mangle]pub unsafe extern "C" fn nw_download_registry_set(p:Ptr,k:*const c_char,id:i64){
    let(Some(r),Some(k))=(p.cast::<Registry>().as_mut(),key(k))else{return;};
    if id<0{r.active.remove(k);}else{r.active.insert(k.to_owned(),id);}
}
#[no_mangle]pub unsafe extern "C" fn nw_download_registry_retire(p:Ptr,id:i64){if let Some(r)=p.cast::<Registry>().as_mut(){r.retired.insert(id);}}
#[no_mangle]pub unsafe extern "C" fn nw_download_registry_retired(p:Ptr,id:i64)->bool{p.cast::<Registry>().as_ref().is_some_and(|r|r.retired.contains(&id))}
#[no_mangle]pub unsafe extern "C" fn nw_download_registry_owns(p:Ptr,k:*const c_char,id:i64,exists:bool)->bool{
    let(Some(r),Some(k))=(p.cast::<Registry>().as_mut(),key(k))else{return false;};
    r.owns(k,id,exists)
}
#[no_mangle]pub extern "C" fn nw_download_fraction(bytes:i64,expected:i64)->f64{
    if expected<=0{0.0}else{(bytes as f64/expected as f64).clamp(0.0,0.999)}
}
#[no_mangle]pub extern "C" fn nw_download_progress_changed(previous:f64,next:f64)->bool{
    next-previous>=0.001||(next>=0.999&&previous<0.999)
}
#[no_mangle]pub unsafe extern "C" fn nw_download_preparing(status:*const c_char)->bool{
    key(status).is_some_and(|s|matches!(s.to_bytes(),b"loading"|b"pending"|b"processing"|b"preparing"|b"queued"))
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn stale_task_cannot_take_replacement(){
        let mut r=Registry::default();
        assert!(!r.owns(c"a",1,false));assert!(r.owns(c"a",1,true));
        assert!(!r.owns(c"a",2,true));r.retired.insert(1);r.active.remove(c"a");
        assert!(!r.owns(c"a",1,true));assert!(r.owns(c"a",2,true));
        assert!(!r.owns(c"a",1,true));
    }
    #[test]fn progress_stays_incomplete_until_file_saved(){
        assert_eq!(nw_download_fraction(100,100),0.999);
        assert!(nw_download_progress_changed(0.9989,0.999));
        assert!(!nw_download_progress_changed(0.1,0.1001));
        assert!(unsafe{nw_download_preparing(c"queued".as_ptr())});
    }
}

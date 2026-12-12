
use std::ffi::{c_void,c_char,CStr,CString};
type Ptr=*mut c_void;
struct Auth { values:[CString;3] }
impl Default for Auth{
    fn default()->Self{Self{values:std::array::from_fn(|_|CString::default())}}
}
#[no_mangle]pub extern "C" fn nw_auth_new()->Ptr{Box::into_raw(Box::new(Auth::default())).cast()}
#[no_mangle]pub unsafe extern "C" fn nw_auth_free(p:Ptr){
    if !p.is_null(){drop(Box::from_raw(p.cast::<Auth>()));}
}
#[no_mangle]pub unsafe extern "C" fn nw_auth_string(p:Ptr,field:u32)->*const c_char{
    p.cast::<Auth>().as_ref().and_then(|a|a.values.get(field as usize)).map_or(std::ptr::null(),|v|v.as_ptr())
}
#[no_mangle]pub unsafe extern "C" fn nw_auth_set(p:Ptr,field:u32,value:*const c_char){
    let Some(slot)=p.cast::<Auth>().as_mut().and_then(|a|a.values.get_mut(field as usize))else{return;};
    if value.is_null(){*slot=CString::default();}else{*slot=CStr::from_ptr(value).to_owned();}
}
#[no_mangle]pub unsafe extern "C" fn nw_auth_clear_device(p:Ptr){
    if let Some(a)=p.cast::<Auth>().as_mut(){a.values[1]=CString::default();a.values[2]=CString::default();}
}
#[no_mangle]pub unsafe extern "C" fn nw_auth_bind(p:Ptr,owner:*const c_char)->bool{
    let Some(a)=p.cast::<Auth>().as_mut()else{return false;};
    if owner.is_null(){return false;}
    let owner=CStr::from_ptr(owner);
    let changed=a.values[2].as_c_str()!=owner;
    if changed{a.values[2]=owner.to_owned();}
    a.values[1]=CString::default();
    changed
}
#[no_mangle]pub extern "C" fn nw_catalog_needs_sync(revision:i64,cursor:i64)->bool{revision>=0&&revision!=cursor}
// bit 0 resets cached deltas; bit 1 invalidates alias evidence.
#[no_mangle]pub extern "C" fn nw_catalog_page(reset:bool,old_alias:i64,new_alias:i64)->u32{
    u32::from(reset)|2*u32::from(reset||old_alias!=new_alias)
}
#[no_mangle]pub extern "C" fn nw_catalog_refresh_lyrics(current:bool,revision:i64,old:i64)->bool{current&&revision>0&&revision>old}
#[no_mangle]pub extern "C" fn nw_catalog_visibility_due(force:bool,now:f64,last:f64)->bool{force||!(now-last<4.0)}
#[no_mangle]pub extern "C" fn nw_checkpoint_accept(position:f64,latest:f64,saved:f64,now:f64)->bool{
    position.is_finite()&&latest>saved&&now-latest<14.0*24.0*3600.0
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn credentials_are_account_scoped(){
        unsafe{
            let p=nw_auth_new();
            nw_auth_set(p,0,c"csrf".as_ptr());
            assert!(nw_auth_bind(p,c"alice".as_ptr()));
            nw_auth_set(p,1,c"token-a".as_ptr());
            assert!(nw_auth_bind(p,c"bob".as_ptr()));
            assert_eq!(CStr::from_ptr(nw_auth_string(p,1)).to_bytes(),b"");
            assert_eq!(CStr::from_ptr(nw_auth_string(p,0)).to_bytes(),b"csrf");
            assert!(!nw_auth_bind(p,c"bob".as_ptr()));
            nw_auth_clear_device(p);assert_eq!(CStr::from_ptr(nw_auth_string(p,2)).to_bytes(),b"");
            nw_auth_free(p);
        }
    }
    #[test]fn catalog_and_checkpoint(){
        assert!(!nw_catalog_needs_sync(4,4));assert!(nw_catalog_needs_sync(0,4));
        assert_eq!(nw_catalog_page(true,4,4),3);assert_eq!(nw_catalog_page(false,3,4),2);
        assert!(nw_catalog_refresh_lyrics(true,2,1));assert!(!nw_catalog_refresh_lyrics(false,2,1));
        assert!(!nw_catalog_visibility_due(false,3.0,0.0));assert!(nw_catalog_visibility_due(true,3.0,0.0));
        assert!(nw_checkpoint_accept(5.0,10.0,9.0,11.0));assert!(!nw_checkpoint_accept(5.0,9.0,10.0,11.0));
        assert!(!nw_checkpoint_accept(f64::NAN,10.0,9.0,11.0));
    }
}


use std::collections::{HashMap,HashSet};
use std::ffi::{c_void,c_char,CStr};
type Ptr=*mut c_void;
#[derive(Default)]
struct Queue {
    ids:Vec<String>,
    positions:HashMap<String,Vec<usize>>,
}
impl Queue {
    fn replace(&mut self,ids:Vec<String>){
        self.positions.clear();
        for (i,id) in ids.iter().enumerate(){self.positions.entry(id.clone()).or_default().push(i);}
        self.ids=ids;
    }
    fn first(&self,id:&str)->i64{self.positions.get(id).and_then(|v|v.first()).map_or(-1,|i|*i as i64)}
    fn after(&self,id:&str,index:i64)->bool{self.positions.get(id).and_then(|v|v.last()).is_some_and(|i|*i as i64>index)}
    fn next(&self,wanted:&HashSet<&str>,index:i64)->i64 {
        let start=if index<0{0}else{(index as usize).saturating_add(1)};
        self.ids.iter().enumerate().skip(start).find(|(_,id)|wanted.contains(id.as_str())).map_or(-1,|(i,_)|i as i64)
    }
    fn ordered(&self,wanted:&HashSet<&str>,index:i64)->Vec<usize>{
        self.ids.iter().enumerate().filter(|(i,id)|*i as i64>index&&wanted.contains(id.as_str())).map(|(i,_)|i).collect()
    }
}
unsafe fn text<'a>(p:*const u8,n:usize)->Option<&'a str>{
    if n==0{return Some("");}
    if p.is_null()||n>32_000_000{return None;}
    std::str::from_utf8(std::slice::from_raw_parts(p,n)).ok()
}
unsafe fn key<'a>(p:*const c_char)->Option<&'a str>{if p.is_null(){None}else{CStr::from_ptr(p).to_str().ok()}}
#[no_mangle]pub extern "C" fn nw_queue_ids_new()->Ptr{Box::into_raw(Box::new(Queue::default())).cast()}
#[no_mangle]pub unsafe extern "C" fn nw_queue_ids_free(p:Ptr){if !p.is_null(){drop(Box::from_raw(p.cast::<Queue>()));}}
#[no_mangle]pub unsafe extern "C" fn nw_queue_ids_replace(p:Ptr,b:*const u8,n:usize){
    if let(Some(q),Some(s))=(p.cast::<Queue>().as_mut(),text(b,n)){q.replace(if s.is_empty(){vec![]}else{s.split('\n').map(str::to_owned).collect()});}
}
#[no_mangle]pub unsafe extern "C" fn nw_queue_ids_first(p:Ptr,id:*const c_char)->i64{
    match(p.cast::<Queue>().as_ref(),key(id)){(Some(q),Some(id))=>q.first(id),_=>-1}
}
#[no_mangle]pub unsafe extern "C" fn nw_queue_ids_after(p:Ptr,id:*const c_char,index:i64)->bool{
    match(p.cast::<Queue>().as_ref(),key(id)){(Some(q),Some(id))=>q.after(id,index),_=>false}
}
#[no_mangle]pub unsafe extern "C" fn nw_queue_ids_next(p:Ptr,b:*const u8,n:usize,index:i64)->i64{
    let(Some(q),Some(s))=(p.cast::<Queue>().as_ref(),text(b,n))else{return -1;};
    if s.is_empty(){return -1;}
    q.next(&s.split('\n').collect(),index)
}
#[no_mangle]pub unsafe extern "C" fn nw_queue_ids_ordered(p:Ptr,b:*const u8,n:usize,index:i64,out:*mut usize,cap:usize)->usize{
    let(Some(q),Some(s))=(p.cast::<Queue>().as_ref(),text(b,n))else{return 0;};
    if out.is_null()||cap==0||s.is_empty(){return 0;}
    let wanted=s.split('\n').collect();
    let result=q.ordered(&wanted,index);
    if result.len()>cap{return 0;}
    std::ptr::copy_nonoverlapping(result.as_ptr(),out,result.len());result.len()
}
#[derive(Clone,Copy)]
struct Profile{enabled:bool,values:[f64;9]}
#[derive(Default)]
struct SoundCache{values:HashMap<String,Profile>}
impl SoundCache{
    fn set(&mut self,key:&str,value:Profile){
        if self.values.len()>=4096&&!self.values.contains_key(key){self.values.clear();}
        self.values.insert(key.to_owned(),value);
    }
}
#[no_mangle]pub extern "C" fn nw_sound_cache_new()->Ptr{Box::into_raw(Box::new(SoundCache::default())).cast()}
#[no_mangle]pub unsafe extern "C" fn nw_sound_cache_set(p:Ptr,k:*const c_char,enabled:bool,v:*const f64,n:usize){
    if n!=9||v.is_null(){return;}
    if let(Some(c),Some(k))=(p.cast::<SoundCache>().as_mut(),key(k)){
        let mut values=[0.;9];values.copy_from_slice(std::slice::from_raw_parts(v,9));
        c.set(k,Profile{enabled,values});
    }
}
#[no_mangle]pub unsafe extern "C" fn nw_sound_cache_get(p:Ptr,k:*const c_char,enabled:*mut bool,v:*mut f64,n:usize)->bool{
    if n!=9||v.is_null()||enabled.is_null(){return false;}
    let(Some(c),Some(k))=(p.cast::<SoundCache>().as_ref(),key(k))else{return false;};
    let Some(value)=c.values.get(k)else{return false;};
    *enabled=value.enabled;std::ptr::copy_nonoverlapping(value.values.as_ptr(),v,9);true
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn queue_lookup_keeps_duplicates_and_order(){
        let mut q=Queue::default();q.replace(["a","b","a","c"].map(str::to_owned).to_vec());
        assert_eq!(q.first("a"),0);assert!(q.after("a",1));assert!(!q.after("a",2));
        assert_eq!(q.ordered(&HashSet::from(["a","c"]),0),vec![2,3]);
        assert_eq!(q.next(&HashSet::from(["a","c"]),0),2);
        assert_eq!(q.next(&HashSet::from(["a","c"]),2),3);
        assert_eq!(q.next(&HashSet::from(["a"]),2),-1);
        assert_eq!(q.next(&HashSet::from(["a"]),-1),0);
        q.replace(vec!["c".into()]);assert_eq!(q.first("a"),-1);
    }
    #[test]fn sound_cache_is_scoped_and_replaces_values(){
        let mut c=SoundCache::default();
        c.set("server|one|track",Profile{enabled:true,values:[1.;9]});
        assert!(!c.values.contains_key("server|two|track"));
        c.set("server|one|track",Profile{enabled:false,values:[2.;9]});
        let p=c.values["server|one|track"];assert!(!p.enabled);assert_eq!(p.values,[2.;9]);
    }
}

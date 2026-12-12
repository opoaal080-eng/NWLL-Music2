
use std::collections::{HashMap,BTreeSet};
use std::ffi::{c_void,c_char,CStr};
#[derive(Default)]
struct Index {
    ids:Vec<String>,
    titles:HashMap<String,Vec<usize>>,
    artists:HashMap<String,Vec<usize>>,
    grams:HashMap<String,Vec<usize>>,
    exact:BTreeSet<usize>,
    votes:HashMap<usize,f64>,
}
impl Index{
    fn add(&mut self,kind:u32,key:&str,offset:usize){
        let map=match kind{0=>&mut self.titles,1=>&mut self.artists,2=>&mut self.grams,_=>return};
        let list=map.entry(key.to_owned()).or_default();
        if kind!=2||list.len()<2000{list.push(offset);}
    }
    fn vote(&mut self,kind:u32,key:&str,base:f64){
        if kind==0{if let Some(hits)=self.titles.get(key){self.exact.extend(hits);}return;}
        let hits=if kind==1{self.artists.get(key)}else{self.grams.get(key)};
        if let Some(hits)=hits{
            let weight=if kind==1{base}else{base/(hits.len() as f64+2.0).log2()};
            for &n in hits{*self.votes.entry(n).or_default()+=weight;}
        }
    }
    fn rank(&self,count:usize,limit:usize)->Vec<usize>{
        let mut votes=self.votes.clone();
        for &n in &self.exact{*votes.entry(n).or_default()+=20.0;}
        if count<=500{for n in 0..count{*votes.entry(n).or_default()+=1.0;}}
        let mut rows:Vec<_>=votes.into_iter().filter(|(i,_)|*i<count&&*i<self.ids.len()).collect();
        rows.sort_by(|(a,x),(b,y)|y.total_cmp(x).then_with(||self.ids[*a].cmp(&self.ids[*b])));
        rows.into_iter().take(limit).map(|(i,_)|i).collect()
    }
}
type Ptr=*mut c_void;
unsafe fn key<'a>(p:*const c_char)->Option<&'a str>{
    if p.is_null(){None}else{CStr::from_ptr(p).to_str().ok()}
}
#[no_mangle]pub extern "C" fn nw_transfer_index_new()->Ptr{Box::into_raw(Box::new(Index::default())).cast()}
#[no_mangle]pub unsafe extern "C" fn nw_transfer_index_free(p:Ptr){if !p.is_null(){drop(Box::from_raw(p.cast::<Index>()));}}
#[no_mangle]pub unsafe extern "C" fn nw_transfer_index_id(p:Ptr,offset:usize,id:*const c_char){
    let(Some(index),Some(id))=(p.cast::<Index>().as_mut(),key(id))else{return;};
    if offset==index.ids.len()&&offset<100_000{index.ids.push(id.to_owned());}
}
#[no_mangle]pub unsafe extern "C" fn nw_transfer_index_add(p:Ptr,kind:u32,value:*const c_char,offset:usize){
    let(Some(index),Some(value))=(p.cast::<Index>().as_mut(),key(value))else{return;};
    if offset<index.ids.len(){index.add(kind,value,offset);}
}
#[no_mangle]pub unsafe extern "C" fn nw_transfer_query_reset(p:Ptr){
    if let Some(index)=p.cast::<Index>().as_mut(){index.exact.clear();index.votes.clear();}
}
#[no_mangle]pub unsafe extern "C" fn nw_transfer_query_vote(p:Ptr,kind:u32,value:*const c_char,base:f64){
    let(Some(index),Some(value))=(p.cast::<Index>().as_mut(),key(value))else{return;};
    if kind<=2&&base.is_finite(){index.vote(kind,value,base);}
}
#[no_mangle]pub unsafe extern "C" fn nw_transfer_query_exact(p:Ptr,out:*mut usize,capacity:usize)->usize{
    let Some(index)=p.cast::<Index>().as_ref()else{return 0;};
    if out.is_null()||index.exact.len()>capacity{return 0;}
    for(i,&n)in index.exact.iter().enumerate(){*out.add(i)=n;}
    index.exact.len()
}
#[no_mangle]pub unsafe extern "C" fn nw_transfer_query_rank(p:Ptr,count:usize,out:*mut usize,capacity:usize)->usize{
    let Some(index)=p.cast::<Index>().as_ref()else{return 0;};
    if out.is_null()||count>100_000{return 0;}
    let result=index.rank(count,capacity.min(900));
    std::ptr::copy_nonoverlapping(result.as_ptr(),out,result.len());result.len()
}
fn accept(mode:u32,f:&[f64],p:f64)->(i64,f64){
    if f.len()!=16||f.iter().any(|v|!v.is_finite())||mode==0&&f[12]!=1.0{return(0,0.0);}
    let h=0.64*f[0]+0.30*f[4]+0.06*if f[8]==1.0{f[7]}else{0.8};
    let (t,a,s,tf,af,threshold)=match mode{0=>(0.96,0.94,0.96,0.94,0.93,0.985),2=>(0.85,0.81,0.87,0.70,0.72,0.92),_=>(0.90,0.87,0.91,0.79,0.82,0.96)};
    let strong=f[0]>=0.86||(f[8]==1.0&&f[7]>=0.65&&f[4]>=0.93);
    let short_ok=f[15]>=0.32||f[9]==1.0;
    if p>=threshold&&f[0]>=tf&&f[4]>=af&&strong&&short_ok{return(2,h.max(0.55*h+0.45*p));}
    if f[0]>=t&&f[4]>=a&&h>=s{(1,h)}else{(0,h)}
}
#[no_mangle]pub unsafe extern "C" fn nw_transfer_accept(mode:u32,features:*const f64,n:usize,probability:f64,score:*mut f64)->i64{
    if features.is_null()||score.is_null()||n!=16{return 0;}
    let (decision,value)=accept(mode,std::slice::from_raw_parts(features,n),probability);
    *score=value;decision
}
#[no_mangle]pub unsafe extern "C" fn nw_playlist_cache_evict(sizes:*const usize,n:usize,max_entries:usize,max_tracks:usize)->usize{
    if sizes.is_null()||n==0||n>1_000_000{return 0;}
    let sizes=std::slice::from_raw_parts(sizes,n);
    let mut total=sizes.iter().fold(0usize,|sum,v|sum.saturating_add(*v));
    let mut i=0;
    while i<n&&(n-i>max_entries||(total>max_tracks&&n-i>1)){total=total.saturating_sub(sizes[i]);i+=1;}
    i
}
#[no_mangle]pub unsafe extern "C" fn nw_safe_id(p:*const c_char,limit:usize)->bool{
    if p.is_null(){return false;}
    let s=CStr::from_ptr(p).to_bytes();
    !s.is_empty()&&s.len()<=limit&&s.iter().all(|c|c.is_ascii_alphanumeric()||*c==b'_'||*c==b'-')
}
#[no_mangle]pub extern "C" fn nw_offline_size(bytes:i64,expected:i64,has_expected:bool)->bool{
    bytes>256&&bytes<=128*1024*1024&&(!has_expected||bytes==expected)
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn index_exact_and_votes(){
        let mut i=Index{ids:vec!["b".into(),"a".into(),"c".into()],..Default::default()};
        i.add(0,"song",0);i.add(0,"song",1);i.add(1,"artist",0);i.add(2,"t:son",1);
        i.vote(0,"song",0.0);i.vote(1,"artist",3.0);i.vote(2,"t:son",3.0);
        assert_eq!(i.exact.iter().copied().collect::<Vec<_>>(),vec![0,1]);
        assert_eq!(i.rank(3,3),vec![0,1,2]);
    }
    #[test]fn cache_and_accept(){
        let sizes=[1000,6000,7000];
        assert_eq!(unsafe{nw_playlist_cache_evict(sizes.as_ptr(),3,12,12000)},2);
        let mut f=[1.0;16];assert_eq!(accept(0,&f,-1.0).0,1);
        f[12]=0.0;assert_eq!(accept(0,&f,1.0).0,0);
        assert!(!nw_offline_size(256,0,false));assert!(nw_offline_size(257,257,true));
        assert!(unsafe{nw_safe_id(c"local_abc".as_ptr(),80)});assert!(!unsafe{nw_safe_id(c"../x".as_ptr(),80)});
    }
}

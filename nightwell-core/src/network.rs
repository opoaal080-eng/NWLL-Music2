
use std::collections::HashSet;
fn bypass_cache(method:&str,path:&str,query:bool)->bool{
    method=="GET"&&(matches!(path,"/api/likes"|"/api/me"|"/api/search/fast")||
    ["/api/artists","/api/catalog-cms/","/api/v2/transfer/","/api/lyrics/"].iter().any(|p|path.starts_with(*p))||
    path=="/api/tracks"&&query)
}
#[no_mangle]pub extern "C" fn nw_api_success(status:i64)->bool{(200..300).contains(&status)}
#[no_mangle]pub extern "C" fn nw_download_http_retry(status:i64)->bool{matches!(status,408|425|429|500|502|503|504)}
fn sync_merge(ids:&[u64],old:usize,removed:&[u64])->Vec<usize>{
    let mut excluded:HashSet<_>=removed.iter().copied().collect();
    excluded.extend(ids[old..].iter().copied());
    ids[..old].iter().enumerate().filter(|(_,id)|!excluded.contains(*id)).map(|(i,_)|i).chain(old..ids.len()).collect()
}
#[no_mangle]pub unsafe extern "C" fn nw_sync_merge(ids:*const u64,count:usize,old:usize,removed:*const u64,removed_count:usize,out:*mut usize,capacity:usize)->usize{
    if count==0||count>1_000_000||old>count||ids.is_null()||out.is_null()||capacity<count||removed_count>1_000_000{return 0;}
    let deleted=if removed_count==0{&[]}else if removed.is_null(){return 0;}else{std::slice::from_raw_parts(removed,removed_count)};
    let result=sync_merge(std::slice::from_raw_parts(ids,count),old,deleted);
    std::ptr::copy_nonoverlapping(result.as_ptr(),out,result.len());result.len()
}
#[repr(C)]#[derive(Clone,Copy,Debug,Default)]
pub struct NWDownloadRow {pub key:u64,pub retry_at:f64,pub attempts:i64,pub order:i64,pub offset:usize}
fn download_plan(rows:&[NWDownloadRow],active:usize,parallel:usize,now:f64)->Vec<usize>{
    let slots=parallel.saturating_sub(active);
    if slots==0{return vec![];}
    let mut sorted=rows.to_vec();
    sorted.sort_by(|a,b|{
        let ar=a.retry_at<=now;let br=b.retry_at<=now;
        br.cmp(&ar).then_with(||if !ar&&!br{a.retry_at.total_cmp(&b.retry_at)}else{std::cmp::Ordering::Equal})
            .then_with(||a.attempts.cmp(&b.attempts)).then_with(||a.order.cmp(&b.order)).then_with(||a.key.cmp(&b.key))
    });
    let ready:Vec<_>=sorted.iter().filter(|r|r.retry_at<=now).take(slots).map(|r|r.offset).collect();
    if ready.is_empty()&&active==0 { sorted.first().map(|r|vec![r.offset]).unwrap_or_default() }else{ready}
}
#[no_mangle]pub unsafe extern "C" fn nw_download_plan(rows:*const NWDownloadRow,count:usize,active:usize,parallel:usize,now:f64,out:*mut usize,capacity:usize)->usize{
    if count==0||count>1_000_000||rows.is_null()||out.is_null(){return 0;}
    let result=download_plan(std::slice::from_raw_parts(rows,count),active,parallel,now);
    if result.len()>capacity{return 0;}
    std::ptr::copy_nonoverlapping(result.as_ptr(),out,result.len());result.len()
}

#[cfg(target_os="ios")]
mod apple{
    use super::*;
    use std::ffi::{c_char,c_void,CStr};
    type Obj=*mut c_void;
    type Sel=*mut c_void;
    #[link(name="objc")]
    extern "C"{
        fn objc_getClass(name:*const c_char)->Obj;
        fn sel_registerName(name:*const c_char)->Sel;
        fn objc_msgSend();
    }
    unsafe fn class(n:&CStr)->Obj{objc_getClass(n.as_ptr())}
    unsafe fn sel(n:&CStr)->Sel{sel_registerName(n.as_ptr())}
    unsafe fn string(n:&CStr)->Obj{
        let send:unsafe extern "C" fn(Obj,Sel,*const c_char)->Obj=std::mem::transmute(objc_msgSend as *const());
        send(class(c"NSString"),sel(c"stringWithUTF8String:"),n.as_ptr())
    }
    unsafe fn set(obj:Obj,selector:&CStr,value:Obj){
        let send:unsafe extern "C" fn(Obj,Sel,Obj)=std::mem::transmute(objc_msgSend as *const());
        send(obj,sel(selector),value)
    }
    unsafe fn header(obj:Obj,value:Obj,key:&CStr){
        let send:unsafe extern "C" fn(Obj,Sel,Obj,Obj)=std::mem::transmute(objc_msgSend as *const());
        send(obj,sel(c"setValue:forHTTPHeaderField:"),value,string(key))
    }
    unsafe fn nonempty(value:Obj)->bool{
        if value.is_null(){return false;}
        let send:unsafe extern "C" fn(Obj,Sel)->usize=std::mem::transmute(objc_msgSend as *const());
        send(value,sel(c"length"))>0
    }
    // Returns a retained (+1) NSMutableURLRequest; Swift transfers ownership
    // into the native URLSession async request. Inputs live for this call.
    #[no_mangle]pub unsafe extern "C" fn nw_api_make_request(url:Obj,method:*const c_char,path:*const c_char,query:bool,device:Obj,token:Obj,csrf:Obj,body:Obj,timeout:f64,has_timeout:bool)->Obj{
        if url.is_null()||method.is_null()||path.is_null(){return std::ptr::null_mut();}
        let method=CStr::from_ptr(method);
        let (Ok(m),Ok(p))=(method.to_str(),CStr::from_ptr(path).to_str())else{return std::ptr::null_mut();};
        let send0:unsafe extern "C" fn(Obj,Sel)->Obj=std::mem::transmute(objc_msgSend as *const());
        let send1:unsafe extern "C" fn(Obj,Sel,Obj)->Obj=std::mem::transmute(objc_msgSend as *const());
        let request=send1(send0(class(c"NSMutableURLRequest"),sel(c"alloc")),sel(c"initWithURL:"),url);
        if request.is_null(){return request;}
        set(request,c"setHTTPMethod:",string(method));
        header(request,device,c"X-NW-Device-ID");
        header(request,string(c"ios"),c"X-NW-Device-Platform");
        if nonempty(token){header(request,token,c"X-NW-Device-Token");}
        if bypass_cache(m,p,query){
            let send:unsafe extern "C" fn(Obj,Sel,usize)=std::mem::transmute(objc_msgSend as *const());
            send(request,sel(c"setCachePolicy:"),1);
            header(request,string(c"no-cache, no-store"),c"Cache-Control");
            header(request,string(c"no-cache"),c"Pragma");
        }
        if has_timeout{
            let send:unsafe extern "C" fn(Obj,Sel,f64)=std::mem::transmute(objc_msgSend as *const());
            send(request,sel(c"setTimeoutInterval:"),timeout);
        }
        if m!="GET"{
            header(request,string(c"application/json"),c"Content-Type");
            header(request,csrf,c"X-CSRF-Token");
            set(request,c"setHTTPBody:",body);
        }
        request
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn request_policy(){
        assert!(bypass_cache("GET","/api/me",false));assert!(bypass_cache("GET","/api/tracks",true));
        assert!(!bypass_cache("GET","/api/tracks",false));assert!(!bypass_cache("POST","/api/me",true));
        assert!(nw_api_success(204));assert!(!nw_api_success(302));assert!(nw_download_http_retry(429));
    }
    #[test]fn delta_preserves_updates(){
        assert_eq!(sync_merge(&[1,2,3,2,4],3,&[1]),vec![2,3,4]);
    }
    #[test]fn background_ready_before_delayed(){
        let rows=[NWDownloadRow{key:1,retry_at:30.0,offset:0,..Default::default()},NWDownloadRow{key:2,retry_at:0.0,offset:1,..Default::default()}];
        assert_eq!(download_plan(&rows,0,4,10.0),vec![1]);
        assert_eq!(download_plan(&rows[..1],0,4,10.0),vec![0]);
        assert!(download_plan(&rows[..1],1,4,10.0).is_empty());
    }
}

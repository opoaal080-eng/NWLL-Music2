
use std::ffi::{c_char,c_void,CStr,CString};
use std::fs::{self,File,OpenOptions};
use std::io::{self,Read,Write};
use std::path::{Path,PathBuf};
const META_LIMIT:u64=2*1024*1024;
const AUDIO_LIMIT:u64=128*1024*1024;
fn valid_id(id:&str)->bool{
    !id.is_empty()&&id.len()<=80&&id.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_')
}
fn scope(id:&str)->bool{id.len()==64&&id.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
fn scan_dir(dir:&Path,out:&mut Vec<PathBuf>){
    let Ok(items)=fs::read_dir(dir)else{return;};
    for item in items.flatten(){
        let path=item.path();
        if path.extension().and_then(|s|s.to_str())!=Some("json"){continue;}
        if let Ok(meta)=fs::symlink_metadata(&path){
            if meta.is_file()&&meta.len()<=META_LIMIT{out.push(path);}
        }
    }
}
fn scan(root:&Path,all:bool)->Vec<PathBuf>{
    let mut out=Vec::new();
    if all{
        if let Ok(items)=fs::read_dir(root){
            for item in items.flatten(){
                if item.file_type().is_ok_and(|t|t.is_dir())&&item.file_name().to_str().is_some_and(scope){
                    scan_dir(&item.path(),&mut out);
                }
            }
        }
    }else if fs::symlink_metadata(root).is_ok_and(|m|m.is_dir()){scan_dir(root,&mut out);}
    out.sort();out
}
fn metadata(path:&Path)->io::Result<Vec<u8>>{
    let meta=fs::symlink_metadata(path)?;
    if !meta.is_file()||meta.len()>META_LIMIT||meta.len()==0{return Err(io::ErrorKind::InvalidData.into());}
    let mut bytes=Vec::with_capacity(meta.len() as usize);
    File::open(path)?.take(META_LIMIT+1).read_to_end(&mut bytes)?;
    if bytes.is_empty()||bytes.len() as u64>META_LIMIT{return Err(io::ErrorKind::InvalidData.into());}
    Ok(bytes)
}
fn copy(src:&Path,dst:&Path,expected:u64)->io::Result<()>{
    if !(257..=AUDIO_LIMIT).contains(&expected){return Err(io::ErrorKind::InvalidData.into());}
    let input=File::open(src)?;
    let meta=input.metadata()?;
    if !meta.is_file()||meta.len()!=expected{return Err(io::ErrorKind::InvalidData.into());}
    // Never overwrite an existing staging file. Caller sets iOS file
    // protection after validation and atomically installs the finished file.
    let mut output=OpenOptions::new().write(true).create_new(true).open(dst)?;
    let result=(||{
        let n=io::copy(&mut input.take(expected+1),&mut output)?;
        if n!=expected{return Err(io::ErrorKind::InvalidData.into());}
        output.flush()
    })();
    drop(output);
    if result.is_err(){let _=fs::remove_file(dst);}
    result
}
fn stage(src:&Path,dst:&Path,expected:u64,consume:bool)->io::Result<()>{
    if !(257..=AUDIO_LIMIT).contains(&expected){return Err(io::ErrorKind::InvalidData.into());}
    let meta=fs::symlink_metadata(src)?;
    if !meta.is_file()||meta.len()!=expected{return Err(io::ErrorKind::InvalidData.into());}
    if fs::symlink_metadata(dst).is_ok(){return Err(io::ErrorKind::AlreadyExists.into());}
    // Staging is a private UUID path in the sandbox. Fast rename is atomic
    // on the same filesystem; the bounded copy handles other volumes.
    if consume&&fs::rename(src,dst).is_ok(){return Ok(());}
    copy(src,dst,expected)
}
fn remove(dir:&Path,id:&str)->bool{
    if !valid_id(id)||!fs::symlink_metadata(dir).is_ok_and(|m|m.is_dir()){return false;}
    let mut ok=true;
    for ext in [".json",".m4a",".nwz",".cover-original-v2.jpg",".cover.jpg"]{
        match fs::remove_file(dir.join(format!("{id}{ext}"))){
            Ok(())=>{},
            Err(e) if e.kind()==io::ErrorKind::NotFound=>{},
            Err(_)=>ok=false,
        }
    }
    ok
}
type List=Vec<CString>;
unsafe fn str_arg<'a>(p:*const c_char)->Option<&'a str>{
    if p.is_null(){None}else{CStr::from_ptr(p).to_str().ok()}
}
#[no_mangle]pub unsafe extern "C" fn nw_offline_scan(root:*const c_char,all:bool,count:*mut usize)->*mut c_void{
    if count.is_null(){return std::ptr::null_mut();}
    *count=0;
    let Some(root)=str_arg(root)else{return std::ptr::null_mut();};
    let paths:List=scan(Path::new(root),all).into_iter().filter_map(|p|CString::new(p.to_str()?.as_bytes()).ok()).collect();
    *count=paths.len();Box::into_raw(Box::new(paths)).cast()
}
#[no_mangle]pub unsafe extern "C" fn nw_offline_scan_path(p:*mut c_void,index:usize)->*const c_char{
    p.cast::<List>().as_ref().and_then(|v|v.get(index)).map_or(std::ptr::null(),|s|s.as_ptr())
}
#[no_mangle]pub unsafe extern "C" fn nw_offline_scan_free(p:*mut c_void){if !p.is_null(){drop(Box::from_raw(p.cast::<List>()));}}
#[no_mangle]pub unsafe extern "C" fn nw_offline_metadata(path:*const c_char,count:*mut usize)->*mut u8{
    if count.is_null(){return std::ptr::null_mut();}
    *count=0;
    let Some(path)=str_arg(path)else{return std::ptr::null_mut();};
    let Ok(bytes)=metadata(Path::new(path))else{return std::ptr::null_mut();};
    *count=bytes.len();Box::into_raw(bytes.into_boxed_slice()) as *mut u8
}
#[no_mangle]pub unsafe extern "C" fn nw_offline_metadata_free(p:*mut u8,count:usize){
    if !p.is_null(){drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(p,count)));}
}
#[no_mangle]pub unsafe extern "C" fn nw_offline_copy(src:*const c_char,dst:*const c_char,expected:i64)->bool{
    let(Some(src),Some(dst))=(str_arg(src),str_arg(dst))else{return false;};
    expected>0&&copy(Path::new(src),Path::new(dst),expected as u64).is_ok()
}
#[no_mangle]pub unsafe extern "C" fn nw_offline_stage(src:*const c_char,dst:*const c_char,expected:i64,consume:bool)->bool{
    let(Some(src),Some(dst))=(str_arg(src),str_arg(dst))else{return false;};
    expected>0&&stage(Path::new(src),Path::new(dst),expected as u64,consume).is_ok()
}
#[no_mangle]pub unsafe extern "C" fn nw_offline_remove(dir:*const c_char,id:*const c_char)->bool{
    let(Some(dir),Some(id))=(str_arg(dir),str_arg(id))else{return false;};
    remove(Path::new(dir),id)
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn file_lifecycle_and_boundaries(){
        let root=std::env::temp_dir().join(format!("nw-offline-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let dir=root.join("a".repeat(64));fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("track.json"),b"{\"id\":\"track\"}").unwrap();
        fs::write(root.join("source"),[0u8;300]).unwrap();
        assert_eq!(scan(&root,true),vec![dir.join("track.json")]);
        assert_eq!(metadata(&dir.join("track.json")).unwrap(),b"{\"id\":\"track\"}");
        assert!(copy(&root.join("source"),&dir.join("track.m4a"),300).is_ok());
        assert!(copy(&root.join("source"),&dir.join("track.m4a"),300).is_err());
        assert!(!remove(&dir,"../source"));assert!(root.join("source").exists());
        assert!(remove(&dir,"track"));assert!(scan(&root,true).is_empty());
        assert!(stage(&root.join("source"),&dir.join("moved.m4a"),300,true).is_ok());
        assert!(!root.join("source").exists());
        assert_eq!(fs::metadata(dir.join("moved.m4a")).unwrap().len(),300);
        assert!(stage(&dir.join("moved.m4a"),&dir.join("copied.m4a"),300,false).is_ok());
        assert!(dir.join("moved.m4a").exists());
        fs::remove_dir_all(root).unwrap();
    }
}

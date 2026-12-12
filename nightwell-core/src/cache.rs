
use std::ffi::{c_char,c_int,c_void,CStr,CString};
use std::ptr::{null,null_mut};
type DbPtr=*mut c_void;
type StmtPtr=*mut c_void;
const OK:c_int=0; const ROW:c_int=100; const DONE:c_int=101;
#[link(name="sqlite3")]
extern "C" {
    fn sqlite3_open_v2(path:*const c_char,db:*mut DbPtr,flags:c_int,vfs:*const c_char)->c_int;
    fn sqlite3_close(db:DbPtr)->c_int;
    fn sqlite3_busy_timeout(db:DbPtr,ms:c_int)->c_int;
    fn sqlite3_exec(db:DbPtr,sql:*const c_char,callback:*const c_void,arg:*mut c_void,error:*mut *mut c_char)->c_int;
    fn sqlite3_prepare_v2(db:DbPtr,sql:*const c_char,len:c_int,stmt:*mut StmtPtr,tail:*mut *const c_char)->c_int;
    fn sqlite3_finalize(stmt:StmtPtr)->c_int;
    fn sqlite3_bind_text(stmt:StmtPtr,index:c_int,text:*const c_char,len:c_int,destroy:Option<extern "C" fn(*mut c_void)>)->c_int;
    fn sqlite3_bind_blob(stmt:StmtPtr,index:c_int,blob:*const c_void,len:c_int,destroy:Option<extern "C" fn(*mut c_void)>)->c_int;
    fn sqlite3_bind_double(stmt:StmtPtr,index:c_int,value:f64)->c_int;
    fn sqlite3_step(stmt:StmtPtr)->c_int;
    fn sqlite3_column_bytes(stmt:StmtPtr,column:c_int)->c_int;
    fn sqlite3_column_blob(stmt:StmtPtr,column:c_int)->*const c_void;
}
struct Db(DbPtr);
impl Drop for Db {fn drop(&mut self){unsafe{sqlite3_close(self.0);}}}
struct Stmt(StmtPtr);
impl Drop for Stmt {fn drop(&mut self){unsafe{sqlite3_finalize(self.0);}}}
impl Db {
    fn open(path:&CStr)->Option<Self>{
        let mut p=null_mut();
        let status=unsafe{sqlite3_open_v2(path.as_ptr(),&mut p,2|4|0x10000,null())};
        if p.is_null(){return None;}
        let db=Self(p);
        if status!=OK{return None;}
        unsafe{sqlite3_busy_timeout(db.0,1500);}
        db.exec(c"CREATE TABLE IF NOT EXISTS snapshot (key TEXT PRIMARY KEY NOT NULL, payload BLOB NOT NULL, updated REAL NOT NULL)").then_some(db)
    }
    fn exec(&self,sql:&CStr)->bool{unsafe{sqlite3_exec(self.0,sql.as_ptr(),null(),null_mut(),null_mut())==OK}}
    fn stmt(&self,sql:&CStr)->Option<Stmt>{
        let mut p=null_mut();
        let status=unsafe{sqlite3_prepare_v2(self.0,sql.as_ptr(),-1,&mut p,null_mut())};
        if p.is_null(){return None;}
        let stmt=Stmt(p);(status==OK).then_some(stmt)
    }
}
impl Stmt {
    fn key(&self,key:&CStr)->bool{
        // SQLITE_STATIC: the caller's C string outlives the statement.
        unsafe{sqlite3_bind_text(self.0,1,key.as_ptr(),-1,None)==OK}
    }
}
fn read(path:&CStr,key:&CStr,limit:usize)->Option<Vec<u8>>{
    let db=Db::open(path)?;
    let stmt=db.stmt(c"SELECT payload FROM snapshot WHERE key = ?")?;
    if !stmt.key(key)||unsafe{sqlite3_step(stmt.0)}!=ROW{return None;}
    let n=unsafe{sqlite3_column_bytes(stmt.0,0)};
    if n<=0||n as usize>limit{return None;}
    let p=unsafe{sqlite3_column_blob(stmt.0,0)};
    if p.is_null(){return None;}
    Some(unsafe{std::slice::from_raw_parts(p.cast::<u8>(),n as usize)}.to_vec())
}
fn write(path:&CStr,key:&CStr,data:&[u8],limit:usize,entries:usize,total:usize,now:f64)->bool{
    if data.is_empty()||data.len()>limit||data.len()>c_int::MAX as usize||!now.is_finite(){return false;}
    let Some(db)=Db::open(path)else{return false;};
    if !db.exec(c"BEGIN IMMEDIATE"){return false;}
    let success=(||{
        let Some(stmt)=db.stmt(c"INSERT OR REPLACE INTO snapshot(key,payload,updated) VALUES(?,?,?)")else{return false;};
        let ok=stmt.key(key)&&unsafe{
            sqlite3_bind_blob(stmt.0,2,data.as_ptr().cast(),data.len() as c_int,None)==OK&&
            sqlite3_bind_double(stmt.0,3,now)==OK&&sqlite3_step(stmt.0)==DONE
        };
        drop(stmt);if !ok{return false;}
        let a=CString::new(format!("DELETE FROM snapshot WHERE key NOT IN (SELECT key FROM snapshot ORDER BY updated DESC LIMIT {entries})")).unwrap();
        let b=CString::new(format!("DELETE FROM snapshot WHERE key IN (SELECT key FROM (SELECT key,SUM(length(payload)) OVER (ORDER BY updated DESC,key) AS running_total FROM snapshot) WHERE running_total > {total})")).unwrap();
        db.exec(&a)&&db.exec(&b)&&db.exec(c"COMMIT")
    })();
    if !success{db.exec(c"ROLLBACK");}success
}
fn remove(path:&CStr,key:&CStr)->bool{
    let Some(db)=Db::open(path)else{return false;};
    let Some(stmt)=db.stmt(c"DELETE FROM snapshot WHERE key = ?")else{return false;};
    stmt.key(key)&&unsafe{sqlite3_step(stmt.0)==DONE}
}
/// Returned allocation belongs to the caller until nw_cache_free(pointer,length).
#[no_mangle]pub unsafe extern "C" fn nw_cache_read(path:*const c_char,key:*const c_char,limit:usize,length:*mut usize)->*mut u8{
    if length.is_null(){return null_mut();}
    *length=0;
    if path.is_null()||key.is_null(){return null_mut();}
    let Some(bytes)=read(CStr::from_ptr(path),CStr::from_ptr(key),limit)else{return null_mut();};
    *length=bytes.len();
    Box::into_raw(bytes.into_boxed_slice()) as *mut u8
}
#[no_mangle]pub unsafe extern "C" fn nw_cache_free(data:*mut u8,length:usize){
    if !data.is_null(){drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(data,length)));}
}
#[no_mangle]pub unsafe extern "C" fn nw_cache_write(path:*const c_char,key:*const c_char,data:*const u8,length:usize,limit:usize,entries:usize,total:usize,now:f64)->bool{
    if path.is_null()||key.is_null()||data.is_null()||length==0||length>limit||length>c_int::MAX as usize{return false;}
    write(CStr::from_ptr(path),CStr::from_ptr(key),std::slice::from_raw_parts(data,length),limit,entries,total,now)
}
#[no_mangle]pub unsafe extern "C" fn nw_cache_remove(path:*const c_char,key:*const c_char)->bool{
    !path.is_null()&&!key.is_null()&&remove(CStr::from_ptr(path),CStr::from_ptr(key))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn existing_schema_and_limits(){
        let path=std::env::temp_dir().join(format!("nw-cache-rust-{}-{}.sqlite",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let p=CString::new(path.to_string_lossy().as_bytes()).unwrap();
        assert!(write(&p,c"owner1",b"old",4,2,8,1.0));
        assert!(write(&p,c"owner2",b"new",4,2,8,2.0));
        assert_eq!(read(&p,c"owner1",4),Some(b"old".to_vec()));
        assert_eq!(read(&p,c"owner1",2),None);
        assert!(write(&p,c"owner3",b"last",4,2,8,3.0));
        assert_eq!(read(&p,c"owner1",4),None);
        assert!(!write(&p,c"owner2",b"oversize",4,2,8,4.0));
        assert!(remove(&p,c"owner2"));assert_eq!(read(&p,c"owner2",4),None);
        let _=std::fs::remove_file(path);
    }
}

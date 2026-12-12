//! Per-account persistence under the existing hashed library directory.
use super::{Catalog,Match,Mode,Session,Track};
use serde::{Deserialize,Serialize};
use serde_json::Value;
use std::{collections::HashMap,fs,io,path::Path,sync::{Mutex,atomic::{AtomicBool,Ordering}}};

const MAX_CACHE:u64=64*1024*1024;
const MAX_DRAFT:u64=12*1024*1024;
static CACHE_WRITE:Mutex<()>=Mutex::new(());
#[derive(Serialize,Deserialize)]
pub struct Cache {pub revision:String,pub tracks:Vec<Track>}
fn read<T:serde::de::DeserializeOwned>(path:&Path,limit:u64)->Option<T>{
 let file=fs::File::open(path).ok()?;
 if file.metadata().ok()?.len()>limit{return None;}
 serde_json::from_reader(file).ok()
}
fn valid_revision(s:&str)->bool{!s.is_empty()&&s.len()<=256&&!s.chars().any(|c|c.is_control()||c.is_whitespace())}
pub fn revision(dir:&Path)->String{
 let path=dir.join("transfer-revision");
 if !dir.join("transfer-catalog.json").is_file()||!fs::metadata(&path).is_ok_and(|m|m.len()<=256){return String::new();}
 fs::read_to_string(path).ok().filter(|s|valid_revision(s)).unwrap_or_default()
}
pub fn apply(cached:Option<Cache>,page:Catalog,requested:&str)->Option<Cache>{
 if page.schema!=2||!valid_revision(&page.revision){return None;}
 let mut rows:HashMap<String,Track>=if page.full{HashMap::new()}else{
  let old=cached.filter(|c|!requested.is_empty()&&c.revision==requested)?;
  old.tracks.into_iter().map(|t|(t.id.clone(),t)).collect()
 };
 for id in page.removed{rows.remove(&id);}
 for t in page.tracks{if !t.id.is_empty()&&!crate::offline::local(&t.id){rows.insert(t.id.clone(),t);}}
 let mut tracks:Vec<_>=rows.into_values().collect();tracks.sort_by(|a,b|a.id.cmp(&b.id));
 Some(Cache{revision:page.revision,tracks})
}
pub fn merge(dir:&Path,page:Catalog,requested:&str,cancel:&AtomicBool)->Option<Cache>{
 let cached=if page.full{None}else{read(&dir.join("transfer-catalog.json"),MAX_CACHE)};
 let cache=apply(cached,page,requested)?;
 if !cancel.load(Ordering::Relaxed){
  if let Ok(_lock)=CACHE_WRITE.lock(){
   if !cancel.load(Ordering::Relaxed){
    if let Ok(bytes)=serde_json::to_vec(&cache){
     if bytes.len() as u64<=MAX_CACHE&&crate::library::atomic(&dir.join("transfer-catalog.json"),&bytes).is_ok(){
      let _=crate::library::atomic(&dir.join("transfer-revision"),cache.revision.as_bytes());
     }
    }
   }
  }
 }
 Some(cache)
}
#[derive(Clone,Serialize,Deserialize)]
pub struct History{pub request_id:String,pub name:String,pub total:usize,pub matched:usize,pub saved:Option<String>}
#[derive(Serialize,Deserialize)]
struct Row{source:Track,found:Option<Track>,method:String,ambiguous:bool}
#[derive(Serialize,Deserialize)]
struct Draft{
 name:String,input:String,mode:Mode,neural:bool,initialized:bool,request_id:String,rows:Vec<Row>,
 commit:Option<Value>,saved:Option<String>,history:Vec<History>,
}
fn method(s:&str)->&'static str{match s{"exact"=>"exact","isrc"=>"isrc","neural"=>"neural","metadata"=>"metadata","manual"=>"manual","skipped"=>"skipped",_=>""}}
impl Session{
 pub fn restore(dir:&Path)->Self{
  let Some(d)=read::<Draft>(&dir.join("transfer-draft.json"),MAX_DRAFT)else{return Self::default();};
  if d.input.len()>1024*1024||d.rows.len()>1000{return Self::default();}
  let count=d.rows.iter().filter(|r|r.found.is_some()).count();let total=d.rows.len();
  let message=if d.saved.is_some(){"Плейлист сохранён".into()}else if d.commit.is_some(){"Сохранение не подтверждено. Повтори тот же запрос.".into()}else if total>0{format!("Восстановлен черновик: {count} из {total}")}else{"Восстановлен список треков".into()};
  let rows=d.rows.into_iter().map(|r|Match{source:r.source,found:r.found,method:method(&r.method),ambiguous:r.ambiguous}).collect();
  Self{name:d.name,input:d.input,mode:d.mode,neural:d.neural,initialized:d.initialized,request_id:d.request_id,results:rows,progress:total,total,commit:d.commit,saved:d.saved,history:d.history.into_iter().take(10).collect(),message,..Self::default()}
 }
 pub fn persist(&mut self,dir:&Path)->io::Result<()>{
  if self.input.len()>1024*1024||self.results.len()>1000{return Err(io::ErrorKind::InvalidData.into());}
  if !self.request_id.is_empty()&&!self.results.is_empty(){
   let item=History{request_id:self.request_id.clone(),name:self.name.clone(),total:self.results.len(),matched:self.results.iter().filter(|r|r.found.is_some()).count(),saved:self.saved.clone()};
   self.history.retain(|r|r.request_id!=item.request_id);self.history.insert(0,item);self.history.truncate(10);
  }
  let d=Draft{name:self.name.clone(),input:self.input.clone(),mode:self.mode,neural:self.neural,initialized:self.initialized,request_id:self.request_id.clone(),rows:self.results.iter().map(|r|Row{source:r.source.clone(),found:r.found.clone(),method:r.method.into(),ambiguous:r.ambiguous}).collect(),commit:self.commit.clone(),saved:self.saved.clone(),history:self.history.clone()};
  let bytes=serde_json::to_vec(&d)?;
  if bytes.len() as u64>MAX_DRAFT{return Err(io::ErrorKind::InvalidData.into());}
  if bytes!=self.persisted{crate::library::atomic(&dir.join("transfer-draft.json"),&bytes)?;self.persisted=bytes;}
  Ok(())
 }
}
#[cfg(test)]
mod tests{
 use super::*;
 fn t(id:&str)->Track{Track{id:id.into(),title:id.into(),artist:"a".into(),..Default::default()}}
 #[test]fn delta_updates_removes_and_rejects_wrong_base(){
  let old=||Cache{revision:"a".into(),tracks:vec![t("1"),t("2")]};
  let page=||Catalog{schema:2,revision:"b".into(),full:false,tracks:vec![t("3")],removed:vec!["1".into()]};
  assert!(apply(Some(old()),page(),"wrong").is_none());
  assert!(apply(None,page(),"a").is_none());
  let c=apply(Some(old()),page(),"a").unwrap();
  assert_eq!(c.revision,"b");assert_eq!(c.tracks.iter().map(|t|t.id.as_str()).collect::<Vec<_>>(),vec!["2","3"]);
 }
 #[test]fn draft_retains_commit_and_scopes_history(){
  let dir=std::env::temp_dir().join(format!("nw-transfer-test-{}",std::process::id()));
  let _=fs::remove_dir_all(&dir);fs::create_dir_all(&dir).unwrap();
  let mut s=Session{name:"Test".into(),request_id:"same-id".into(),results:vec![Match{source:t("a"),found:Some(t("1")),method:"exact",ambiguous:false}],commit:Some(serde_json::json!({"request_id":"same-id","track_ids":["1"]})),..Default::default()};
  s.persist(&dir).unwrap();let restored=Session::restore(&dir);
  assert_eq!(restored.commit,s.commit);assert_eq!(restored.history.len(),1);assert!(!restored.busy);assert_eq!(restored.results[0].method,"exact");
  assert!(Session::restore(&dir.join("another-account")).history.is_empty());fs::remove_dir_all(dir).unwrap();
 }
}

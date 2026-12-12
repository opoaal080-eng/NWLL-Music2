use super::*;
use crate::transfer::{self,Update};
use std::sync::{Arc,atomic::{AtomicBool,Ordering}};
impl App{
 pub(super) unsafe fn transfer_start(&mut self){
  let s=&mut self.db.session.transfer;
  if !self.connected||s.busy||s.commit.is_some()||s.input.trim().is_empty(){return;}
  if s.input.len()>1024*1024{s.message="Максимальный размер 1 МБ".into();return;}
  s.serial=s.serial.wrapping_add(1);s.request_id=uuid();s.results.clear();s.progress=0;s.total=0;s.saved=None;s.busy=true;s.message="Загружаем каталог Local-First…".into();
  self.get(Job::TransferCatalog(s.serial));
 }
 pub(super) fn transfer_cancel(&mut self){
  let s=&mut self.db.session.transfer;
  if s.commit.is_some(){return;}
  if let Some(c)=s.cancel.take(){c.store(true,Ordering::Relaxed);}
  s.worker=None;s.busy=false;s.serial=s.serial.wrapping_add(1);s.message="Поиск остановлен".into();
 }
 pub(super) unsafe fn transfer_commit(&mut self){
  let s=&mut self.db.session.transfer;
  if !self.connected||s.busy||s.saved.is_some(){return;}
  if s.commit.is_none(){
   let name=s.name.trim();if name.is_empty()||name.chars().count()>80{s.message="Укажи название до 80 символов".into();return;}
   let mut seen=HashSet::new();let ids:Vec<_>=s.results.iter().filter_map(|r|r.found.as_ref()).map(|t|t.id.clone()).filter(|id|seen.insert(id.clone())).collect();
   if ids.is_empty(){return;}
   s.commit=Some(json!({"name":name,"request_id":s.request_id,"track_ids":ids}));
  }
  s.busy=true;s.message="Сохраняем плейлист…".into();let body=s.commit.clone().unwrap();
  self.send(Job::TransferCommit(s.serial),body);
 }
 pub(super) fn poll_transfer(&mut self)->bool{
  let s=&mut self.db.session.transfer;
  let Some(rx)=&s.worker else{return false;};
  let mut changed=false;
  while let Ok(update)=rx.try_recv(){changed=true;match update{
   Update::Progress(p,t)=>{s.progress=p;s.total=t;s.message=format!("Поиск: {p} из {t}");},
   Update::Done(rows)=>{s.results=rows;s.progress=s.results.len();s.total=s.progress;s.busy=false;s.message=format!("Найдено {} из {}",s.results.iter().filter(|r|r.found.is_some()).count(),s.total);s.worker=None;s.cancel=None;break;},
   Update::Error(e)=>{s.message=e;s.busy=false;s.worker=None;s.cancel=None;break;}
  }}
  changed&&self.page==Page::Transfer
 }
 pub(super) unsafe fn receive_transfer(&mut self,job:Job,status:isize,v:Value)->bool{
  let s=&mut self.db.session.transfer;
  let serial=match job{Job::TransferCatalog(n)|Job::TransferCommit(n)=>n,_=>return false;};
  if serial!=s.serial||!s.busy{return false;}
  if status!=200&&status!=201||v["ok"]==false{
   s.busy=false;s.message=if status==404{"Нужно обновление Local-First Transfer 2.0 на сервере".into()}else{v["error"].as_str().unwrap_or("Не удалось выполнить перенос").into()};return self.page==Page::Transfer;
  }
  match job{
   Job::TransferCatalog(_)=>{
    let input=s.input.clone();let mode=s.mode;let neural=s.neural;
    let cancel=Arc::new(AtomicBool::new(false));let token=cancel.clone();let(tx,rx)=channel();
    s.cancel=Some(cancel);s.worker=Some(rx);s.message="Индексируем каталог на устройстве…".into();
    let spawned=std::thread::Builder::new().name("transfer-local".into()).spawn(move||{
     let result=(||->Result<(),String>{
      let originals=transfer::prepare(&input)?;
      let catalog:transfer::Catalog=serde_json::from_value(v).map_err(|_|"Неверный каталог".to_owned())?;
      if catalog.schema!=2||catalog.revision.is_empty()||!catalog.full{return Err("Нужен полный каталог версии 2".into());}
      let total=originals.len();let index=transfer::Index::new(catalog.tracks,&token);
      let mut matches=Vec::new();
      for t in originals{if token.load(Ordering::Relaxed){return Ok(());}matches.push(index.find(t,mode,neural,&token));if matches.len()%10==0||matches.len()==total{let _=tx.send(Update::Progress(matches.len(),total));}}
      let _=tx.send(Update::Done(matches));Ok(())
     })();if let Err(e)=result{let _=tx.send(Update::Error(e));}
    });
    if spawned.is_err(){s.busy=false;s.worker=None;s.cancel=None;s.message="Не удалось запустить локальный поиск".into();}
   }
   Job::TransferCommit(_)=>{
    s.busy=false;
    if let Ok(result)=serde_json::from_value::<transfer::Commit>(v){
     if result.id.is_empty(){s.message="Сервер не вернул идентификатор плейлиста".into();return true;}
     let rejected:HashSet<_>=result.rejected.into_iter().collect();
     for r in &mut s.results{if r.found.as_ref().is_some_and(|t|rejected.contains(&t.id)){r.found=None;}}
     s.saved=Some(result.id);s.message=format!("Плейлист готов. Добавлено: {}",result.saved);
     self.get(Job::Lists);
    }else{s.message="Не удалось подтвердить сохранение. Можно повторить тот же запрос".into();}
   }
   _=>{}
  }self.page==Page::Transfer
 }
}

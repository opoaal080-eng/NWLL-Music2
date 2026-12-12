use super::*;
use crate::transfer::{self,Update};
use std::sync::{Arc,atomic::{AtomicBool,Ordering}};
impl App{
 pub(super) fn persist_transfer(&mut self)->bool{
  if self.account.is_empty(){return false;}
  self.db.session.transfer.persist(&self.dir).is_ok()
 }
 pub(super) unsafe fn capture_transfer(&mut self){
  if self.page!=Page::Transfer||self.inputs.len()<2||self.db.session.transfer.busy||self.db.session.transfer.commit.is_some(){return;}
  let name=self.input(0);let input=self.input(1);
  let s=&mut self.db.session.transfer;
  if s.input!=input{ s.results.clear();s.request_id.clear();s.progress=0;s.total=0;s.manual=None;s.options.clear();s.attempted.clear();s.message.clear(); }
  s.name=name;s.input=input;
 }
 pub(super) unsafe fn transfer_start(&mut self){
  let s=&mut self.db.session.transfer;
  if !self.connected||s.busy||s.commit.is_some()||s.input.trim().is_empty(){return;}
  if s.input.len()>1024*1024{s.message="Максимальный размер 1 МБ".into();return;}
  s.remote=None;s.attempted.clear();s.manual=None;s.options.clear();s.serial=s.serial.wrapping_add(1);s.request_id=uuid();s.results.clear();s.progress=0;s.total=0;s.saved=None;s.busy=true;s.message="Загружаем каталог Local-First…".into();
  let serial=s.serial;
  self.persist_transfer();
  self.get(Job::TransferCatalog(serial,transfer::persistence::revision(&self.dir)));
 }
 pub(super) fn transfer_cancel(&mut self){
  let s=&mut self.db.session.transfer;
  if s.commit.is_some(){return;}
  if let Some(c)=s.cancel.take(){c.store(true,Ordering::Relaxed);}
  s.worker=None;s.remote=None;s.busy=false;s.serial=s.serial.wrapping_add(1);s.message="Поиск остановлен".into();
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
  let serial=s.serial;
  if !self.persist_transfer(){self.db.session.transfer.busy=false;self.db.session.transfer.message="Не удалось сохранить черновик. Запрос оплаты не отправлен".replace("Запрос оплаты","Запрос сохранения");return;}
  self.send(Job::TransferCommit(serial),body);
 }
 pub(super) unsafe fn poll_transfer(&mut self)->bool{
  let s=&mut self.db.session.transfer;
  let Some(rx)=&s.worker else{return false;};
  let mut changed=false;let mut persist=false;let mut full=false;
  while let Ok(update)=rx.try_recv(){changed=true;match update{
   Update::Progress(p,t)=>{s.progress=p;s.total=t;s.message=format!("Поиск: {p} из {t}");},
   Update::Done(rows)=>{persist=true;s.results=rows;s.progress=s.results.len();s.total=s.progress;s.busy=false;s.message=format!("Найдено {} из {}",s.results.iter().filter(|r|r.found.is_some()).count(),s.total);s.worker=None;s.cancel=None;break;},
   Update::Error(e)=>{s.message=e;s.busy=false;s.worker=None;s.cancel=None;s.remote=None;break;},
   Update::FullRequired=>{s.worker=None;s.cancel=None;s.message="Обновляем полный каталог…".into();full=true;break;},
   Update::Remote(index,result,complete)=>{
    persist=true;
    s.worker=None;s.cancel=None;
    if let Some(batch)=s.remote.as_mut(){
     if let Some(mut found)=s.results.get_mut(index){
      if complete || matches!(result.method,"exact"|"isrc"){*found=result;}else{found.ambiguous|=result.ambiguous;}
     }
     batch.current=None;batch.done+=1;s.attempted.insert(index);
     s.message=format!("Дополнительный поиск: {} из {}",batch.done,batch.total);
    }break;
   }
  }}
  let serial=s.serial;
  if full{self.get(Job::TransferCatalog(serial,String::new()));}
  if persist{self.persist_transfer();}
  changed&&self.page==Page::Transfer
 }
 pub(super) fn transfer_retry(&mut self,manual:Option<usize>){
  let s=&mut self.db.session.transfer;
  if !self.connected||s.busy||s.commit.is_some(){return;}
  let rows:Vec<usize>=if let Some(i)=manual{
   if s.results.get(i).is_some_and(|r|r.found.is_none()){vec![i]}else{return;}
  }else{
   let eligible:Vec<_>=s.results.iter().enumerate().filter(|(_,r)|r.found.is_none()&&!r.ambiguous&&r.method!="skipped").map(|(i,_)|i).collect();
   if eligible.iter().all(|i|s.attempted.contains(i)){s.attempted.clear();}
   eligible.into_iter().filter(|i|!s.attempted.contains(i)).take(10).collect()
  };
  if rows.is_empty(){s.message="Нет треков для повторного поиска. Неоднозначные записи выбери вручную.".into();return;}
  s.serial=s.serial.wrapping_add(1);s.manual=manual;s.options.clear();s.remote=Some(transfer::remote::Batch::new(rows,manual.is_some()));s.busy=true;s.message="Дополнительный поиск в источниках…".into();
 }
 pub(super) fn transfer_choose(&mut self,index:usize,id:String){
  let s=&mut self.db.session.transfer;
  if s.busy||s.commit.is_some()||s.manual!=Some(index){return;}
  if let Some(t)=s.options.iter().find(|t|t.id==id).cloned(){
   if let Some(r)=s.results.get_mut(index){r.found=Some(t);r.method="manual";r.ambiguous=false;}
   s.options.clear();s.manual=None;s.message="Трек выбран вручную".into();
  }
 }
 pub(super) unsafe fn tick_transfer(&mut self)->bool{
  let s=&mut self.db.session.transfer;
  if !self.connected||s.worker.is_some(){return false;}
  let Some(batch)=s.remote.as_mut()else{return false;};
  if batch.current.is_none(){
   if let Some(i)=batch.remaining.pop_front(){
    if let Some(r)=s.results.get(i){batch.current=Some(transfer::remote::Search::new(i,&r.source,s.mode));}
   }else{
    s.remote=None;s.busy=false;s.message=if s.manual.is_some(){"Выбери подходящую запись".into()}else{format!("Найдено {} из {}",s.results.iter().filter(|r|r.found.is_some()).count(),s.results.len())};
    return self.page==Page::Transfer;
   }
  }
  let Some(search)=batch.current.as_mut()else{return false;};
  if search.waiting||Instant::now()<search.due{return false;}
  if search.exhausted(){
   let complete=search.complete&&search.provider>=2;
   let index=search.row;
   let mut tracks:Vec<_>=std::mem::take(&mut search.rows).into_values().collect();
   tracks.sort_by(|a,b|a.id.cmp(&b.id));
   if batch.manual{
    // Manual choices are explicit, not automatic fuzzy assignments.
    let source=&s.results[index].source;
    let q=crate::search::Query::new(&format!("{} {}",source.artist,source.title));
    tracks.sort_by_key(|t|std::cmp::Reverse(q.score(&t.title,&t.artist)));
    tracks.truncate(20);s.options=tracks;batch.current=None;batch.done+=1;
    return self.page==Page::Transfer;
   }
   let source=s.results[index].source.clone();let mode=s.mode;let neural=s.neural;
   let cancel=Arc::new(AtomicBool::new(false));let token=cancel.clone();let(tx,rx)=channel();
   s.worker=Some(rx);s.cancel=Some(cancel);
   let spawn=std::thread::Builder::new().name("transfer-remote".into()).spawn(move||{
    let catalog=transfer::Index::new(tracks,&token);
    let result=catalog.find(source,mode,neural,&token);
    let _=tx.send(Update::Remote(index,result,complete));
   });
   if spawn.is_err(){s.worker=None;s.cancel=None;s.remote=None;s.busy=false;s.message="Не удалось проверить результаты".into();return true;}
   return false;
  }
  search.waiting=true;search.calls+=1;search.attempts+=1;
  let job=Job::TransferProvider(s.serial,search.row,search.provider,search.query,search.queries[search.query].clone());
  self.get(job);false
 }
 pub(super) fn transfer_provider_reply(&mut self,job:Job,status:isize,v:Value)->bool{
  let Job::TransferProvider(serial,row,provider,query,_)=job else{return false;};
  let s=&mut self.db.session.transfer;
  if serial!=s.serial||!s.busy{return false;}
  let Some(search)=s.remote.as_mut().and_then(|b|b.current.as_mut())else{return false;};
  if search.row!=row||search.provider!=provider||search.query!=query||!search.waiting{return false;}
  let parsed=serde_json::from_value::<Vec<Track>>(v["tracks"].clone());
  let pending=status==202||v["search_pending"]==true;
  let ok=(200..300).contains(&status)&&(parsed.is_ok()||pending)&&v["ok"]!=false;
  search.receive(parsed.unwrap_or_default(),pending,ok,v["search_retry_after"].as_f64().unwrap_or(1.5));
  false
 }
 pub(super) unsafe fn receive_transfer(&mut self,job:Job,status:isize,v:Value)->bool{
  let s=&mut self.db.session.transfer;
  let serial=match &job{Job::TransferCatalog(n,_)|Job::TransferCommit(n)=>*n,_=>return false,};
  if serial!=s.serial||!s.busy{return false;}
  if status!=200&&status!=201||v["ok"]==false{
   s.busy=false;s.message=if status==404{"Нужно обновление Local-First Transfer 2.0 на сервере".into()}else{v["error"].as_str().unwrap_or("Не удалось выполнить перенос").into()};return self.page==Page::Transfer;
  }
  match job{
   Job::TransferCatalog(_,revision)=>{
    let dir=self.dir.clone();
    let input=s.input.clone();let mode=s.mode;let neural=s.neural;
    let cancel=Arc::new(AtomicBool::new(false));let token=cancel.clone();let(tx,rx)=channel();
    s.cancel=Some(cancel);s.worker=Some(rx);s.message="Индексируем каталог на устройстве…".into();
    let spawned=std::thread::Builder::new().name("transfer-local".into()).spawn(move||{
     let result=(||->Result<(),String>{
      let originals=transfer::prepare(&input)?;
      let catalog:transfer::Catalog=serde_json::from_value(v).map_err(|_|"Неверный каталог".to_owned())?;
      let Some(cache)=transfer::persistence::merge(&dir,catalog,&revision,&token)else{if !revision.is_empty(){let _=tx.send(Update::FullRequired);return Ok(());}return Err("Неверная версия каталога".into());};
      let total=originals.len();let index=transfer::Index::new(cache.tracks,&token);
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
     self.persist_transfer();
     self.get(Job::Lists);
    }else{s.message="Не удалось подтвердить сохранение. Можно повторить тот же запрос".into();}
   }
   _=>{}
  }self.page==Page::Transfer
 }
}

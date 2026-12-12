use super::*;
impl Draw<'_>{
 pub(super) fn transfer(&mut self){
  let s=&self.m.db.session.transfer;
  self.heading("Перенос плейлистов");
  self.caption("Поиск и нейросеть работают на устройстве.");
  if !s.busy&&s.commit.is_none()&&s.saved.is_none(){
   self.field("music.note.list","Название плейлиста",&s.name,false,None);
   self.heading("Список треков");
   self.caption("Исполнитель — Название, CSV или JSON");
   let y=self.y;
   self.panel([18.,y,self.w-36.,150.],16.,GLASS,0xffffff25);
   self.node([26.,y+6.,self.w-52.,138.],Item::Input("Список треков",s.input.clone(),false));
   self.y+=162.;
   for mode in [crate::transfer::Mode::Safe,crate::transfer::Mode::Balanced,crate::transfer::Mode::Wide]{self.entry(if s.mode==mode{"checkmark.circle.fill"}else{"circle"},mode.label(),"",TransferMode(mode));}
   self.toggle_row("Нейросетевой поиск",!s.initialized||s.neural,TransferNeural);
   if self.m.connected{self.primary("Найти треки",TransferStart);}
  }
  if !s.message.is_empty(){self.caption(&s.message);}
  if !s.busy&&s.commit.is_some()&&s.saved.is_none(){self.caption("Повторное сохранение использует исходный идентификатор запроса.");if self.m.connected&&s.results.iter().all(|r|r.found.is_none()){self.primary("Повторить сохранение",TransferSave);}}
  if s.busy&&s.commit.is_none(){self.primary("Остановить",TransferCancel);}
  if !s.busy&&!s.results.is_empty(){
   let count=s.results.iter().filter(|r|r.found.is_some()).count();
   self.heading(&format!("Найдено {count} из {}",s.results.len()));
   if count>0&&self.m.connected&&s.saved.is_none(){self.primary(if s.commit.is_some(){"Повторить сохранение"}else{"Сохранить плейлист"},TransferSave);}
   if s.commit.is_none() && self.m.connected && s.results.iter().any(|r|r.found.is_none()&&r.method!="skipped"){self.primary("Повторить ненайденные",TransferRetry);}
   for (index,r) in s.results.iter().enumerate().skip(self.m.offset).take(25){
    self.heading(&r.source.title);self.caption(&r.source.artist);
    if let Some(t)=&r.found{self.caption(&format!("✓ {} · {} · {}",t.title,t.artist,r.method));}
    else{
     self.caption(if r.method=="skipped"{"Пропущено вручную"}else if r.ambiguous{"Нужно уточнить запись"}else{"Не найдено"});
     if s.commit.is_none()&&self.m.connected{
      self.entry("magnifyingglass","Выбрать трек вручную","",TransferManual(index));
      self.entry("forward.end","Пропустить","",TransferSkip(index));
      if s.manual==Some(index){
       for t in s.options.iter().take(20){self.entry("music.note",&t.title,&t.artist,TransferChoose(index,t.id.clone()));}
       if s.options.is_empty(){self.caption("Варианты не найдены");}
      }
     }
    }
   }
   if self.m.offset>0{self.primary("Предыдущие",More(self.m.offset.saturating_sub(25)));}
   if self.m.offset+25<s.results.len(){self.primary("Следующие",More(self.m.offset+25));}
   if let Some(id)=&s.saved{self.entry("music.note.list","Открыть плейлист","",Go(List(id.clone())));self.entry("plus","Новый перенос","",TransferReset);}
  }
  if !s.busy&&!s.history.is_empty(){
   self.heading("История переносов");
   for h in &s.history{self.caption(&format!("{} · {} из {}",if h.name.is_empty(){"Без названия"}else{&h.name},h.matched,h.total));if let Some(id)=&h.saved{self.entry("music.note.list","Открыть плейлист","",Go(List(id.clone())));}}
  }
 }
}

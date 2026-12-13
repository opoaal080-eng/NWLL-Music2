use super::*;
impl Draw<'_>{
 pub(super) fn transfer(&mut self){
  let s=&self.m.db.session.transfer;
  self.text([20.,self.y,self.w-40.,46.],"Перенести музыку",32.,0.44,WHITE);self.y+=52.;
  self.text([20.,self.y,self.w-40.,66.],"Каталог и сопоставление работают на iPhone. Сервер получает только готовый плейлист.",14.,0.,SOFT);self.y+=76.;
  if !s.busy&&s.commit.is_none()&&s.saved.is_none(){
   self.field("music.note.list","Название плейлиста",&s.name,false,None);
   self.text([20.,self.y,self.w-40.,25.],"Способ переноса",14.,0.3,WHITE);self.y+=30.;
   let neural=!s.initialized||s.neural;
   self.feature_segments(&[("Обычный",!neural,TransferMethod(false)),("С нейросетью",neural,TransferMethod(true))]);
   self.text([20.,self.y,self.w-40.,54.],if neural{"Находит записи с опечатками и разным написанием имён. Проверяет исполнителя, версию и длительность."}else{"Быстрый локальный поиск совпадений. Меньше расходует заряд."},13.,0.,SOFT);self.y+=62.;
   self.feature_segments(&[("Точный",s.mode==crate::transfer::Mode::Safe,TransferMode(crate::transfer::Mode::Safe)),("Умный",s.mode==crate::transfer::Mode::Balanced,TransferMode(crate::transfer::Mode::Balanced)),("Максимальный",s.mode==crate::transfer::Mode::Wide,TransferMode(crate::transfer::Mode::Wide))]);
   self.text([20.,self.y,self.w-40.,54.],match s.mode{crate::transfer::Mode::Safe=>"Точный: строгое совпадение названия, исполнителя и длительности.",crate::transfer::Mode::Balanced=>"Умный: учитывает варианты написания и отсекает сомнительные записи.",crate::transfer::Mode::Wide=>"Максимальный: больше вариантов, неподтверждённые совпадения требуют проверки."},13.,0.,SOFT);self.y+=62.;
   let y=self.y;let f=[20.,y,self.w-40.,54.];
   self.panel(f,20.,GLASS,0xffffff25);self.symbol([28.,y,36.,54.],"doc.badge.plus",19.,WHITE);
   self.text([72.,y,self.w-100.,54.],if s.filename.is_empty(){"Выбрать JSON, CSV или TXT"}else{&s.filename},15.,0.24,WHITE);self.tap(f,PickTransferFile,"Выбрать файл");self.y+=66.;
   self.text([20.,self.y,self.w-40.,24.],"Или вставить список треков",13.,0.2,SOFT);self.y+=29.;
   let y=self.y;self.panel([20.,y,self.w-40.,110.],18.,GLASS,0xffffff25);
   self.node([28.,y+6.,self.w-56.,98.],Item::Input("Список треков",s.input.clone(),false));self.y+=122.;
   if self.m.connected{self.primary("Найти треки",TransferStart);}
  }
  if !s.message.is_empty() || s.total>0 {
   let y=self.y;let w=self.w;self.panel([20.,y,w-40.,115.],24.,GLASS,0xffffff18);
   self.text([34.,y+8.,w-68.,32.],&s.message,15.,0.3,WHITE);
   let ratio=if s.total>0{(s.progress as f64/s.total as f64).clamp(0.,1.)}else{0.};
   self.panel([34.,y+49.,w-68.,4.],2.,0xffffff22,0);
   if ratio>0.{self.panel([34.,y+49.,(w-68.)*ratio,4.],2.,WHITE,0);}
   self.text([34.,y+64.,(w-68.)/2.,36.],format!("Проверено {} / {}",s.progress,s.total),13.,0.2,SOFT);
   self.text([w/2.,y+64.,w/2.-34.,36.],format!("Найдено {}",s.results.iter().filter(|r|r.found.is_some()).count()),13.,0.3,WHITE);self.y+=127.;
  }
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

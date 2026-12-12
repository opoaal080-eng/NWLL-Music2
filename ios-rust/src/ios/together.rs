use super::*;
use crate::together::{self,Command,Room};

impl App {
    pub(super) fn together_taste_preview(&mut self){
        let s=&self.db.session.together;
        if s.busy||s.batch.is_some(){return;}
        let Some(room)=&s.room else{return;};
        let ranked=self.db.browse.ranked(30,now());
        let candidates=together::diverse(ranked.iter().chain(&self.db.likes)
            .filter_map(|id|self.db.tracks.get(id))
            .filter(|t|!self.db.profile.hidden.contains(&t.id)&&!self.db.profile.hidden_artists.contains(&crate::library::normalized(&t.artist))),&room.existing(),3);
        let s=&mut self.db.session.together;
        s.selected=candidates.iter().cloned().collect();
        s.candidates=candidates;
        s.rhythm_notice=if s.candidates.is_empty(){"Новых любимых треков пока нет".into()}else{String::new()};
    }
    pub(super) unsafe fn together_taste_send(&mut self){
        let s=&self.db.session.together;
        if s.busy||s.batch.is_some(){return;}
        let wanted=s.candidates.iter().filter(|id|s.selected.contains(*id)).cloned().take(3).collect();
        self.together_start_batch(wanted);
    }
    pub(super) unsafe fn together_generate_rhythm(&mut self){
        let s=&mut self.db.session.together;
        if !self.connected||s.busy||s.batch.is_some(){return;}
        let Some(room)=s.room.as_ref().filter(|r|r.members.len()>=2) else{return;};
        let Some(query)=room.seed_query() else{s.rhythm_notice="Сначала добавь треки в комнату".into();return;};
        let code=room.code.clone();
        s.busy=true;s.rhythm_notice="Подбираем общий ритм…".into();
        self.get(Job::TogetherRhythm(code,query));
    }
    unsafe fn together_start_batch(&mut self,wanted:Vec<String>){
        let s=&mut self.db.session.together;
        if !self.connected||s.busy||s.batch.is_some(){return;}
        let Some(room)=&s.room else{return;};
        let existing=room.existing();
        let mut seen=HashSet::new();
        let wanted:Vec<_>=wanted.into_iter().filter(|id|together::track_ok(id)&&!existing.contains(id)&&seen.insert(id.clone())).take(10).collect();
        if wanted.is_empty(){s.rhythm_notice="Новых треков не найдено".into();return;}
        s.batch=Some(together::Batch::new(wanted));
        s.rhythm_notice="Добавляем треки…".into();
        self.together_batch_next();
    }
    unsafe fn together_batch_next(&mut self){
        let s=&mut self.db.session.together;
        let Some(code)=s.code().map(str::to_owned) else{return;};
        let Some(batch)=&mut s.batch else{return;};
        s.busy=true;
        if let Some(id)=batch.remaining.pop_front(){
            self.send(Job::TogetherBatchAdd(code),json!({"track_id":id}));
        }else{
            self.get(Job::TogetherRead(code));
        }
    }
    pub(super) unsafe fn tick_together(&mut self) {
        let s=&mut self.db.session.together;
        if !self.connected || s.busy || s.applying {return;}
        let Some(code)=s.code().map(str::to_owned) else{return;};
        if let Some(cmd)=s.queued.take() {
            if let Some(body)=cmd.body() {s.busy=true;self.send(Job::TogetherCommand(code),body);return;}
        }
        if s.next_poll.is_none_or(|t|Instant::now()>=t) {
            s.busy=true;s.next_poll=Some(Instant::now()+Duration::from_millis(1500));
            self.get(Job::TogetherRead(code));
        }
    }
    pub(super) unsafe fn together_command(&mut self, command:Command) {
        if !self.connected {self.notice="Нет подключения к комнате".into();return;}
        let s=&mut self.db.session.together;
        let Some(code)=s.code().map(str::to_owned) else{return;};
        let Some(body)=command.body() else{return;};
        if s.busy {
            // Coalesce drag/seek events; other actions can be repeated after the request finishes.
            if matches!(command,Command::Seek(_)) {s.queued=Some(command);}
            else {self.notice="Комната обновляется".into();}
            return;
        }
        s.busy=true;
        self.send(Job::TogetherCommand(code),body);
    }
    pub(super) unsafe fn together_add(&mut self,id:String) {
        let s=&mut self.db.session.together;
        if !self.connected || s.busy || !together::track_ok(&id){return;}
        if let Some(code)=s.code().map(str::to_owned){
            s.busy=true;self.send(Job::TogetherAdd(code),json!({"track_id":id}));
        }
    }
    pub(super) unsafe fn leave_together(&mut self) {
        let code=self.db.session.together.code().map(str::to_owned);
        self.db.session.together=Default::default();
        self.db.session.live=Default::default();
        if let Some(task)=self.live_stream.take(){let _:()=msg_send![&*task,cancel];}
        self.report(false);
        self.stop_audio();
        if let Some(code)=code{if self.connected{self.send(Job::TogetherLeave(code),json!({}));}}
        self.dirty=true;
    }
    unsafe fn apply_room(&mut self,room:Room)->bool {
        let old=self.db.session.together.room.as_ref();
        let changed=old.is_none_or(|r|r.track.as_ref().map(|t|&t.id)!=room.track.as_ref().map(|t|&t.id)
            ||r.playing!=room.playing||r.members.len()!=room.members.len()||r.allow_control!=room.allow_control
            ||!r.queue.iter().map(|t|&t.id).eq(room.queue.iter().map(|t|&t.id)));
        if old.is_some_and(|r|r.code!=room.code){return false;}
        let position=room.position();
        let playing=room.playing;
        let track=room.track.clone();
        let mut tracks=room.queue.clone();
        let s=&mut self.db.session.together;
        s.room=Some(room);
        s.applying=true;
        if let Some(track)=track {
            let id=track.id.clone();
            if !tracks.iter().any(|t|t.id==id){tracks.insert(0,track);}
            let mut ids=self.db.merge(tracks);
            ids.truncate(1000);
            if let Some(index)=ids.iter().position(|v|v==&id){
                let different=self.db.queue.current()!=Some(id.as_str());
                let at_end=self.db.session.together.at_end;
                if different {
                    self.report(false);
                    self.db.queue.start(&ids,index,false);
                    self.db.queue.repeat=0;self.db.queue.shuffle=false;self.db.queue.smart_shuffle=false;
                    self.db.queue.position=position;
                    self.db.session.together.at_end=false;
                    self.start_at(None,playing);
                } else {
                    if self.db.queue.ids!=ids{
                        self.db.queue.ids=ids;self.db.queue.index=index;self.db.queue.manual.clear();
                    }
                    // Wait at natural track end for a new server track; every guest must not issue next.
                    if at_end && position+3.<self.duration(){self.db.session.together.at_end=false;}
                    if !self.db.session.together.at_end{
                        if self.player.time().is_none(){
                            self.db.queue.position=position;self.start_at(None,playing);
                        }else{
                            if (self.db.queue.position-position).abs()>1.5{self.reposition(position);}
                            if self.player.playing!=playing{self.toggle();}
                        }
                    }
                }
            }
        }else if self.player.playing{
            self.toggle();
        }
        self.db.session.together.applying=false;
        self.dirty=true;
        changed
    }
    pub(super) unsafe fn receive_together(&mut self,job:Job,status:isize,v:Value)->bool{
        if matches!(job,Job::TogetherLeave(_)){
            if !(200..300).contains(&status){self.notice="Выход выполнен на устройстве, сервер не подтвердил его".into();return true;}
            return false;
        }
        let existing=self.db.session.together.code().map(str::to_owned);
        let expected=match &job{
            Job::TogetherRead(c)|Job::TogetherCommand(c)|Job::TogetherAdd(c)|Job::TogetherSettings(c)|Job::TogetherRhythm(c,_)|Job::TogetherBatchAdd(c)=>Some(c),
            _=>None,
        };
        if expected.is_some_and(|c|existing.as_ref()!=Some(c)){return false;}
        let s=&mut self.db.session.together;
        s.busy=false;
        s.next_poll=Some(Instant::now()+Duration::from_millis(1500));
        if !(200..300).contains(&status)||v["ok"]==false||status==202{
            s.error=v["error"].as_str().unwrap_or("Не удалось связаться с комнатой").into();
            if let Job::TogetherBatchAdd(code)=&job {
                if let Some(batch)=s.batch.as_mut(){batch.remaining.clear();}
                s.busy=true;
                self.get(Job::TogetherRead(code.clone()));
                return self.page==Page::Together;
            }
            if matches!(job,Job::TogetherRhythm(..)|Job::TogetherRead(_)) && s.batch.take().is_some(){
                s.rhythm_notice="Не удалось подтвердить добавление. Проверь общую очередь.".into();
            }else if matches!(job,Job::TogetherRhythm(..)){
                s.rhythm_notice="Не удалось получить общую подборку".into();
            }
            if matches!(status,403|404|410)&&matches!(job,Job::TogetherRead(_)){
                self.db.session.together=Default::default();self.stop_audio();
                self.notice="Комната недоступна".into();return true;
            }
            return self.page==Page::Together;
        }
        s.error.clear();
        match job{
            Job::TogetherRhythm(_,_)=>{
                let rows=serde_json::from_value::<Vec<Track>>(v["tracks"].clone()).unwrap_or_default();
                let Some(room)=&self.db.session.together.room else{return false;};
                let wanted=together::diverse(rows.iter().filter(|t|!self.db.profile.hidden.contains(&t.id)&&!self.db.profile.hidden_artists.contains(&crate::library::normalized(&t.artist))),&room.existing(),10);
                self.db.merge(rows);
                self.together_start_batch(wanted);
                self.page==Page::Together
            }
            Job::TogetherBatchAdd(_)=>{self.together_batch_next();self.page==Page::Together}
            Job::TogetherCreate|Job::TogetherJoin(_)|Job::TogetherRead(_)=>{
                let Ok(result)=serde_json::from_value::<together::Response>(v) else {self.db.session.together.error="Неверный ответ комнаты".into();self.db.session.together.batch=None;return self.page==Page::Together;};
                if !result.room.valid(){return false;}
                if let Job::TogetherJoin(ref code)|Job::TogetherRead(ref code)=job{if result.room.code!=*code{return false;}}
                let initial=if job==Job::TogetherCreate {s.initial_track.take()}else{None};
                if matches!(job,Job::TogetherCreate|Job::TogetherJoin(_)){
                    self.db.session.live=Default::default();
                    if let Some(task)=self.live_stream.take(){let _:()=msg_send![&*task,cancel];}
                    self.report(false);self.stop_audio();
                    self.autoplay_wave=false;self.db.session.browse.rhythm=None;
                }
                if let Some(batch)=self.db.session.together.batch.take(){
                    let verified=result.room.existing();
                    let count=batch.wanted.iter().filter(|id|verified.contains(*id)).count();
                    let s=&mut self.db.session.together;
                    s.rhythm_notice=format!("В общей очереди: {} из {}",count,batch.wanted.len());
                    s.selected.clear();
                    s.candidates.retain(|id|!verified.contains(id));
                }
                let changed=self.apply_room(result.room);
                if let Some(id)=initial{self.together_command(Command::Track(id));}
                changed||self.page==Page::Together
            }
            Job::TogetherCommand(code)|Job::TogetherAdd(code)|Job::TogetherSettings(code)=>{
                self.db.session.together.busy=true;
                self.get(Job::TogetherRead(code));
                false
            }
            _=>false,
        }
    }
}

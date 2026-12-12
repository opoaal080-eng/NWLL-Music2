use super::*;
use crate::together::{self,Command,Room};

impl App {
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
            Job::TogetherRead(c)|Job::TogetherCommand(c)|Job::TogetherAdd(c)|Job::TogetherSettings(c)=>Some(c),
            _=>None,
        };
        if expected.is_some_and(|c|existing.as_ref()!=Some(c)){return false;}
        let s=&mut self.db.session.together;
        s.busy=false;
        s.next_poll=Some(Instant::now()+Duration::from_millis(1500));
        if !(200..300).contains(&status)||v["ok"]==false||status==202{
            s.error=v["error"].as_str().unwrap_or("Не удалось связаться с комнатой").into();
            if matches!(status,403|404|410)&&matches!(job,Job::TogetherRead(_)){
                self.db.session.together=Default::default();self.stop_audio();
                self.notice="Комната недоступна".into();return true;
            }
            return self.page==Page::Together;
        }
        s.error.clear();
        match job{
            Job::TogetherCreate|Job::TogetherJoin(_)|Job::TogetherRead(_)=>{
                let Ok(result)=serde_json::from_value::<together::Response>(v) else {self.db.session.together.error="Неверный ответ комнаты".into();return self.page==Page::Together;};
                if !result.room.valid(){return false;}
                if let Job::TogetherJoin(ref code)|Job::TogetherRead(ref code)=job{if result.room.code!=*code{return false;}}
                let initial=if job==Job::TogetherCreate {s.initial_track.take()}else{None};
                if matches!(job,Job::TogetherCreate|Job::TogetherJoin(_)){
                    self.db.session.live=Default::default();
                    if let Some(task)=self.live_stream.take(){let _:()=msg_send![&*task,cancel];}
                    self.report(false);self.stop_audio();
                    self.autoplay_wave=false;self.db.session.browse.rhythm=None;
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

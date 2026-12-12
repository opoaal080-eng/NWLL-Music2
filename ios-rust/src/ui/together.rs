use super::*;
use crate::together::Command as C;
impl Draw<'_>{
    pub(super) fn together(&mut self){
        let s=&self.m.db.session.together;
        self.heading("Музыка в синхроне с друзьями");
        self.caption("Пригласи друзей по ссылке или присоединись к комнате.");
        if !s.error.is_empty(){self.caption(&s.error);}
        let Some(room)=&s.room else{
            if s.busy {self.caption("Подключаемся…");return;}
            if !self.m.connected {self.caption("Нет подключения к серверу");return;}
            self.primary("Создать комнату",TogetherCreate);
            self.field("link","Ссылка или код комнаты",&s.invite,false,None);
            self.primary("Присоединиться",TogetherJoin);
            return;
        };
        self.heading(&format!("Участников: {}",room.members.len()));
        self.caption(&format!("Комната {}",room.code));
        self.entry("square.and.arrow.up","Пригласить по ссылке","",TogetherShare);
        self.entry("doc.on.doc","Скопировать приглашение","",TogetherCopy);
        if let Some(t)=&room.track{
            self.heading("Сейчас звучит");
            let y=self.y;
            self.cover([20.,y,58.,58.],&t.id,10.);
            self.text([90.,y,self.w-110.,30.],&t.title,16.,0.3,WHITE);
            self.text([90.,y+30.,self.w-110.,25.],&t.artist,13.,0.,SOFT);
            self.y+=70.;
        }
        let w=self.w;let y=self.y;let width=(w-36.)/3.;
        for (i,(icon,cmd,title)) in [("backward.end.fill",C::Previous,"Предыдущий"),(if room.playing{"pause.fill"}else{"play.fill"},if room.playing{C::Pause}else{C::Play},"Воспроизведение"),("forward.end.fill",C::Next,"Следующий")].into_iter().enumerate(){
            self.icon([18.+width*i as f64,y,width,52.],icon,21.,WHITE,TogetherCommand(cmd),title);
        }
        self.y+=64.;
        if let Some(id)=self.m.db.queue.current(){if crate::together::track_ok(id){self.entry("text.badge.plus","Добавить текущий трек","",TogetherAdd(id.into()));}}
        self.entry("waveform.path","Совместный ритм",if s.rhythm_open{"Свернуть"}else{""},TogetherRhythmMenu);
        if s.rhythm_open {
            self.caption("Поделись тремя любимыми треками. Общая подборка строится по музыке в комнате.");
            if !s.busy && s.batch.is_none(){
                self.entry("heart","Подобрать мои треки","",TogetherTastePreview);
                for id in &s.candidates{
                    if let Some(t)=self.m.db.tracks.get(id){
                        self.entry(if s.selected.contains(id){"checkmark.circle.fill"}else{"circle"},&t.title,&t.artist,TogetherTasteToggle(id.clone()));
                    }
                }
                if !s.selected.is_empty(){self.primary("Добавить выбранные в комнату",TogetherTasteSend);}
                if room.members.len()>=2{
                    self.entry("waveform.path","Создать совместный ритм","",TogetherGenerateRhythm);
                }else{self.caption("Для общего ритма нужны минимум два участника.");}
            }
            if !s.rhythm_notice.is_empty(){self.caption(&s.rhythm_notice);}
        }
        self.heading("Общая очередь");
        for t in room.queue.iter().take(100){
            self.entry("music.note",&t.title,&t.artist,TogetherCommand(C::Track(t.id.clone())));
        }
        if room.queue.len()>100{self.caption(&format!("Ещё треков: {}",room.queue.len()-100));}
        self.entry("person.2","Разрешить управление участникам",if room.allow_control==Some(true){"Включено"}else{""},TogetherSettings(true));
        self.entry("lock","Управляет только ведущий",if room.allow_control==Some(false){"Включено"}else{""},TogetherSettings(false));
        self.entry("rectangle.portrait.and.arrow.right","Выйти из комнаты","",TogetherLeave);
        if s.busy{self.caption("Обновляем комнату…");}
    }
}

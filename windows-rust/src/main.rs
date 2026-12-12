#![cfg_attr(all(windows,not(debug_assertions)),windows_subsystem = "windows")]
mod net;
mod stream;
use eframe::egui::{self, Color32, RichText};
use nightwell_ios::{api::Job, library::{Library,Track}, playback::clock, lyrics::Lyrics};
use net::{Command,Event};
use rodio::{OutputStream, OutputStreamHandle, Sink};
use stream::{Audio,Buffer};
use std::collections::HashSet;
use serde_json::json;
use std::{sync::{mpsc::{Sender,Receiver},Arc,atomic::{AtomicU64,Ordering}},time::Duration};

#[derive(Clone,PartialEq,Eq)]
enum Page { Home, Search, Likes, History, Playlist(String) }
struct Player {
    _stream:OutputStream, handle:OutputStreamHandle, sink:Option<Sink>, buffer:Option<Buffer>,
}
impl Player {
    fn new()->Result<Self,String>{
        let (stream,handle)=OutputStream::try_default().map_err(|e|e.to_string())?;
        Ok(Self{_stream:stream,handle,sink:None,buffer:None})
    }
    fn stop(&mut self){if let Some(s)=self.sink.take(){s.stop();}self.buffer=None;}
    fn play(&mut self,data:Audio,volume:f32)->Result<(),String>{
        self.stop(); let sink=Sink::try_new(&self.handle).map_err(|e|e.to_string())?;
        sink.set_volume(volume);sink.append(data.decoder);self.buffer=Some(data.buffer);self.sink=Some(sink);Ok(())
    }
}
struct App {
    tx:Sender<Command>, rx:Receiver<Event>, active:Arc<AtomicU64>, db:Library,
    player:Option<Player>, page:Page, account:String, email:String,password:String,
    challenge:Option<(bool,String)>,code:String,search:String,results:Vec<String>,
    pending_search:String,status:String, volume:f32,loading:bool, queue_visible:bool,
    hydrating:HashSet<String>,lyrics_visible:bool,new_list:String,rename:Option<(String,String)>,delete:Option<String>,
}
impl App {
    fn new(cc:&eframe::CreationContext<'_>)->Self{
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let active=Arc::new(AtomicU64::new(0));
        let (tx,rx)=net::worker(cc.egui_ctx.clone(),active.clone());
        let _=tx.send(Command::Refresh);
        let (player,status)=match Player::new(){Ok(p)=>(Some(p),String::new()),Err(e)=>(None,e)};
        Self{tx,rx,active,db:Library::default(),player,page:Page::Home,account:String::new(),email:String::new(),password:String::new(),challenge:None,code:String::new(),search:String::new(),results:vec![],pending_search:String::new(),status,volume:0.8,loading:false,queue_visible:false,hydrating:HashSet::new(),lyrics_visible:false,new_list:String::new(),rename:None,delete:None}
    }
    fn send(&mut self,c:Command){if self.tx.send(c).is_err(){self.status="Сетевой модуль остановлен".into();}}
    fn request(&mut self,j:Job,v:serde_json::Value){self.send(Command::Request(j,v));}
    fn show(&mut self,page:Page){
        self.page=page.clone();
        if let Page::Playlist(id)=page{self.request(Job::Playlist(id),json!({}));}
    }
    fn stop(&mut self){self.active.fetch_add(1,Ordering::AcqRel);if let Some(p)=&mut self.player{p.stop()}self.loading=false;}
    fn start(&mut self){
        self.stop();
        let Some(id)=self.db.queue.current().map(str::to_owned) else{return};
        if self.account.is_empty(){self.status="Войди в аккаунт".into();return}
        self.db.history.retain(|x|x!=&id);self.db.history.insert(0,id.clone());self.db.history.truncate(500);
        self.loading=true;let g=self.active.load(Ordering::Acquire);
        self.send(Command::Play(g,id.clone())); if self.lyrics_visible{self.request(Job::Lyrics(id),json!({}));}
    }
    fn start_rows(&mut self,ids:&[String],index:usize){self.db.queue.start(ids,index,false);self.start();}
    fn advance(&mut self,auto:bool){
        let seed=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().subsec_nanos() as usize;
        if self.db.queue.advance(auto,seed){self.start()}else{self.stop()}
    }
    fn current(&self)->Option<&Track>{self.db.tracks.get(self.db.queue.current()?)}
    fn position(&self)->f64{self.player.as_ref().and_then(|p|p.sink.as_ref()).map(|s|s.get_pos().as_secs_f64()).unwrap_or(0.)}
    fn hydrate_likes(&mut self){
        let ids:Vec<_>=self.db.likes.iter().filter(|id|!self.db.tracks.contains_key(*id)&&!self.hydrating.contains(*id)).cloned().collect();
        self.hydrating.extend(ids.iter().cloned());if !ids.is_empty(){self.send(Command::Hydrate(ids));}
    }
    fn events(&mut self){
        while let Ok(e)=self.rx.try_recv(){
            match e{
                Event::Account(id)=>{
                    if self.account!=id{self.stop();self.db=Library::default();self.results.clear();self.hydrating.clear();self.page=Page::Home;self.account=id;}
                    self.password.clear();self.challenge=None;self.code.clear();
                }
                Event::Challenge(reg,id)=>{self.password.clear();self.challenge=Some((reg,id));self.status="Введи код из письма".into();}
                Event::Error(e)=>self.status=e,
                Event::AudioFailed(g,e)=>if self.active.load(Ordering::Acquire)==g{self.stop();self.status=e;},
                Event::Metadata(owner,t)=>if self.account==owner{self.hydrating.remove(&t.id);self.db.tracks.entry(t.id.clone()).or_insert(t);},
                Event::Audio(g,r)=>if self.active.load(Ordering::Acquire)==g {
                    self.loading=false;
                    match r.and_then(|data|self.player.as_mut().ok_or("Аудиоустройство недоступно".to_owned())?.play(data,self.volume)){
                        Ok(())=>self.status.clear(),Err(e)=>self.status=e
                    }
                },
                Event::Result(job,v)=>match job{
                    Job::Tracks=>{self.db.catalog=self.db.merge(net::tracks(&v));self.hydrate_likes();}
                    Job::Likes=>{self.db.sync_likes(net::ids(&v));self.hydrate_likes();}
                    Job::Lists=>self.db.lists=net::lists(&v),
                    Job::Search(q) if q==self.pending_search=>{self.results=self.db.merge(net::tracks(&v));}
                    Job::Playlist(id)=>{let tracks=self.db.merge(net::tracks(&v));self.db.contents.insert(id,tracks);}
                    Job::Like(..)=>self.request(Job::Likes,json!({})),
                    Job::Create|Job::Rename(_)|Job::DeleteList(_)=>self.request(Job::Lists,json!({})),
                    Job::Edit(id)=>self.request(Job::Playlist(id),json!({})),
                    Job::Lyrics(id)=>{if let Ok(l)=serde_json::from_value::<Lyrics>(v){self.db.lyrics.insert(id,l);}},
                    _=>{}
                }
            }
        }
        let ended=self.player.as_ref().and_then(|p|p.sink.as_ref()).is_some_and(|s|s.empty());
        if ended && !self.loading { self.advance(true); }
    }
    fn login(&mut self,ui:&mut egui::Ui){
        ui.heading("Nightwell Music");ui.label("Войди, чтобы открыть свою медиатеку");
        if let Some((reg,id))=self.challenge.clone(){
            ui.text_edit_singleline(&mut self.code);
            if ui.button("Подтвердить код").clicked(){self.send(Command::Auth(reg,json!({"challenge_id":id,"code":self.code.trim()})));}
            if ui.button("Отправить повторно").clicked(){self.send(Command::Auth(reg,json!({"challenge_id":id,"resend":true})));}
            if ui.button("Назад").clicked(){self.challenge=None;self.code.clear();}
        }else{
            ui.label("Почта");ui.text_edit_singleline(&mut self.email);
            ui.label("Пароль");ui.add(egui::TextEdit::singleline(&mut self.password).password(true));
            ui.horizontal(|ui|{
                for (reg,label) in [(false,"Войти"),(true,"Регистрация")] {
                    if ui.button(label).clicked(){
                        self.send(Command::Auth(reg,json!({"email":self.email.trim(),"password":self.password,"supports_email_codes":true})));
                        self.password.clear();
                    }
                }
            });
        }
    }
    fn rows(&mut self,ui:&mut egui::Ui,ids:Vec<String>){
        let height=54.;
        egui::ScrollArea::vertical().id_salt("tracks").show_rows(ui,height,ids.len(),|ui,range|{
            for i in range{
                let id=&ids[i];
                let Some(t)=self.db.tracks.get(id).cloned()else{
                    ui.label("Загрузка данных трека…");continue
                };
                ui.horizontal(|ui|{
                    let playing=self.db.queue.current()==Some(id.as_str());
                    let label=if playing{format!("▶  {}",t.display())}else{t.display()};
                    if ui.add_sized([((ui.available_width()-140.).max(80.)),44.],egui::Button::new(label).selected(playing)).clicked(){self.start_rows(&ids,i);}
                    let liked=self.db.likes.contains(id);
                    if ui.button(if liked{"♥"}else{"♡"}).clicked(){self.request(Job::Like(id.clone(),!liked),json!({}));}
                    ui.menu_button("···",|ui|{
                        if ui.button("Играть следующим").clicked(){self.db.queue.insert(id,true);ui.close_menu();}
                        if ui.button("Добавить в очередь").clicked(){self.db.queue.insert(id,false);ui.close_menu();}
                        let lists=self.db.lists.clone();
                        for p in lists {
                            if ui.button(format!("В {}",p.name)).clicked(){self.request(Job::Edit(p.id),json!({"add":true,"track":id}));ui.close_menu();}
                        }
                        if let Page::Playlist(p)=self.page.clone(){
                            if ui.button("Убрать из плейлиста").clicked(){self.request(Job::Edit(p),json!({"add":false,"track":id}));ui.close_menu();}
                        }
                    });
                });
            }
        });
    }
}
impl eframe::App for App{
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
        self.events();ctx.request_repaint_after(Duration::from_millis(150));
        egui::TopBottomPanel::top("nav").show(ctx,|ui|{
            ui.horizontal(|ui|{
                ui.heading(RichText::new("Nightwell Music").color(Color32::WHITE));
                for (p,n) in [(Page::Home,"Главная"),(Page::Search,"Поиск"),(Page::Likes,"Избранное"),(Page::History,"Недавние")]{
                    if ui.selectable_label(self.page==p,n).clicked(){self.show(p);}
                }
                if !self.account.is_empty(){
                    if ui.button("Обновить").clicked(){self.hydrating.clear();self.send(Command::Refresh);}
                    if ui.button("Выйти").clicked(){self.send(Command::Logout);}
                }
            });if !self.status.is_empty(){ui.label(&self.status);}
        });
        if self.account.is_empty(){egui::CentralPanel::default().show(ctx,|ui|self.login(ui));return;}
        egui::SidePanel::left("library").resizable(true).default_width(215.).show(ctx,|ui|{
            ui.heading("Медиатека");
            ui.horizontal(|ui|{
                ui.add(egui::TextEdit::singleline(&mut self.new_list).desired_width(135.).hint_text("Новый плейлист"));
                if ui.button("+").clicked()&&!self.new_list.trim().is_empty(){self.request(Job::Create,json!({"name":self.new_list.trim()}));self.new_list.clear();}
            });
            let lists=self.db.lists.clone();
            egui::ScrollArea::vertical().show(ui,|ui|for p in lists{
                ui.horizontal(|ui|{
                    if ui.selectable_label(self.page==Page::Playlist(p.id.clone()),&p.name).clicked(){self.show(Page::Playlist(p.id.clone()));}
                    ui.menu_button("···",|ui|{
                        if ui.button("Переименовать").clicked(){self.rename=Some((p.id.clone(),p.name.clone()));ui.close_menu();}
                        if ui.button("Удалить").clicked(){self.delete=Some(p.id.clone());ui.close_menu();}
                    });
                });
            });
            if let Some((id,mut name))=self.rename.take(){
                ui.text_edit_singleline(&mut name);
                if ui.button("Сохранить имя").clicked()&&!name.trim().is_empty(){self.request(Job::Rename(id),json!({"name":name.trim()}));}
                else if !ui.button("Отмена").clicked(){self.rename=Some((id,name));}
            }
            if let Some(id)=self.delete.take(){
                ui.label("Удалить плейлист?");
                if ui.button("Да, удалить").clicked(){self.request(Job::DeleteList(id),json!({}));self.page=Page::Home;}
                else if !ui.button("Отмена").clicked(){self.delete=Some(id);}
            }
        });
        egui::TopBottomPanel::bottom("transport").show(ctx,|ui|{
            let title=self.current().map(Track::display).unwrap_or_else(||"Выбери трек".into());
            ui.heading(title);
            ui.horizontal(|ui|{
                if ui.button("⏮").clicked(){self.db.queue.position=self.position();self.db.queue.previous();self.start();}
                let paused=self.player.as_ref().and_then(|p|p.sink.as_ref()).map(|s|s.is_paused()).unwrap_or(true);
                if ui.button(if paused{"▶"}else{"⏸"}).clicked(){
                    if let Some(s)=self.player.as_ref().and_then(|p|p.sink.as_ref()){if paused{s.play()}else{s.pause()}}
                    else if !self.loading{self.start();}
                }
                if ui.button("⏭").clicked(){self.advance(false);}
                if ui.selectable_label(self.db.queue.shuffle,"Перемешать").clicked(){self.db.queue.cycle_shuffle();}
                if ui.button(format!("Повтор: {}",self.db.queue.repeat)).clicked(){self.db.queue.repeat=(self.db.queue.repeat+1)%3;}
                if ui.button("Очередь").clicked(){self.queue_visible=!self.queue_visible;}
                if ui.button("Текст").clicked(){self.lyrics_visible=!self.lyrics_visible;if self.lyrics_visible{if let Some(id)=self.db.queue.current().map(str::to_owned){self.request(Job::Lyrics(id),json!({}));}}}
                if ui.add(egui::Slider::new(&mut self.volume,0.0..=1.0).text("Громкость")).changed(){
                    if let Some(s)=self.player.as_ref().and_then(|p|p.sink.as_ref()){s.set_volume(self.volume);}
                }
                if self.loading{ui.spinner();ui.label("Загрузка аудио");}
            });
            let mut pos=self.position();let duration=self.current().and_then(|t|t.duration).unwrap_or(0.).max(0.);
            if duration>0. && duration.is_finite(){
                let seekable=self.player.as_ref().and_then(|p|p.buffer.as_ref()).is_some_and(Buffer::complete);
                let response=ui.add_enabled(seekable,egui::Slider::new(&mut pos,0.0..=duration).show_value(false));
                if response.drag_stopped()||response.clicked(){if let Some(s)=self.player.as_ref().and_then(|p|p.sink.as_ref()){let _=s.try_seek(Duration::from_secs_f64(pos));}}
            }
            ui.label(format!("{} / {}",clock(pos),clock(duration)));
        });
        if self.queue_visible{
            egui::SidePanel::right("queue").default_width(260.).show(ctx,|ui|{
                ui.heading("Очередь");
                let ids=self.db.queue.ids.clone();
                egui::ScrollArea::vertical().show(ui,|ui|for (i,id) in ids.iter().enumerate(){
                    if i<self.db.queue.index{continue;}
                    let label=self.db.tracks.get(id).map(Track::display).unwrap_or_else(||id.clone());
                    ui.horizontal(|ui|{
                        if ui.selectable_label(i==self.db.queue.index,label).clicked(){self.db.queue.select(i);self.start();}
                        if i>self.db.queue.index&&ui.button("×").clicked(){self.db.queue.remove(i);}
                    });
                });
            });
        }
        egui::CentralPanel::default().show(ctx,|ui|{
            if self.lyrics_visible{
                ui.heading("Текст песни");
                if let Some(l)=self.db.queue.current().and_then(|id|self.db.lyrics.get(id)){
                    let active=l.active(self.position());
                    egui::ScrollArea::vertical().show(ui,|ui|{
                        if l.timed().is_empty(){ui.label(l.plain.as_deref().unwrap_or("Текст недоступен"));}
                        else{for (i,line) in l.timed().iter().enumerate(){ui.label(RichText::new(&line.text).color(if active==Some(i){Color32::WHITE}else{Color32::GRAY}).size(20.));}}
                    });
                }else{ui.label("Текст не загружен");}
                return;
            }
            let ids=match self.page.clone(){
                Page::Home=>{ui.heading("Твоя музыка");self.db.catalog.clone()}
                Page::Likes=>{ui.heading("Избранное");self.db.likes.clone()}
                Page::History=>{ui.heading("Недавно прослушанные");self.db.history.clone()}
                Page::Playlist(id)=>{ui.heading(self.db.lists.iter().find(|p|p.id==id).map(|p|p.name.as_str()).unwrap_or("Плейлист"));self.db.contents.get(&id).cloned().unwrap_or_default()}
                Page::Search=>{
                    ui.heading("Поиск");ui.horizontal(|ui|{
                        let response=ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Название или исполнитель"));
                        if ui.button("Найти").clicked()||(response.lost_focus()&&ui.input(|i|i.key_pressed(egui::Key::Enter))){
                            self.pending_search=self.search.trim().to_owned();self.results.clear();
                            if !self.pending_search.is_empty(){self.request(Job::Search(self.pending_search.clone()),json!({}));}
                        }
                    });self.results.clone()
                }
            };
            self.rows(ui,ids);
        });
    }
}
fn main()->eframe::Result<()>{
    let options=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([1250.,800.]).with_min_inner_size([850.,550.]),..Default::default()};
    eframe::run_native("Nightwell Music — Rust",options,Box::new(|cc|Ok(Box::new(App::new(cc)))))
}

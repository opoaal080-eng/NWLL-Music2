#![cfg_attr(all(windows,not(debug_assertions)),windows_subsystem = "windows")]
mod net;
mod stream;
mod desktop;
mod artwork;
use eframe::egui;
use nightwell_ios::{api::Job, library::{Library,Track}, playback::clock, lyrics::Lyrics};
use net::{Command,Event};
use rodio::{OutputStream, OutputStreamHandle, Sink};
use stream::{Audio,Buffer};
use std::collections::HashSet;
use serde_json::json;
use std::{sync::{mpsc::{Sender,Receiver},Arc,atomic::{AtomicU64,Ordering}},time::Duration};

#[derive(Clone,PartialEq,Eq)]
enum Page { Home, Search, Library, Likes, History, Playlists, Playlist(String), Catalog, Artists, Artist(String), Daily, Selection(String), Devices }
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
    hydrating:HashSet<String>, desktop:desktop::Desktop, art:artwork::Artwork, artist_tracks:std::collections::HashMap<String,Vec<String>>, portraits:std::collections::HashMap<String,Option<String>>, lyrics_visible:bool,new_list:String,rename:Option<(String,String)>,delete:Option<String>,
}
impl App {
    fn new(cc:&eframe::CreationContext<'_>)->Self{
        desktop::configure(&cc.egui_ctx);
        let active=Arc::new(AtomicU64::new(0));
        let (tx,rx)=net::worker(cc.egui_ctx.clone(),active.clone());
        let _=tx.send(Command::Refresh);
        let (player,status)=match Player::new(){Ok(p)=>(Some(p),String::new()),Err(e)=>(None,e)};
        Self{tx,rx,active,db:Library::default(),player,page:Page::Home,account:String::new(),email:String::new(),password:String::new(),challenge:None,code:String::new(),search:String::new(),results:vec![],pending_search:String::new(),status,volume:0.8,loading:false,queue_visible:false,hydrating:HashSet::new(),desktop:desktop::Desktop::default(),art:artwork::Artwork::default(),artist_tracks:std::collections::HashMap::new(),portraits:std::collections::HashMap::new(),lyrics_visible:false,new_list:String::new(),rename:None,delete:None}
    }
    fn send(&mut self,c:Command){if self.tx.send(c).is_err(){self.status="Сетевой модуль остановлен".into();}}
    fn request(&mut self,j:Job,v:serde_json::Value){self.send(Command::Request(j,v));}
    fn show(&mut self,page:Page){
        self.page=page.clone();self.desktop.full=false;self.lyrics_visible=false;
        if matches!(page,Page::Daily){self.request(Job::Daily,json!({}));}
        if matches!(page,Page::Artists){self.request(Job::Artists(vec![]),json!({}));}
        if matches!(page,Page::Devices){self.request(Job::Devices,json!({}));}
        if let Page::Artist(name)=&page{self.request(Job::Artist(name.clone()),json!({}));self.ensure_portrait(name);}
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
    fn ensure_portrait(&mut self,name:&str){
        if !self.portraits.contains_key(name){self.portraits.insert(name.to_owned(),None);self.request(Job::Portrait(name.to_owned()),json!({}));}
    }
    fn sync_artists(&mut self){
        let batch=self.db.artists.pending.clone();
        let changes:Vec<_>=batch.iter().map(|(name,favorite)|json!({"name":name,"favorite":favorite})).collect();
        self.request(Job::Artists(batch),json!({"account_id":self.account,"changes":changes}));
    }
    fn hydrate_likes(&mut self){
        let ids:Vec<_>=self.db.likes.iter().filter(|id|!self.db.tracks.contains_key(*id)&&!self.hydrating.contains(*id)).cloned().collect();
        self.hydrating.extend(ids.iter().cloned());if !ids.is_empty(){self.send(Command::Hydrate(ids));}
    }
    fn events(&mut self){
        while let Ok(e)=self.rx.try_recv(){
            match e{
                Event::Account(id)=>{
                    if self.account!=id{self.stop();self.db=Library::default();self.results.clear();self.hydrating.clear();self.art.clear();self.desktop=desktop::Desktop::default();self.artist_tracks.clear();self.portraits.clear();self.page=Page::Home;self.account=id;}
                    self.password.clear();self.challenge=None;self.code.clear();
                    if !self.account.is_empty(){self.request(Job::Profile,json!({}));self.request(Job::Artists(vec![]),json!({}));}
                }
                Event::Challenge(reg,id)=>{self.password.clear();self.challenge=Some((reg,id));self.status="Введи код из письма".into();}
                Event::Error(e)=>self.status=e,
                Event::Artwork(owner,id,result)=>if self.account==owner{self.art.receive(id,result);},
                Event::AudioFailed(g,e)=>if self.active.load(Ordering::Acquire)==g{self.stop();self.status=e;},
                Event::Metadata(owner,t)=>if self.account==owner{self.hydrating.remove(&t.id);self.db.tracks.entry(t.id.clone()).or_insert(t);},
                Event::Audio(g,r)=>if self.active.load(Ordering::Acquire)==g {
                    self.loading=false;
                    match r.and_then(|data|self.player.as_mut().ok_or("Аудиоустройство недоступно".to_owned())?.play(data,self.volume)){
                        Ok(())=>self.status.clear(),Err(e)=>self.status=e
                    }
                },
                Event::Result(job,v)=>match job{
                    Job::Wave(_)=>{let ids=self.db.merge(net::tracks(&v));if !ids.is_empty(){self.db.queue.start(&ids,0,true);self.start();}else{self.status="Не удалось получить подборку".into();}},
                    Job::Daily=>{if let Ok(reply)=serde_json::from_value(v){self.db.set_daily(reply);}else{self.status="Не удалось прочитать подборки".into();}},
                    Job::SaveDaily(..)=>{self.request(Job::Daily,json!({}));self.request(Job::Lists,json!({}));},
                    Job::Artist(name)=>{
                        let key=nightwell_ios::collections::key(&name);
                        let rows=net::tracks(&v).into_iter().filter(|t|nightwell_ios::collections::performers(&t.artist).iter().any(|a|nightwell_ios::collections::key(a)==key)).collect();
                        let ids=self.db.merge(rows);self.artist_tracks.insert(key,ids);
                    },
                    Job::Portrait(name)=>{self.portraits.insert(name,v["image_url"].as_str().filter(|s|!s.is_empty()).map(str::to_owned));},
                    Job::Artists(batch)=>{if self.db.artists.sync(&self.account,&batch,&v)&&!self.db.artists.pending.is_empty(){self.sync_artists();}},
                    Job::Profile|Job::Nickname=>{if v["user_id"]==self.account{if let Some(name)=v["nickname"].as_str(){self.db.nickname=name.to_owned();}self.db.avatar=v["avatar_url"].as_str().map(str::to_owned);}},
                    Job::Devices=>self.db.session.devices=v,
                    Job::RemoveDevice(_)=>self.request(Job::Devices,json!({})),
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
}
fn main()->eframe::Result<()>{
    let options=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([1280.,820.]).with_min_inner_size([850.,620.]),..Default::default()};
    eframe::run_native("Nightwell Music",options,Box::new(|cc|Ok(Box::new(App::new(cc)))))
}

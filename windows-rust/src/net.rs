use nightwell_ios::{api::{Job, Request, ORIGIN, encode}, library::{Track, Playlist}};
use reqwest::{blocking::Client, Method, redirect::Policy};
use serde_json::{json, Value};
use std::{io::Read, sync::{mpsc::{self, Sender, Receiver}, Arc, atomic::{AtomicU64, Ordering}}, time::Duration};

pub enum Command {
    Auth(bool, Value), Logout, Refresh, Request(Job, Value), Play(u64, String)
}
pub enum Event {
    Account(String), Challenge(bool, String), Error(String),
    Result(Job, Value), Audio(u64, Result<Vec<u8>, String>),
}

fn http() -> Result<Client, String> {
    Client::builder().cookie_store(true).redirect(Policy::none())
        .connect_timeout(Duration::from_secs(8)).timeout(Duration::from_secs(120))
        .build().map_err(|e|e.to_string())
}
struct Session { client: Client, csrf: String, device: String, owner: String }
impl Session {
    fn new() -> Result<Self,String> { Ok(Self {client:http()?,csrf:String::new(),device:String::new(),owner:String::new()}) }
    fn request(&mut self, job:Job, body:Value) -> Result<Value,String> {
        let r = Request::new(job,body);
        let mut req = self.client.request(Method::from_bytes(r.method.as_bytes()).map_err(|e|e.to_string())?, &r.path);
        if r.method != "GET" { req = req.header("X-CSRF-Token",&self.csrf).json(&r.body); }
        if !self.device.is_empty() { req = req.header("X-NW-Device-Token",&self.device); }
        let response = req.send().map_err(|e|e.to_string())?;
        let status = response.status();
        let data:Value = response.json().map_err(|e|format!("HTTP {status}: {e}"))?;
        if !status.is_success() {
            return Err(data["error"].as_str().or(data["detail"].as_str()).map(str::to_owned).unwrap_or_else(||format!("HTTP {status}")));
        }
        if let Some(csrf) = data["csrf"].as_str() { self.csrf = csrf.to_owned(); }
        Ok(data)
    }
    fn account(&mut self) -> Result<String,String> {
        let data = self.request(Job::Me,json!({}))?;
        let owner = data["user"]["id"].as_str().unwrap_or("").to_owned();
        if owner.is_empty() { self.owner.clear(); self.device.clear(); return Ok(owner); }
        if owner == self.owner && !self.device.is_empty() { return Ok(owner); }
        self.device.clear();
        let mut body = json!({"platform":"windows","name":std::env::var("COMPUTERNAME").unwrap_or_else(|_|"Nightwell Windows".into())});
        if let Some(saved) = load_device(&owner) {
            if let (Some(id),Some(token)) = (saved["device_id"].as_str(),saved["device_token"].as_str()) {
                body["device_id"] = json!(id); body["device_token"] = json!(token);
            }
        }
        let registration = self.request(Job::Register,body)?;
        let token = registration["device_token"].as_str().filter(|s|s.len()>=32).ok_or("Сервер не вернул ключ устройства")?;
        let id = registration["device_id"].as_str().filter(|s|!s.is_empty()).ok_or("Сервер не вернул ID устройства")?;
        save_device(&owner,&json!({"device_id":id,"device_token":token}))?;
        self.device = token.to_owned();
        self.owner = owner.clone();
        Ok(owner)
    }
}
#[cfg(windows)]
fn credential(owner:&str)->Result<keyring::Entry,String> {
    keyring::Entry::new("NightwellMusicRust",owner).map_err(|e|e.to_string())
}
#[cfg(windows)]
fn load_device(owner:&str)->Option<Value> {
    serde_json::from_str(&credential(owner).ok()?.get_password().ok()?).ok()
}
#[cfg(windows)]
fn save_device(owner:&str,v:&Value)->Result<(),String> {
    credential(owner)?.set_password(&v.to_string()).map_err(|e|e.to_string())
}
#[cfg(not(windows))]
fn load_device(_: &str)->Option<Value>{None}
#[cfg(not(windows))]
fn save_device(_: &str,_:&Value)->Result<(),String>{Ok(())}

pub fn tracks(v:&Value)->Vec<Track>{
    v["tracks"].as_array().or_else(||v.as_array()).into_iter().flatten()
        .filter_map(|row|serde_json::from_value::<Track>(row.clone()).ok())
        .filter(|t|!t.id.is_empty()).collect()
}
pub fn lists(v:&Value)->Vec<Playlist>{
    v["playlists"].as_array().or_else(||v.as_array()).into_iter().flatten()
        .filter_map(|row|serde_json::from_value::<Playlist>(row.clone()).ok()).collect()
}
pub fn ids(v:&Value)->Vec<String>{
    v["ids"].as_array().into_iter().flatten().filter_map(|x|x.as_str().map(str::to_owned)).collect()
}
fn emit(tx:&Sender<Event>,ctx:&eframe::egui::Context,e:Event) {
    if tx.send(e).is_ok(){ctx.request_repaint();}
}
fn refresh(s:&mut Session,tx:&Sender<Event>,ctx:&eframe::egui::Context) -> Result<(),String>{
    let owner = s.account()?;
    emit(tx,ctx,Event::Account(owner.clone()));
    if !owner.is_empty() {
        for job in [Job::Tracks,Job::Likes,Job::Lists] {
            match s.request(job.clone(),json!({})){Ok(v)=>emit(tx,ctx,Event::Result(job,v)),Err(e)=>emit(tx,ctx,Event::Error(e))}
        }
    }
    Ok(())
}
// First migration milestone: authenticated file playback, bounded and cancellable.
// HLS and progressive decoding are deliberately not advertised as implemented.
fn audio(client:Client,device:String,id:String,generation:u64,active:Arc<AtomicU64>)->Result<Vec<u8>,String> {
    let path=format!("{ORIGIN}/api/stream/{}?cache=1&format=file",encode(&id));
    let response=client.get(path).header("X-NW-Device-Token",device).send().map_err(|e|e.to_string())?;
    if !response.status().is_success(){return Err(format!("Аудио: HTTP {}",response.status()));}
    let content_type=response.headers().get("content-type").and_then(|v|v.to_str().ok()).unwrap_or("");
    if content_type.contains("mpegurl") || content_type.contains("json") || content_type.contains("text/") {
        return Err("Сервер вернул HLS или не аудиофайл; потоковый декодер ещё не перенесён".into());
    }
    const MAX:usize=128*1024*1024;
    if response.content_length().is_some_and(|n|n>MAX as u64){return Err("Аудиофайл слишком большой".into());}
    let mut response=response;
    let mut data=Vec::new(); let mut block=[0;64*1024];
    loop {
        if active.load(Ordering::Acquire)!=generation{return Err("Отменено".into());}
        let n=response.read(&mut block).map_err(|e|e.to_string())?;
        if n==0{break;}
        if data.len()+n>MAX{return Err("Аудиофайл слишком большой".into());}
        data.extend_from_slice(&block[..n]);
    }
    Ok(data)
}
pub fn worker(ctx:eframe::egui::Context, active:Arc<AtomicU64>)->(Sender<Command>,Receiver<Event>){
    let (cmd,rx)=mpsc::channel(); let (tx,events)=mpsc::channel();
    std::thread::spawn(move||{
        let mut s=match Session::new(){Ok(s)=>s,Err(e)=>{emit(&tx,&ctx,Event::Error(e));return}};
        while let Ok(c)=rx.recv(){
            let result=match c {
                Command::Refresh=>refresh(&mut s,&tx,&ctx),
                Command::Auth(reg,body)=>(||{
                    let v=s.request(Job::Auth(reg),body)?;
                    if let Some(id)=v["challenge"]["id"].as_str(){
                        emit(&tx,&ctx,Event::Challenge(reg,id.to_owned())); Ok(())
                    }else{refresh(&mut s,&tx,&ctx)}
                })(),
                Command::Logout=>(||{
                    s.request(Job::Logout,json!({}))?;
                    s=Session::new()?;
                    emit(&tx,&ctx,Event::Account(String::new()));Ok(())
                })(),
                Command::Request(job,body)=>s.request(job.clone(),body).map(|v|emit(&tx,&ctx,Event::Result(job,v))),
                Command::Play(g,id)=>{
                    if active.load(Ordering::Acquire)!=g{continue}
                    if s.owner.is_empty(){Err("Войди в аккаунт".into())}else{
                        let (client,device,tx,ctx,active)=(s.client.clone(),s.device.clone(),tx.clone(),ctx.clone(),active.clone());
                        std::thread::spawn(move||{
                            let r=audio(client,device,id,g,active.clone());
                            if active.load(Ordering::Acquire)==g{emit(&tx,&ctx,Event::Audio(g,r))}
                        }); Ok(())
                    }
                }
            };
            if let Err(e)=result {emit(&tx,&ctx,Event::Error(e));}
        }
    });
    (cmd,events)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn parses_catalog_and_likes(){
        let v=json!({"tracks":[{"id":"a","title":"A","artist":"B"},{"id":"", "title":"bad","artist":""}]});
        assert_eq!(tracks(&v).len(),1);
        assert_eq!(ids(&json!({"ids":["a","b"]})),vec!["a","b"]);
    }
}

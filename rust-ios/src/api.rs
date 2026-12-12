use crate::state::{Track,Playlist,Lyrics};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use reqwest::{Client, Method, Url};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json,Value};
use std::{sync::{Arc,RwLock},time::Duration};

pub const ORIGIN: &str = "https://music.nightwell.fun";
type Result<T> = std::result::Result<T,String>;
#[derive(Clone)]
pub struct Api { client: Client, device_id: String, csrf: Arc<RwLock<String>>, device_token: Arc<RwLock<String>> }
#[derive(Deserialize)] pub struct TrackResult { pub tracks: Vec<Track> }
#[derive(Deserialize)] pub struct LikeResult { pub ids: Vec<String> }
#[derive(Deserialize)] pub struct PlaylistResult { pub playlists: Vec<Playlist> }
impl Api {
    // Persist only the non-secret install identifier in the application sandbox.
    // Keychain-backed device credentials and cookies are a separate migration.
    pub fn open() -> Result<Self> {
        let home=std::env::var_os("HOME").or_else(||std::env::var_os("USERPROFILE")).ok_or("Не найдена папка приложения")?;
        let dir=std::path::PathBuf::from(home).join("Library").join("Application Support").join("NightwellMusicRust");
        std::fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
        let path=dir.join("device-id");
        let id=match std::fs::read_to_string(&path) {
            Ok(id) if id.starts_with("ios_") && id.len()==36 && id[4..].bytes().all(|b|b.is_ascii_hexdigit())=>id,
            Ok(_)=>return Err("Повреждён идентификатор устройства".into()),
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{
                let id=format!("ios_{}",uuid::Uuid::new_v4().simple());
                let tmp=dir.join("device-id.tmp");
                std::fs::write(&tmp,&id).map_err(|e|e.to_string())?;
                std::fs::rename(tmp,path).map_err(|e|e.to_string())?;
                id
            }
            Err(e)=>return Err(e.to_string()),
        };
        Self::new(id)
    }
    pub fn new(device_id: String) -> Result<Self> {
        let client=Client::builder().cookie_store(true).timeout(Duration::from_secs(30)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e|e.to_string())?;
        Ok(Self { client,device_id,csrf:Default::default(),device_token:Default::default() })
    }
    fn url(&self, segments: &[&str]) -> Result<Url> {
        let mut url=Url::parse(ORIGIN).map_err(|e|e.to_string())?;
        url.path_segments_mut().map_err(|_|"Invalid origin".to_string())?.clear().extend(segments.iter().copied());
        Ok(url)
    }
    fn request(&self, method: Method, url: Url) -> reqwest::RequestBuilder {
        let mut r=self.client.request(method.clone(),url).header("X-NW-Device-ID",&self.device_id).header("X-NW-Device-Platform","ios").header("Cache-Control","no-cache, no-store");
        let token=self.device_token.read().expect("device lock");
        if !token.is_empty() { r=r.header("X-NW-Device-Token",token.as_str()); }
        if method!=Method::GET { r=r.header("X-CSRF-Token",self.csrf.read().expect("csrf lock").as_str()); }
        r
    }
    async fn send<T:DeserializeOwned>(&self,method:Method,url:Url,body:Option<Value>)->Result<T> {
        let mut r=self.request(method.clone(),url);
        if method!=Method::GET { r=r.json(&body.unwrap_or_else(||json!({}))); }
        let response=r.send().await.map_err(|e|e.to_string())?;
        let status=response.status();
        let bytes=response.bytes().await.map_err(|e|e.to_string())?;
        if !status.is_success() {
            let v:Value=serde_json::from_slice(&bytes).unwrap_or_default();
            return Err(format!("{}: {}",status,v["error"].as_str().or(v["detail"].as_str()).unwrap_or("Ошибка сервера")));
        }
        serde_json::from_slice(if bytes.is_empty(){b"{\"ok\":true}"}else{&bytes}).map_err(|e|e.to_string())
    }
    async fn identity(&self)->Result<Value> {
        let v:Value=self.send(Method::GET,self.url(&["api","me"])?,None).await?;
        if let Some(csrf)=v["csrf"].as_str(){*self.csrf.write().unwrap()=csrf.into();}
        Ok(v)
    }
    pub async fn login(&self,email:&str,password:&str,register:bool)->Result<Value> {
        self.identity().await?;
        let v:Value=self.send(Method::POST,self.url(&["api",if register{"register"}else{"login"}])?,Some(json!({"email":email,"password":password,"supports_email_codes":true}))).await?;
        self.complete_auth(&v).await?; Ok(v)
    }
    pub async fn confirm_code(&self,challenge_id:&str,code:&str,register:bool)->Result<Value> {
        let v:Value=self.send(Method::POST,self.url(&["api",if register{"register"}else{"login"}])?,Some(json!({"challenge_id":challenge_id,"code":code}))).await?;
        self.complete_auth(&v).await?; Ok(v)
    }
    async fn complete_auth(&self,v:&Value)->Result<()> {
        if let Some(csrf)=v["csrf"].as_str(){*self.csrf.write().unwrap()=csrf.into();}
        if v["user"]["id"].as_str().is_some() {
            let registration:Value=self.send(Method::POST,self.url(&["api","devices","register"])?,Some(json!({"device_id":self.device_id,"platform":"ios","name":"Nightwell Rust"}))).await?;
            if registration["ok"].as_bool()!=Some(true){return Err("Устройство не подтверждено".into());}
            if let Some(token)=registration["device_token"].as_str(){*self.device_token.write().unwrap()=token.into();}
        }
        Ok(())
    }
    pub async fn catalog(&self)->Result<Vec<Track>> { Ok(self.send::<TrackResult>(Method::GET,self.url(&["api","tracks"])?,None).await?.tracks) }
    pub async fn search(&self,q:&str)->Result<Vec<Track>> {
        let mut url=self.url(&["api","search","fast"])?;
        url.query_pairs_mut().append_pair("q",q);
        Ok(self.send::<TrackResult>(Method::GET,url,None).await?.tracks)
    }
    pub async fn favorites(&self)->Result<Vec<String>>{Ok(self.send::<LikeResult>(Method::GET,self.url(&["api","likes"])?,None).await?.ids)}
    pub async fn like(&self,id:&str,desired:bool)->Result<()>{
        let v:Value=self.send(if desired{Method::POST}else{Method::DELETE},self.url(&["api","likes",id])?,None).await?;
        if v["ok"].as_bool()==Some(false){return Err("Изменение не подтверждено".into());} Ok(())
    }
    pub async fn playlists(&self)->Result<Vec<Playlist>>{Ok(self.send::<PlaylistResult>(Method::GET,self.url(&["api","playlists"])?,None).await?.playlists)}
    pub async fn playlist_tracks(&self,id:&str)->Result<Vec<Track>>{Ok(self.send::<TrackResult>(Method::GET,self.url(&["api","playlists",id,"tracks"])?,None).await?.tracks)}
    pub async fn create_playlist(&self,name:&str)->Result<Playlist>{self.send(Method::POST,self.url(&["api","playlists"])?,Some(json!({"name":name}))).await}
    pub async fn rename_playlist(&self,id:&str,name:&str)->Result<Playlist>{self.send(Method::PATCH,self.url(&["api","playlists",id])?,Some(json!({"name":name}))).await}
    pub async fn delete_playlist(&self,id:&str)->Result<()>{let _:Value=self.send(Method::DELETE,self.url(&["api","playlists",id])?,None).await?;Ok(())}
    pub async fn edit_playlist_track(&self,playlist:&str,track:&str,remove:bool)->Result<Vec<Track>>{
        let mut url=self.url(&["api","playlists",playlist,"tracks",track])?;
        url.query_pairs_mut().append_pair("snapshot","1");
        let v:Value=self.send(if remove{Method::DELETE}else{Method::POST},url,None).await?;
        if v["ok"].as_bool()!=Some(true){return Err("Изменение плейлиста не подтверждено".into());}
        if let Some(tracks)=v.get("tracks").filter(|t|t.is_array()){
            return serde_json::from_value(tracks.clone()).map_err(|e|e.to_string());
        }
        self.playlist_tracks(playlist).await
    }
    pub async fn lyrics(&self,id:&str)->Result<Lyrics>{self.send(Method::GET,self.url(&["api","lyrics",id])?,None).await}
    // Temporary foreground-only transport for the Rust UI. Native AVPlayer
    // streaming/background control is a separate parity milestone.
    pub async fn preview_audio(&self,id:&str)->Result<String>{
        const CAP:usize=32*1024*1024;
        let mut url=self.url(&["api","stream",id])?;
        url.query_pairs_mut().append_pair("cache","1").append_pair("format","file");
        let mut response=self.request(Method::GET,url).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?;
        if response.content_length().unwrap_or(0)>CAP as u64{return Err("Аудиофайл слишком большой для тестового транспорта".into());}
        let mime=response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v|v.to_str().ok()).unwrap_or("").split(';').next().unwrap_or("").to_string();
        let mime=match mime.as_str(){"audio/mp4"|"audio/m4a"|"audio/x-m4a"=>"audio/mp4","audio/mpeg"=>"audio/mpeg","audio/aac"=>"audio/aac","audio/wav"=>"audio/wav",_=>return Err("Сервер не вернул поддерживаемый аудиофайл".into())};
        let mut data=Vec::new();
        while let Some(chunk)=response.chunk().await.map_err(|e|e.to_string())?{
            if data.len()+chunk.len()>CAP{return Err("Лимит тестового транспорта".into());} data.extend_from_slice(&chunk);
        }
        if data.is_empty(){return Err("Пустой аудиофайл".into());}
        Ok(format!("data:{};base64,{}",mime,STANDARD.encode(data)))
    }
}

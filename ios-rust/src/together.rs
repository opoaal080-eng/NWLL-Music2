//! Existing Nightwell room protocol. No private account history is sent to a room.
use crate::{api::ORIGIN,library::Track,offline::local};
use serde::Deserialize;
use serde_json::{json,Value};
use std::time::Instant;

#[derive(Clone, Debug, Deserialize)]
pub struct Room {
    pub code:String,
    pub members:Vec<Value>,
    pub queue:Vec<Track>,
    pub track:Option<Track>,
    pub playing:bool,
    pub position_ms:f64,
    pub server_time_ms:f64,
    pub updated_at_ms:f64,
    pub allow_control:Option<bool>,
}
#[derive(Deserialize)]
pub struct Response { pub room:Room }
#[derive(Default)]
pub struct Session {
    pub room:Option<Room>,
    pub busy:bool,
    pub applying:bool,
    pub next_poll:Option<Instant>,
    pub error:String,
    pub invite:String,
    pub initial_track:Option<String>,
    pub queued:Option<Command>,
    pub at_end:bool,
    pub rhythm_open:bool,
    pub candidates:Vec<String>,
    pub selected:std::collections::HashSet<String>,
    pub rhythm_notice:String,
    pub batch:Option<Batch>,
}
impl Session {
    pub fn joined(&self)->bool { self.room.is_some() }
    pub fn code(&self)->Option<&str> { self.room.as_ref().map(|r|r.code.as_str()) }
}
pub struct Batch {
    pub wanted:Vec<String>,
    pub remaining:std::collections::VecDeque<String>,
}
impl Batch {
    pub fn new(wanted:Vec<String>)->Self {
        Self{remaining:wanted.iter().cloned().collect(),wanted}
    }
}
impl Room {
    pub fn existing(&self)->std::collections::HashSet<String>{
        self.queue.iter().chain(self.track.iter()).map(|t|t.id.clone()).collect()
    }
    pub fn seed_query(&self)->Option<String>{
        let mut seen=std::collections::HashSet::new();
        let artists:Vec<_>=self.queue.iter().chain(self.track.iter()).rev()
            .map(|t|t.artist.trim())
            .filter(|a|!a.is_empty()&&seen.insert(crate::collections::key(a)))
            .take(5).collect();
        if artists.is_empty(){return None;}
        let ids=self.queue.iter().chain(self.track.iter()).rev().take(100)
            .map(|t|t.id.as_str()).collect::<Vec<_>>().join(",");
        Some(format!("artists={}&exclude={}",crate::api::encode(&artists.join(",")),crate::api::encode(&ids)))
    }
}
pub fn diverse<'a>(tracks:impl IntoIterator<Item=&'a Track>,excluded:&std::collections::HashSet<String>,limit:usize)->Vec<String>{
    let mut ids=excluded.clone();
    let mut artists=std::collections::HashSet::new();
    let(mut first,mut rest)=(Vec::new(),Vec::new());
    for t in tracks {
        if !track_ok(&t.id)||!ids.insert(t.id.clone()){continue;}
        let artist=crate::collections::key(&t.artist);
        if !artist.is_empty()&&artists.insert(artist){first.push(t.id.clone());}
        else{rest.push(t.id.clone());}
    }
    first.into_iter().chain(rest).take(limit).collect()
}
pub fn invitation(raw:&str)->Option<String> {
    let v=raw.trim();
    let prefix=format!("{ORIGIN}/?together=");
    let candidate=if let Some(c)=v.strip_prefix(&prefix) {c}
        else if let Some(c)=v.strip_prefix("nightwell://together/"){c.trim_matches('/')}
        else {v};
    (candidate.len()==24 && candidate.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_')).then(||candidate.to_owned())
}
pub fn link(code:&str)->Option<String> {
    let code=invitation(code)?;
    Some(format!("{ORIGIN}/?together={code}"))
}
pub fn track_ok(id:&str)->bool {!id.is_empty()&&!local(id)&&id.len()<=512&&!id.chars().any(char::is_control)}
#[derive(Clone,Debug)]
pub enum Command { Play,Pause,Next,Previous,Track(String),Seek(f64) }
impl Command {
    pub fn body(&self)->Option<Value> {
        Some(match self {
            Self::Play=>json!({"action":"play"}),
            Self::Pause=>json!({"action":"pause"}),
            Self::Next=>json!({"action":"next"}),
            Self::Previous=>json!({"action":"previous"}),
            Self::Track(id) if track_ok(id)=>json!({"action":"track","track_id":id}),
            Self::Seek(t) if t.is_finite()=>json!({"action":"seek","position_ms":(t.clamp(0.,86400.)*1000.) as u64}),
            _=>return None,
        })
    }
}
impl Room {
    pub fn position(&self)->f64 {
        let safe=|v:f64| if v.is_finite(){v.clamp(0.,86400000.)}else{0.};
        (safe(self.position_ms)+if self.playing{safe(self.server_time_ms-self.updated_at_ms)}else{0.}).min(86400000.)/1000.
    }
    pub fn valid(&self)->bool {
        invitation(&self.code).as_deref()==Some(self.code.as_str()) && self.queue.len()<=1000
            && self.track.as_ref().is_none_or(|t|track_ok(&t.id))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Job,Request};
    #[test] fn code_and_commands(){
        let code="a".repeat(24);
        assert_eq!(invitation(&code),Some(code.clone()));
        assert_eq!(invitation(&link(&code).unwrap()),Some(code.clone()));
        assert!(invitation(&format!("https://evil.test/?together={code}")).is_none());
        assert!(Command::Track("local_abc".into()).body().is_none());
        assert!(Command::Seek(f64::NAN).body().is_none());
        assert_eq!(Command::Seek(1.25).body().unwrap()["position_ms"],1250);
    }
    #[test] fn position_uses_server_clock_only(){
        let room=Room{code:"x".repeat(24),members:vec![],queue:vec![],track:None,playing:true,position_ms:10000.,server_time_ms:9000.,updated_at_ms:7000.,allow_control:None};
        assert_eq!(room.position(),12.);
        assert!(room.valid());
    }
    #[test] fn diverse_excludes_existing_and_prefers_distinct_artists(){
        let tracks:Vec<_>=[("a","One"),("b","One"),("c","Two"),("local_x","Three"),("d","Four")]
            .into_iter().map(|(id,artist)|Track{id:id.into(),artist:artist.into(),..Default::default()}).collect();
        let excluded=std::collections::HashSet::from(["d".into()]);
        assert_eq!(diverse(&tracks,&excluded,3),vec!["a","c","b"]);
    }
    #[test] fn routes(){
        for (job,method,path) in [(Job::TogetherCreate,"POST","together/rooms"),
            (Job::TogetherJoin("abc".into()),"POST","together/rooms/abc/join"),
            (Job::TogetherRead("abc".into()),"GET","together/rooms/abc"),
            (Job::TogetherCommand("abc".into()),"POST","together/rooms/abc/command"),
            (Job::TogetherAdd("abc".into()),"POST","together/rooms/abc/queue"),
            (Job::TogetherSettings("abc".into()),"POST","together/rooms/abc/settings"),
            (Job::TogetherLeave("abc".into()),"POST","together/rooms/abc/leave")] {
            let req=Request::new(job,json!({}));
            assert_eq!(req.path,format!("{ORIGIN}/api/{path}"));
            assert_eq!(req.method,method);
            assert!(!req.retry(503,0)||method=="GET");
        }
    }
}

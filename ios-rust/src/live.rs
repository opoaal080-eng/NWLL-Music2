//! Server playback handoff protocol shared with the native Swift client.
use crate::{library::Track, offline::local, playback::Queue};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(Clone, Debug, Deserialize)]
pub struct State {
    pub revision: u64,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub track_id: String,
    #[serde(default)]
    pub queue: Vec<String>,
    #[serde(default)]
    pub position: f64,
    #[serde(default)]
    pub playing: bool,
    #[serde(default)]
    pub repeat: u8,
    #[serde(default)]
    pub shuffle: bool,
    #[serde(default)]
    pub wave: bool,
    #[serde(default)]
    pub holiday_wave: Option<bool>,
}
#[derive(Default)]
pub struct Session {
    pub remote: Option<State>,
    pub owner: bool,
    pub busy: bool,
    pub claim: bool,
    pub requested: bool,
    pub fetching: Option<State>,
    pub prepared: Option<Prepared>,
    pub next_poll: u64,
    pub stream_retry: u64,
    pub stream_ready: bool,
    pub revision: Option<u64>,
    pub pending_event: Option<State>,
    pub last_publish: Option<(State, std::time::Instant)>,
    pub shadow: bool,
    pub remote_at: Option<std::time::Instant>,
    pub mirrored_queue: Vec<String>,
    pub fetch_takeover: bool,
}
pub struct Prepared {
    pub state: State,
    pub tracks: Vec<Track>,
}
fn usable(id: &str) -> bool {
    !id.is_empty() && !local(id) && id.len() <= 512 && !id.chars().any(char::is_control)
}
fn position(t: f64) -> f64 {
    if t.is_finite() { t.clamp(0., 86400.) } else { 0. }
}
impl State {
    pub fn from_queue(queue: &Queue, playing: bool, revision: u64, device: &str) -> Option<Self> {
        let id = queue.current()?.to_owned();
        if !usable(&id) { return None; }
        let ids: Vec<_> = queue.ids.iter().filter(|id| usable(id)).cloned().collect();
        let index = ids.iter().position(|v| v == &id)?;
        let first = index.saturating_sub(100).min(ids.len().saturating_sub(950));
        let ids = ids[first..ids.len().min(first+950)].to_vec();
        Some(Self { revision, device_id: device.into(), track_id:id, queue:ids,
            position:position(queue.position), playing, repeat:queue.repeat.min(2), shuffle:queue.shuffle, wave:queue.wave, holiday_wave:Some(false) })
    }
    pub fn other(&self, device: &str) -> bool {
        !self.device_id.is_empty() && self.device_id != device && usable(&self.track_id)
            && self.queue.iter().any(|id| id == &self.track_id)
    }
    pub fn changed(&self, last: &State, elapsed: f64) -> bool {
        self.track_id != last.track_id || self.queue != last.queue || self.playing != last.playing
            || self.repeat != last.repeat || self.shuffle != last.shuffle || self.wave != last.wave
            || (self.position - (last.position + if last.playing {elapsed} else {0.})).abs() > 1.25
    }
    pub fn body(&self, device: &str, takeover: bool) -> Value {
        json!({"device_id":device,"revision":self.revision,"takeover":takeover,
            "track_id":self.track_id,"queue":self.queue,"position":position(self.position),
            "playing":self.playing,"repeat":self.repeat.min(2),"shuffle":self.shuffle,
            "wave":self.wave,"holiday_wave":self.holiday_wave.unwrap_or(false)})
    }
}
impl Prepared {
    pub fn new(mut state: State, tracks: Vec<Track>) -> Option<Self> {
        if !usable(&state.track_id) || state.queue.len() > 1000 { return None; }
        let available: HashSet<_> = tracks.iter().filter(|t| usable(&t.id)).map(|t| t.id.as_str()).collect();
        state.queue.retain(|id| available.contains(id.as_str()));
        if !state.queue.contains(&state.track_id) { return None; }
        state.position = position(state.position);
        state.repeat = state.repeat.min(2);
        Some(Self { state, tracks })
    }
    pub fn install(&self, q: &mut Queue) {
        if let Some(i) = self.state.queue.iter().position(|id| id == &self.state.track_id) {
            q.start(&self.state.queue,i,self.state.wave);
            q.repeat = self.state.repeat;
            q.shuffle = self.state.shuffle;
            q.smart_shuffle = false;
            q.remaining = 0;
            q.position = self.state.position;
        }
    }
}
/// Bounded parser for one JSON state per SSE data line, independent of packet boundaries.
#[derive(Default)]
pub struct Events {
    buffer: Vec<u8>,
    discard: bool,
}
impl Events {
    pub fn push(&mut self, data: &[u8]) -> Vec<Value> {
        let mut result = Vec::new();
        for &byte in data {
            if byte == b'\n' {
                if !self.discard {
                    let line = self.buffer.strip_suffix(b"\r").unwrap_or(&self.buffer);
                    if let Some(value) = line.strip_prefix(b"data:") {
                        if let Ok(value) = serde_json::from_slice::<Value>(value) {
                            if serde_json::from_value::<State>(value.clone()).is_ok() { result.push(value); }
                        }
                    }
                }
                self.buffer.clear();
                self.discard = false;
            } else if !self.discard {
                if self.buffer.len() >= 1024 * 1024 { self.buffer.clear(); self.discard = true; }
                else { self.buffer.push(byte); }
            }
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Job, Request, ORIGIN};
    #[test]
    fn event_stream_accepts_fragmented_records_and_heartbeats() {
        let mut p = Events::default();
        assert!(p.push(b": keepalive\n\ndata: {\"rev").is_empty());
        let v = p.push(b"ision\":7,\"track_id\":\"a\"}\r\n\ndata: {\"revision\":8}\n\n");
        assert_eq!(v.len(),2);
        assert_eq!(v[0]["revision"],7);
        assert_eq!(v[1]["revision"],8);
        assert!(p.push(b"data: not json\n\n").is_empty());
    }
    #[test]
    fn bounded_queue_preserves_current_track_and_excludes_local() {
        let ids: Vec<_> = (0..1000).map(|i|format!("track-{i}")).collect();
        let mut q = Queue::default();
        q.start(&ids,999,false);
        q.position = f64::NAN;
        let s = State::from_queue(&q,true,12,"ios_test").unwrap();
        assert_eq!(s.queue.len(),950);
        assert!(s.queue.contains(&s.track_id));
        assert_eq!(s.position,0.);
        assert_eq!(s.body("ios_test",true)["revision"],12);
        assert!(!s.other("ios_test"));
        assert!(s.other("another"));
    }
    #[test]
    fn handoff_requires_current_track_and_preserves_playback_modes() {
        let raw = json!({"revision":3,"device_id":"other","track_id":"b","queue":["a","b","c"],"position":32.5,"playing":false,"repeat":2,"shuffle":true,"wave":true});
        let s:State = serde_json::from_value(raw).unwrap();
        assert!(Prepared::new(s.clone(),vec![]).is_none());
        let p = Prepared::new(s,vec![Track{id:"b".into(),..Default::default()},Track{id:"c".into(),..Default::default()}]).unwrap();
        let mut q = Queue::default();
        p.install(&mut q);
        assert_eq!(q.current(),Some("b"));
        assert_eq!(q.ids,vec!["b","c"]);
        assert_eq!(q.position,32.5);
        assert_eq!(q.repeat,2);
        assert!(q.shuffle && q.wave);
        assert!(!p.state.playing);
    }
    #[test]
    fn server_paths_and_no_retry_on_write() {
        for (job,method,path) in [(Job::LiveRead(false),"GET","playback/state"),(Job::LiveQueue,"GET","playback/queue"),(Job::LiveWrite(true),"PUT","playback/state")] {
            let req = Request::new(job,json!({}));
            assert_eq!(req.path,format!("{ORIGIN}/api/{path}"));
            assert_eq!(req.method,method);
            assert!(!req.retry(503,0) || method=="GET");
        }
    }
}

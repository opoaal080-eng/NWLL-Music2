use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::Hash;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub explicit: Option<bool>,
    pub duration: Option<f64>,
    pub cover_url: Option<String>,
    pub source: Option<String>,
    pub source_url: Option<String>,
    pub isrc: Option<String>,
    pub is_remote: Option<bool>,
    pub catalog_revision: Option<i64>,
    pub uploader: Option<String>,
    pub performer: Option<String>,
    pub artist_credit: Option<String>,
    pub metadata_artist: Option<String>,
    pub metadata_title: Option<String>,
    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Playlist { pub id: String, pub name: String }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lyrics { pub status: Option<String>, pub plain: Option<String>, pub lines: Option<Vec<LyricLine>>, pub synced: Option<bool> }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LyricLine { pub time: f64, pub text: String, pub words: Option<Vec<LyricWord>> }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LyricWord { pub text: String, pub start: Option<f64>, pub time: Option<f64>, pub start_ms: Option<f64>, pub end: Option<f64>, pub end_ms: Option<f64> }
impl LyricWord {
    pub fn seconds(&self) -> Option<f64> { self.start.or(self.time).or(self.start_ms.map(|v| v/1000.0)).filter(|x| x.is_finite() && *x >= 0.0) }
}
impl Lyrics {
    pub fn active_line(&self, seconds: f64) -> Option<usize> {
        if !seconds.is_finite() { return None; }
        self.lines.as_ref()?.iter().enumerate().filter(|(_, l)| l.time.is_finite() && l.time <= seconds).max_by(|a,b| a.1.time.total_cmp(&b.1.time)).map(|(i,_)| i)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Queue { pub tracks: Vec<Track>, pub index: usize, pub manual: HashSet<String> }
impl Queue {
    pub fn current(&self) -> Option<&Track> { self.tracks.get(self.index) }
    pub fn start(&mut self, tracks: Vec<Track>, id: &str) -> bool {
        let mut seen = HashSet::new();
        let tracks: Vec<_> = tracks.into_iter().filter(|t| !t.id.is_empty() && seen.insert(t.id.clone())).collect();
        let Some(index) = tracks.iter().position(|t| t.id == id) else { return false; };
        *self = Self { tracks, index, manual: HashSet::new() }; true
    }
    pub fn insert(&mut self, track: Track, next: bool, limit: usize) -> bool {
        let Some(current) = self.current() else { return false; };
        if track.id.is_empty() || track.id == current.id { return false; }
        if self.tracks.len() >= limit && !self.tracks.iter().any(|t| t.id == track.id) { return false; }
        let removed = self.tracks[..self.index].iter().filter(|t| t.id == track.id).count();
        self.tracks.retain(|t| t.id != track.id);
        self.index -= removed;
        let future = self.tracks.split_off(self.index + 1);
        let (mut manual, source): (Vec<_>, Vec<_>) = future.into_iter().partition(|t| self.manual.contains(&t.id));
        if next { manual.insert(0, track); } else { manual.push(track); }
        self.manual = manual.iter().map(|t| t.id.clone()).collect();
        self.tracks.extend(manual); self.tracks.extend(source); true
    }
    pub fn remove(&mut self, id: &str) -> bool {
        if self.current().is_none() { return false; }
        let original = self.tracks.len();
        let mut future = self.tracks.split_off(self.index + 1);
        future.retain(|t| t.id != id);
        self.manual.retain(|id| future.iter().any(|t| &t.id == id));
        self.tracks.extend(future); original != self.tracks.len()
    }
    pub fn advance(&mut self) -> bool {
        if self.index + 1 >= self.tracks.len() { return false; }
        self.index += 1;
        if let Some(t) = self.tracks.get(self.index) { self.manual.remove(&t.id); }
        true
    }
    pub fn previous(&mut self) -> bool { if self.index == 0 { false } else { self.index -= 1; true } }
}

pub fn favorite_membership(server: &[String], pending: &HashMap<String,bool>) -> BTreeSet<String> {
    let mut result: BTreeSet<_> = server.iter().cloned().collect();
    for (id, desired) in pending { if *desired { result.insert(id.clone()); } else { result.remove(id); } }
    result
}
pub fn favorite_order(server: &[String], membership: &BTreeSet<String>, local: &[String]) -> Vec<String> {
    let canonical: HashSet<_> = server.iter().collect();
    let mut seen = HashSet::new();
    let mut result: Vec<_> = local.iter().filter(|id| !canonical.contains(id)).chain(server.iter()).filter(|id| membership.contains(*id) && seen.insert((*id).clone())).cloned().collect();
    result.extend(membership.iter().filter(|id| !seen.contains(*id)).cloned()); result
}
pub fn replacement_order(ids: &[String], original: &str, replacement: &str) -> Vec<String> {
    if original == replacement || !ids.iter().any(|id| id == original) { return ids.to_vec(); }
    let mut seen = HashSet::new();
    ids.iter().filter(|id| id.as_str() != replacement).map(|id| if id == original { replacement.to_owned() } else { id.clone() }).filter(|id| seen.insert(id.clone())).collect()
}
pub fn search_local(tracks: &[Track], query: &str) -> Vec<Track> {
    let words: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() { return Vec::new(); }
    tracks.iter().filter(|t| {
        let value = format!("{} {}", t.title, t.artist).to_lowercase();
        words.iter().all(|word| value.contains(word))
    }).take(100).cloned().collect()
}
pub fn progress(position: f64, duration: f64) -> f64 {
    if !position.is_finite() || !duration.is_finite() || duration <= 0.0 { 0.0 } else { (position/duration).clamp(0.0,1.0) }
}
pub const DOWNLOAD_PARALLELISM: usize = 4;
pub const DOWNLOAD_MAX_RETRIES: u32 = 7;
pub const DOWNLOAD_STALL_SECONDS: u64 = 90;
pub fn download_retry_delay(attempt: u32, retry_after: f64, preparing: bool) -> f64 {
    let base: f64 = if preparing { 3.0 } else { 5.0 };
    let backoff = (base * 2f64.powi(attempt.saturating_sub(1).min(5) as i32)).min(60.0);
    backoff.max(if retry_after.is_finite() { retry_after.clamp(0.0,300.0) } else { 0.0 })
}
#[derive(Clone, Debug)]
pub struct LibrarySession<D: Eq + Hash> { pub last: D, positions: HashMap<D,String>, revisions: HashMap<D,u64> }
impl<D: Eq + Hash + Clone> LibrarySession<D> {
    pub fn new(last: D) -> Self { Self { last, positions: HashMap::new(), revisions: HashMap::new() } }
    pub fn revision(&self, dest: &D) -> u64 { self.revisions.get(dest).copied().unwrap_or(0) }
    pub fn position(&self, dest: &D) -> Option<&str> { self.positions.get(dest).map(String::as_str) }
    pub fn remember(&mut self, dest: D) { self.last = dest; }
    pub fn save(&mut self, dest: D, value: Option<String>, revision: u64) -> bool {
        if revision != self.revision(&dest) { return false; }
        if let Some(v) = value { self.positions.insert(dest,v); } else { self.positions.remove(&dest); } true
    }
    pub fn reset(&mut self, dest: D) { let rev = self.revision(&dest).wrapping_add(1); self.positions.remove(&dest); self.revisions.insert(dest,rev); }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn t(id: &str) -> Track { Track { id: id.into(), title: id.into(), ..Default::default() } }
    #[test] fn manual_next_preserves_current_and_source() {
        let mut q = Queue::default(); assert!(q.start(vec![t("a"),t("b"),t("c"),t("d")],"b"));
        assert!(q.insert(t("a"),false,1000)); assert!(q.insert(t("d"),true,1000));
        assert_eq!(q.current().unwrap().id,"b");
        assert_eq!(q.tracks.iter().map(|t|t.id.as_str()).collect::<Vec<_>>(),vec!["b","d","a","c"]);
        assert!(!q.remove("b")); assert!(q.advance()); assert_eq!(q.current().unwrap().id,"d");
    }
    #[test] fn stale_scroll_rejected() { let mut s=LibrarySession::new("favorites"); s.reset("favorites"); assert!(!s.save("favorites",Some("old".into()),0)); assert!(s.save("favorites",Some("new".into()),1)); }
    #[test] fn likes_overlay_and_order() { let server=vec!["a".into(),"b".into()]; let pending=HashMap::from([("a".into(),false),("c".into(),true)]); let m=favorite_membership(&server,&pending); assert_eq!(favorite_order(&server,&m,&["c".into()]),vec!["c","b"]); }
    #[test] fn malformed_progress() { assert_eq!(progress(f64::NAN,10.0),0.0); assert_eq!(progress(20.0,10.0),1.0); }
    #[test] fn retry_bounds() { assert_eq!(download_retry_delay(7,400.0,false),300.0); assert_eq!(download_retry_delay(1,f64::NAN,true),3.0); }
    #[test] fn artist_and_title_search() { let a=Track { title:"LOCATION".into(), artist:"MORGENSHTERN".into(), ..t("a") }; let b=Track { title:"OTHER".into(), artist:"MORGENSHTERN".into(), ..t("b") }; assert_eq!(search_local(&[a,b],"location morgenshtern").len(),1); }
}

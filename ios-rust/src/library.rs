use crate::{offline::local, playback::Queue};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration: Option<f64>,
    pub cover_url: Option<String>,
    pub source: Option<String>,
    pub explicit: Option<bool>,
    #[serde(flatten)]
    pub metadata: serde_json::Map<String, serde_json::Value>,
}
impl Track {
    pub fn display(&self) -> String {
        format!(
            "{}{}  ·  {}",
            self.title,
            if self.explicit == Some(true) {
                " 🅴"
            } else {
                ""
            },
            self.artist
        )
    }
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Playlist {
    pub id: String,
    pub name: String,
}
pub use crate::lyrics::{Line, Lyrics};
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Library {
    pub transfer: crate::transfer::Draft,
    pub imports: Vec<crate::transfer::Summary>,
    pub preferred: crate::replacement::Preferred,
    pub browse: crate::browse::Preferences,
    pub artists: crate::collections::Artists,
    pub daily: crate::collections::Daily,
    pub clips: HashMap<String, Vec<crate::personal::Clip>>,
    pub moments: HashMap<String, Vec<u64>>,
    pub settings: crate::collections::Preferences,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub widget_sync: bool,
    pub nickname: String,
    pub avatar: Option<String>,
    #[serde(skip)]
    pub session: crate::collections::SessionData,
    pub tracks: HashMap<String, Track>,
    pub catalog: Vec<String>,
    pub theme: crate::ui::Theme,
    pub swipe_up: crate::ui::SwipeUp,
    pub history: Vec<String>,
    pub likes: Vec<String>,
    pub lists: Vec<Playlist>,
    pub contents: HashMap<String, Vec<String>>,
    pub downloads: Vec<String>,
    pub damaged: Vec<String>,
    pub file_sizes: HashMap<String, u64>,
    pub lyrics: HashMap<String, Lyrics>,
    pub queue: Queue,
    pub profile: Profile,
    pub sound: HashMap<String, crate::dsp::SoundProfile>,
    pub wave_settings: crate::wave::Settings,
    pub pending: HashMap<String, bool>,
}
impl Library {
    pub fn merge(&mut self, tracks: Vec<Track>) -> Vec<String> {
        let mut ids = Vec::new();
        let mut seen = HashSet::new();
        for mut t in tracks {
            if t.id.is_empty() || local(&t.id) {
                continue;
            }
            if seen.insert(t.id.clone()) {
                ids.push(t.id.clone())
            }
            t.resolve_credit();
            if let Some(old) = self.tracks.get(&t.id) {
                let revision = |x: &Track| {
                    x.metadata
                        .get("catalog_revision")
                        .and_then(|v| v.as_u64())
                        .unwrap_or_default()
                };
                if revision(old) > revision(&t) {
                    continue;
                }
            }
            self.session.credits.add(&t);
            self.tracks.insert(t.id.clone(), t);
        }
        if !ids.is_empty() {
            self.session.identity.invalidate_tracks();
        }
        for id in &ids {
            if let Some(t) = self.tracks.get_mut(id) {
                self.session.credits.correct(t)
            }
        }
        ids
    }
    pub fn favorite(&mut self, id: String, wanted: bool) {
        self.preferred.likes.retain(|v| v != &id);
        self.likes.retain(|v| v != &id);
        if wanted {
            self.likes.insert(0, id.clone())
        }
        if !local(&id) {
            self.pending.insert(id, wanted);
        }
    }
    pub fn sync_likes(&mut self, server: Vec<String>) {
        let mut seen = HashSet::new();
        let remote: HashSet<_> = server.iter().cloned().collect();
        let mut ids: Vec<_> = self
            .likes
            .iter()
            .filter(|id| local(id) || !remote.contains(*id) && self.pending.get(*id) == Some(&true))
            .cloned()
            .collect();
        ids.extend(
            server
                .into_iter()
                .filter(|id| !local(id) && self.pending.get(id) != Some(&false)),
        );
        let mut rest: Vec<_> = self
            .pending
            .iter()
            .filter_map(|(id, &want)| want.then_some(id.clone()))
            .collect();
        rest.sort();
        ids.extend(rest);
        ids.retain(|id| seen.insert(id.clone()));
        if !self.preferred.likes.is_empty() {
            ids = crate::replacement::ordered(&ids, &self.preferred.likes);
            self.preferred.likes.clone_from(&ids);
        }
        self.likes = ids;
    }
    pub fn load(dir: &Path) -> io::Result<Self> {
        let bytes = fs::read(dir.join("library.json"))?;
        let mut db: Self = serde_json::from_slice(&bytes)?;
        for track in db.tracks.values_mut() {
            track.resolve_credit();
            db.session.credits.add(track);
        }
        for track in db.tracks.values_mut() {
            db.session.credits.correct(track)
        }
        for clips in db.clips.values_mut() {
            clips.retain(crate::personal::Clip::valid);
            clips.truncate(50)
        }
        db.pending.retain(|id, _| !local(id));
        db.downloads.retain(|id| {
            if audio(dir, id).is_file() {
                true
            } else {
                if !db.damaged.contains(id) {
                    db.damaged.push(id.clone())
                }
                false
            }
        });
        if db.queue.current().is_none() {
            db.queue = Queue::default()
        }
        if let Ok(bytes) = fs::read(dir.join("position.json")) {
            if let Some(pos) = db.browse.restore_checkpoint(db.queue.current(), &bytes) {
                db.queue.position = pos;
            }
        }
        Ok(db)
    }
    pub fn checkpoint(&self, dir: &Path) -> io::Result<()> {
        atomic(
            &dir.join("position.json"),
            &self
                .browse
                .checkpoint(self.queue.current(), self.queue.position)?,
        )
    }
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        self.checkpoint(dir)?;
        atomic(&dir.join("library.json"), &serde_json::to_vec(self)?)
    }
}
pub fn atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = path.with_extension("part");
    fs::write(&temp, bytes)?;
    fs::rename(temp, path)
}
pub fn scoped(root: &Path, origin: &str, account: &str) -> PathBuf {
    root.join(format!(
        "{:x}",
        Sha256::digest(format!("{origin}|{account}"))
    ))
}
pub fn audio(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{:x}.m4a", Sha256::digest(id)))
}
pub(crate) fn normalized(s: &str) -> String {
    s.to_lowercase()
        .nfd()
        .filter(|&c| !is_combining_mark(c) && c.is_alphanumeric())
        .collect()
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub taste: HashMap<String, f64>,
    skips: HashMap<String, (u8, u64)>,
    pub hidden: HashSet<String>,
    pub hidden_artists: HashSet<String>,
}
impl Profile {
    pub fn learn(&mut self, t: &Track, seconds: f64, skipped: bool, wave: bool, now: u64) {
        if !seconds.is_finite() || seconds <= 0. {
            return;
        }
        if skipped && wave && (3.0..30.).contains(&seconds) {
            self.skips
                .retain(|_, (_, time)| now.checked_sub(*time).is_some_and(|age| age < 7 * 86400));
            let entry = self.skips.entry(t.id.clone()).or_default();
            *entry = ((entry.0 + 1).min(20), now);
            if self.skips.len() > 200 {
                let first = self
                    .skips
                    .iter()
                    .min_by_key(|(_, (_, time))| *time)
                    .unwrap()
                    .0
                    .clone();
                self.skips.remove(&first);
            }
        }
        let inc = if skipped && seconds < 30. {
            -0.95
        } else if seconds >= 60. {
            0.45
        } else if seconds >= 30. {
            0.24
        } else {
            return;
        };
        let artist = normalized(&t.artist);
        if artist.is_empty() {
            return;
        }
        let weight = self.taste.entry(artist).or_default();
        *weight = (*weight * 0.995 + inc).clamp(-2., 3.);
        if self.taste.len() > 120 {
            let mut all: Vec<_> = self.taste.drain().collect();
            all.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
            self.taste.extend(all.into_iter().take(100));
        }
    }
    pub fn blocked(&self, id: &str, now: u64) -> bool {
        self.skips.get(id).is_some_and(|&(n, time)| {
            n >= 2 && now.checked_sub(time).is_some_and(|age| age < 48 * 3600)
        })
    }
    pub fn arrange(&self, tracks: &[Track], current: &str, now: u64) -> Vec<String> {
        let mut pool: Vec<_> = tracks
            .iter()
            .take(200)
            .enumerate()
            .map(|(i, t)| {
                let backup = t
                    .source
                    .as_ref()
                    .is_some_and(|s| s.eq_ignore_ascii_case("audius"));
                (backup, i, t, normalized(&t.artist))
            })
            .collect();
        pool.sort_by_key(|r| r.0);
        let mut seen = HashSet::new();
        let mut recordings = HashSet::new();
        pool.retain(|(_, _, t, a)| {
            let name = normalized(&t.title);
            t.id != current
                && !self.hidden.contains(&t.id)
                && !self.hidden_artists.contains(a)
                && seen.insert(&t.id)
                && (name.is_empty() || a.is_empty() || recordings.insert((a.clone(), name)))
        });
        let mut out = Vec::new();
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut last = String::new();
        while !pool.is_empty() {
            let score = |i: usize| {
                let (_, rank, t, a) = &pool[i];
                1. / (1. + *rank as f64 * 0.12)
                    + (self.taste.get(a).copied().unwrap_or_default() * 0.29).clamp(-0.85, 0.95)
                    - if self.blocked(&t.id, now) { 2.5 } else { 0. }
                    - counts.get(a).copied().unwrap_or(0) as f64 * 0.19
                    - if !a.is_empty() && a == &last {
                        0.85
                    } else {
                        0.
                    }
            };
            let mut best = 0;
            for i in 1..pool.len() {
                if pool[i].0 == pool[best].0 && score(i) > score(best) {
                    best = i
                }
            }
            let (_, _, t, a) = pool.remove(best);
            out.push(t.id.clone());
            if !a.is_empty() {
                *counts.entry(a.clone()).or_default() += 1
            }
            last = a;
        }
        out
    }
}
pub fn cover(dir: &Path, id: &str) -> PathBuf {
    audio(dir, id).with_extension("art")
}

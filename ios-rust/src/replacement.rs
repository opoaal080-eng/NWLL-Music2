mod matching;
use crate::{
    api::encode,
    library::{Library, Track},
    offline::local,
    playback::Queue,
};
pub use matching::{limit, Matcher, Recording};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::mpsc::Receiver,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Queue,
    Likes,
    List(String),
}
impl Target {
    pub fn label(&self, db: &Library) -> String {
        match self {
            Self::Queue => "В очереди воспроизведения".into(),
            Self::Likes => "В избранном".into(),
            Self::List(id) => format!(
                "В «{}»",
                db.lists
                    .iter()
                    .find(|p| &p.id == id)
                    .map_or("Плейлист", |p| &p.name)
            ),
        }
    }
}
#[derive(Default)]
pub struct Session {
    pub serial: u64,
    pub original: String,
    pub results: Vec<(u8, String)>,
    pub worker: Option<Receiver<Vec<(u8, String)>>>,
    pub searching: bool,
    pub scanning: VecDeque<String>,
    pub selected: Option<(String, Target)>,
    pub pending: Option<Change>,
    pub message: String,
}
impl Session {
    pub fn eligible(&self, id: &str) -> bool {
        id != self.original && self.pending.is_none() && self.results.iter().any(|(_, v)| v == id)
    }
}
impl Library {
    pub fn targets(&self, original: &str, candidate: &str, online: bool) -> Vec<Target> {
        let mut targets = Vec::new();
        if self.queue.ids.iter().any(|id| id == original) {
            targets.push(Target::Queue)
        }
        if !online || local(candidate) || local(original) {
            return targets;
        }
        if self.likes.iter().any(|id| id == original)
            && !self.pending.contains_key(original)
            && !self.pending.contains_key(candidate)
        {
            targets.push(Target::Likes)
        }
        for list in &self.lists {
            if self
                .contents
                .get(&list.id)
                .is_some_and(|ids| ids.iter().any(|id| id == original))
            {
                targets.push(Target::List(list.id.clone()))
            }
        }
        targets
    }
    pub fn playlist_snapshot(&mut self, id: &str, rows: Vec<Track>, version: u64) -> Vec<String> {
        let ids = self.merge(rows);
        self.store_playlist(id, ids, version)
    }
    pub(crate) fn store_playlist(
        &mut self,
        id: &str,
        mut ids: Vec<String>,
        version: u64,
    ) -> Vec<String> {
        if version >= 2 {
            self.preferred.lists.remove(id);
        } else if let Some(order) = self.preferred.lists.get_mut(id) {
            ids = ordered(&ids, order);
            order.clone_from(&ids);
        }
        self.contents.insert(id.into(), ids.clone());
        ids
    }
    pub fn finish_change(&mut self, c: &Change, ids: Vec<String>, version: u64) {
        let desired = replacing(&c.before, &c.old, &c.new);
        match &c.target {
            Target::Likes => {
                self.preferred.likes = desired;
                self.sync_likes(ids);
                if let Some(old) = self
                    .sound
                    .get(&c.old)
                    .copied()
                    .filter(|_| !self.sound.get(&c.new).is_some_and(|s| s.enabled))
                {
                    self.sound.insert(c.new.clone(), old);
                }
            }
            Target::List(id) => {
                let ids = if version >= 2 || c.stage == Stage::Atomic {
                    self.preferred.lists.remove(id);
                    ids
                } else {
                    let ids = ordered(&ids, &desired);
                    self.preferred.lists.insert(id.clone(), ids.clone());
                    ids
                };
                self.contents.insert(id.clone(), ids);
            }
            Target::Queue => {}
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferred {
    pub likes: Vec<String>,
    pub lists: HashMap<String, Vec<String>>,
}
/// Server membership remains authoritative. Local order only arranges its members.
pub fn ordered(canonical: &[String], preferred: &[String]) -> Vec<String> {
    let members: HashSet<_> = canonical.iter().collect();
    let mut seen = HashSet::new();
    let kept: Vec<_> = preferred
        .iter()
        .filter(|id| members.contains(id) && seen.insert(*id))
        .cloned()
        .collect();
    canonical
        .iter()
        .filter(|id| seen.insert(*id))
        .cloned()
        .chain(kept)
        .collect()
}
pub fn replacing(ids: &[String], old: &str, new: &str) -> Vec<String> {
    if old == new || !ids.iter().any(|id| id == old) {
        return ids.to_vec();
    }
    let mut seen = HashSet::new();
    ids.iter()
        .map(String::as_str)
        .filter(|id| *id != new)
        .map(|id| if id == old { new } else { id })
        .filter(|id| seen.insert(*id))
        .map(str::to_owned)
        .collect()
}
impl Queue {
    pub fn audition(&mut self, id: &str) -> bool {
        if self.current().is_none() {
            self.start(&[id.into()], 0, false);
            return true;
        }
        if !self.ids.iter().any(|v| v == id) && !self.insert(id, true) {
            return false;
        }
        if let Some(i) = self.ids.iter().position(|v| v == id) {
            self.select(i);
            return true;
        }
        false
    }
    pub fn replace_recording(&mut self, old: &str, new: &str) -> bool {
        if old == new || new.is_empty() || !self.ids.iter().any(|id| id == old) {
            return false;
        }
        let Some(current) = self.current() else {
            return false;
        };
        let replacing_current = current == old;
        let previewing = current == new;
        if replacing_current {
            self.position = 0.;
            self.remaining = 0;
        }
        // Collapse the auditioned copy only. Keep other repeat entries
        // and track the actual index, even for a repeated current song.
        let mut dest = Vec::with_capacity(self.ids.len());
        let mut index = 0;
        for (i, id) in self.ids.iter().enumerate() {
            if id == new {
                continue;
            }
            if i == self.index || (previewing && id == old) {
                index = dest.len()
            }
            dest.push(if id == old { new.into() } else { id.clone() });
        }
        self.ids = dest;
        self.index = index;
        if self.manual.remove(old) {
            self.manual.insert(new.into());
        }
        self.manual.remove(&self.ids[self.index]);
        self.recent = replacing(&self.recent, old, new);
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Read,
    Add,
    Verify,
    Remove,
    Final,
    Atomic,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub serial: u64,
    pub target: Target,
    pub old: String,
    pub new: String,
    pub stage: Stage,
    pub before: std::sync::Arc<[String]>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Next(Stage),
    Done(Vec<String>, u64),
    Failed,
}
impl Change {
    pub fn new(
        serial: u64,
        target: Target,
        old: String,
        new: String,
        before: Vec<String>,
    ) -> Option<Self> {
        if old == new
            || old.is_empty()
            || new.is_empty()
            || local(&old)
            || local(&new)
            || target == Target::Queue
            || !before.contains(&old)
        {
            return None;
        }
        Some(Self {
            serial,
            target,
            old,
            new,
            stage: Stage::Read,
            before: before.into(),
        })
    }
    pub fn endpoint(&self) -> (&'static str, String) {
        use Stage::*;
        let base = match &self.target {
            Target::Likes => "likes".to_owned(),
            Target::List(id) => format!("playlists/{}/tracks", encode(id)),
            Target::Queue => unreachable!(),
        };
        match self.stage {
            Read | Verify | Final => ("GET", base),
            Add => ("POST", format!("{base}/{}", encode(&self.new))),
            Remove => ("DELETE", format!("{base}/{}", encode(&self.old))),
            Atomic => (
                "POST",
                format!(
                    "{}/replace/{}/{}",
                    base.strip_suffix("/tracks").unwrap_or(&base),
                    encode(&self.old),
                    encode(&self.new)
                ),
            ),
        }
    }
    /// A successful POST alone never authorizes removal. Read back both
    /// memberships and stop on incomplete or contradictory responses.
    pub fn advance(&self, value: &serde_json::Value) -> Outcome {
        use Outcome::*;
        use Stage::*;
        if value["ok"] == false {
            return Failed;
        }
        if matches!(self.stage, Add | Remove) {
            if value["ok"] != true {
                return Failed;
            }
            return Next(if self.stage == Add { Verify } else { Final });
        }
        let Some(ids) = membership(&self.target, value) else {
            return Failed;
        };
        let old = ids.contains(&self.old);
        let new = ids.contains(&self.new);
        let version = value["playlist_order_version"].as_u64().unwrap_or_default();
        match self.stage {
            Read if old && matches!(self.target, Target::List(_)) && version >= 2 => Next(Atomic),
            Read if old => Next(if new { Verify } else { Add }),
            Verify if old && new => Next(Remove),
            Final if new && !old => Done(ids, version),
            Atomic if new && !old && value["ok"] == true => Done(ids, version),
            _ => Failed,
        }
    }
}
fn membership(target: &Target, v: &serde_json::Value) -> Option<Vec<String>> {
    let ids: Vec<String> = match target {
        Target::Queue => return None,
        Target::Likes => serde_json::from_value(v["ids"].clone()).ok()?,
        Target::List(_) => serde_json::from_value::<Vec<Track>>(v["tracks"].clone())
            .ok()?
            .into_iter()
            .map(|t| t.id)
            .collect(),
    };
    ids.iter()
        .all(|id| !id.is_empty() && !local(id))
        .then_some(ids)
}

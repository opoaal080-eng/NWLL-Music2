//! Transient collection selection, queue editing and verified playlist additions.
use crate::{
    api::{encode, ORIGIN},
    library::{Library, Playlist, Track},
    offline::local,
    playback::Queue,
    ui::Page,
};
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};

#[derive(Default)]
pub struct Actions {
    pub selected: Option<HashSet<String>>,
    pub editing_queue: bool,
    pub queue_snapshot: Vec<String>,
    pub transfer: Option<Transfer>,
    pub report: Option<(Page, String)>,
    pub share: Option<Share>,
    pub serial: u64,
}
impl Actions {
    pub fn all_visible(&self, ids: &[String]) -> bool {
        !ids.is_empty()
            && self
                .selected
                .as_ref()
                .is_some_and(|s| ids.iter().all(|id| s.contains(id)))
    }
    pub fn toggle_visible(&mut self, ids: &[String]) {
        let remove = self.all_visible(ids);
        if let Some(selected) = &mut self.selected {
            for id in ids {
                if remove {
                    selected.remove(id);
                } else {
                    selected.insert(id.clone());
                }
            }
        }
    }
    pub fn chosen(&self, ordered: &[String]) -> Vec<String> {
        let Some(selected) = &self.selected else {
            return vec![];
        };
        let mut seen = HashSet::new();
        ordered
            .iter()
            .filter(|id| selected.contains(*id) && seen.insert(*id))
            .cloned()
            .collect()
    }
    pub fn next_serial(&mut self) -> u64 {
        self.serial = self.serial.wrapping_add(1);
        self.serial
    }
}
impl Queue {
    pub fn from_current(&self) -> &[String] {
        self.ids.get(self.index..).unwrap_or_default()
    }
    pub fn clear_upcoming(&mut self, snapshot: &[String]) -> bool {
        if snapshot.len() < 2 || snapshot != self.from_current() {
            return false;
        }
        self.ids.truncate(self.index + 1);
        self.manual.clear();
        true
    }
    pub fn promote(&mut self, i: usize, id: &str) -> bool {
        if self.current().is_none()
            || i <= self.index + 1
            || self.ids.get(i).is_none_or(|v| v != id)
        {
            return false;
        }
        let song = self.ids.remove(i);
        self.manual.insert(song.clone());
        self.ids.insert(self.index + 1, song);
        true
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Create(String),
    Read(String),
    Bulk(String, Vec<String>),
    Single(String, String),
    Verify(String),
}
impl Step {
    pub fn dest(&self) -> Option<&str> {
        match self {
            Self::Create(_) => None,
            Self::Read(id) | Self::Verify(id) | Self::Bulk(id, _) | Self::Single(id, _) => Some(id),
        }
    }
    pub fn endpoint(&self) -> (&'static str, String) {
        match self {
            Self::Create(_) => ("POST", "playlists".into()),
            Self::Read(id) | Self::Verify(id) => {
                ("GET", format!("playlists/{}/tracks", encode(id)))
            }
            Self::Bulk(id, _) => ("POST", format!("playlists/{}/bulk-add", encode(id))),
            Self::Single(id, t) => (
                "POST",
                format!("playlists/{}/tracks/{}", encode(id), encode(t)),
            ),
        }
    }
    pub fn body(&self) -> Value {
        match self {
            Self::Create(name) => json!({"name":name}),
            Self::Bulk(_, ids) => json!({"ids":ids}),
            Self::Single(..) => json!({}),
            _ => Value::Null,
        }
    }
}
pub struct Transfer {
    pub serial: u64,
    pub source: Page,
    pub step: Step,
    pub wanted: Vec<String>,
    pub skipped: usize,
    before: Vec<String>,
    remaining: VecDeque<String>,
    bulk: bool,
}
impl Transfer {
    pub fn new(serial: u64, source: Page, step: Step, ids: &[String]) -> Option<Self> {
        match &step {
            Step::Create(name)
                if matches!(source, Page::Queue | Page::TransferList)
                    && (1..=80).contains(&name.trim().chars().count()) => {}
            Step::Read(dest)
                if !dest.is_empty()
                    && source.collection()
                    && !matches!(&source,Page::List(id) if dest==id) => {}
            _ => return None,
        }
        let mut seen = HashSet::new();
        let wanted: Vec<_> = ids
            .iter()
            .filter(|id| !id.is_empty() && seen.insert(*id) && !local(id))
            .cloned()
            .collect();
        let skipped = seen.len() - wanted.len();
        if wanted.is_empty() {
            return None;
        }
        Some(Self {
            serial,
            source,
            step,
            wanted,
            skipped,
            before: vec![],
            remaining: VecDeque::new(),
            bulk: false,
        })
    }
    fn prepare(&mut self, before: Vec<String>, version: u64) {
        let known: HashSet<_> = before.iter().collect();
        self.remaining = self
            .wanted
            .iter()
            .filter(|id| !known.contains(id))
            .cloned()
            .collect();
        self.bulk = version >= 2;
        if self.bulk {
            self.remaining.make_contiguous().reverse()
        }
        self.before = before;
    }
    fn next_write(&mut self, id: String) {
        self.step = if self.remaining.is_empty() {
            Step::Verify(id)
        } else if self.bulk {
            Step::Bulk(
                id,
                self.remaining
                    .drain(..self.remaining.len().min(200))
                    .collect(),
            )
        } else {
            Step::Single(id, self.remaining.pop_front().unwrap())
        }
    }
    fn finish(&self, db: &mut Library, id: String, tracks: Vec<Track>, version: u64) -> String {
        let after = db.merge(tracks);
        let found: HashSet<_> = after.iter().collect();
        let confirmed = self.wanted.iter().filter(|v| found.contains(v)).count();
        let total = self.wanted.len();
        if version < 2 {
            let before: HashSet<_> = self.before.iter().collect();
            let mut preferred: Vec<_> = self
                .wanted
                .iter()
                .filter(|v| !before.contains(v) && found.contains(v))
                .cloned()
                .collect();
            if !preferred.is_empty() {
                preferred.extend_from_slice(&self.before);
                db.preferred.lists.insert(id.clone(), preferred);
            }
        }
        db.store_playlist(&id, after, version);
        let mut msg = if confirmed == total && self.source == Page::Queue {
            "Очередь сохранена".into()
        } else {
            format!("В плейлисте подтверждено {confirmed} из {total}")
        };
        if self.skipped > 0 {
            msg.push_str(&format!(" · Личных пропущено {}", self.skipped))
        }
        msg
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Progress {
    Stale,
    Continue,
    Finished,
}
impl Library {
    /// A mutation response can be lost after a successful write. Stop sending
    /// chunks on any error and check actual membership with a fresh GET.
    pub fn transfer_reply(&mut self, serial: u64, step: Step, status: isize, v: Value) -> Progress {
        let state = &mut self.session.browse.actions;
        if !state
            .transfer
            .as_ref()
            .is_some_and(|t| t.serial == serial && t.step == step)
        {
            return Progress::Stale;
        }
        let mut t = state.transfer.take().unwrap();
        let ok = (200..300).contains(&status) && status != 202 && v["ok"] != false;
        let version = v["playlist_order_version"].as_u64().unwrap_or_default();
        let tracks = || {
            serde_json::from_value::<Vec<Track>>(v["tracks"].clone())
                .ok()
                .filter(|rows| ok && rows.iter().all(|r| !r.id.is_empty() && !local(&r.id)))
        };
        let failure = "Не удалось проверить плейлист. Проверь подключение";
        let result = match step {
            Step::Create(_) => {
                let created = serde_json::from_value::<Playlist>(v.clone())
                    .ok()
                    .or_else(|| serde_json::from_value(v["playlist"].clone()).ok());
                if let Some(p) = created
                    .filter(|p| ok && !p.id.is_empty() && !self.lists.iter().any(|a| a.id == p.id))
                {
                    t.step = Step::Read(p.id.clone());
                    self.lists.push(p);
                    None
                } else {
                    Some("Создание плейлиста не подтверждено".into())
                }
            }
            Step::Read(id) => {
                if let Some(rows) = tracks() {
                    let ids = self.playlist_snapshot(&id, rows, version);
                    t.prepare(ids, version);
                    t.next_write(id);
                    None
                } else {
                    Some(failure.into())
                }
            }
            Step::Bulk(id, _) | Step::Single(id, _) => {
                if ok && (v["ok"] == true || status == 204) {
                    t.next_write(id)
                } else {
                    t.step = Step::Verify(id)
                }
                None
            }
            Step::Verify(id) => Some(match tracks() {
                Some(rows) => t.finish(self, id, rows, version),
                None => "Сервер не подтвердил результат. Проверь плейлист".into(),
            }),
        };
        let state = &mut self.session.browse.actions;
        if let Some(msg) = result {
            state.report = Some((t.source, msg));
            Progress::Finished
        } else {
            state.transfer = Some(t);
            Progress::Continue
        }
    }
}
pub struct Share {
    pub serial: u64,
    pub page: Page,
    pub playlist: Option<String>,
    pub ids: Vec<String>,
}
impl Share {
    pub fn body(&self) -> Value {
        json!({"kind":if self.playlist.is_some(){"playlist"}else{"likes"},"playlist_id":self.playlist.as_deref().unwrap_or_default()})
    }
}
/// Use only same-origin HTTPS paths issued by the server.
pub fn hosted_url(raw: &str) -> Option<String> {
    if raw.contains(['\\', '\r', '\n']) {
        return None;
    }
    let path = raw.trim();
    let path = path.strip_prefix(ORIGIN).unwrap_or(path);
    if !path.starts_with('/')
        || path.starts_with("//")
        || path.len() < 2
        || path.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    Some(format!("{ORIGIN}{path}"))
}
pub fn text_export(db: &Library, playlist: Option<&str>, ids: &[String]) -> Option<String> {
    if ids.is_empty() {
        return None;
    }
    let name = playlist
        .map(|id| {
            db.lists
                .iter()
                .find(|p| p.id == id)
                .map_or("Плейлист", |p| &p.name)
        })
        .unwrap_or("Избранное");
    let mut lines = vec![
        format!("🎵 {name}"),
        "Nightwell Music".into(),
        String::new(),
    ];
    for (i, id) in ids.iter().take(300).enumerate() {
        let (title, artist) = crate::ui::track_names(db, id);
        lines.push(format!("{}. {artist} — {title}", i + 1))
    }
    if ids.len() > 300 {
        lines.push(format!("И ещё {}", crate::ui::track_count(ids.len() - 300)))
    }
    Some(lines.join("\n"))
}

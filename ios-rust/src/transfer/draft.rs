use super::*;
use serde_json::json;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Task {
    Catalog(String),
    Search(&'static str, String),
    Commit,
    Add(String, String),
}
impl Task {
    pub fn endpoint(&self) -> (&'static str, String) {
        use crate::api::encode;
        match self {
            Task::Catalog(r) => (
                "GET",
                if r.is_empty() {
                    "v2/transfer/catalog".into()
                } else {
                    format!("v2/transfer/catalog?since={}", encode(r))
                },
            ),
            Task::Search(p, q) => (
                "GET",
                format!(
                    "tracks?q={}{}",
                    encode(q),
                    if p.is_empty() {
                        String::new()
                    } else {
                        format!("&provider={p}")
                    }
                ),
            ),
            Task::Commit => ("POST", "v2/transfer/commit".into()),
            Task::Add(list, id) => (
                "POST",
                format!("playlists/{}/tracks/{}", encode(list), encode(id)),
            ),
        }
    }
    pub fn timeout(&self) -> f64 {
        match self {
            Task::Catalog(_) => 60.,
            Task::Commit => 45.,
            Task::Search("", _) => 12.,
            _ => 10.,
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Cache {
    pub revision: String,
    pub tracks: Vec<Track>,
}
#[derive(Deserialize)]
struct Delta {
    schema: u32,
    revision: String,
    full: bool,
    tracks: Vec<Track>,
    removed: Vec<String>,
}
impl Cache {
    pub fn update(&mut self, v: Value) -> Result<(), &'static str> {
        let error = "Некорректная версия каталога. Повтори перенос.";
        let page: Delta = serde_json::from_value(v).map_err(|_| error)?;
        if page.schema != 2 || page.revision.is_empty() || (!page.full && self.revision.is_empty())
        {
            return Err(error);
        }
        let mut rows = std::collections::BTreeMap::new();
        if !page.full {
            for t in self.tracks.drain(..) {
                rows.insert(t.id.clone(), t);
            }
        }
        for id in page.removed {
            rows.remove(&id);
        }
        for t in page.tracks {
            rows.insert(t.id.clone(), t);
        }
        self.tracks = rows.into_values().collect();
        self.revision = page.revision;
        Ok(())
    }
    pub fn manual(&self, query: &str) -> Vec<Track> {
        use crate::search::key;
        let q = key(query);
        if q.is_empty() {
            return vec![];
        }
        let mut hits = vec![];
        for t in &self.tracks {
            let title = key(&t.title);
            let artist = key(&t.artist);
            let text = format!(
                "{artist} {title} {}",
                key(t
                    .metadata
                    .get("metadata_artist")
                    .and_then(Value::as_str)
                    .unwrap_or_default())
            );
            if valid_id(&t.id) && q.split_whitespace().all(|w| text.contains(w)) {
                let score = if title == q {
                    120
                } else if format!("{artist} {title}") == q || format!("{title} {artist}") == q {
                    140
                } else if text.contains(&q) {
                    100
                } else {
                    70
                };
                hits.push((std::cmp::Reverse(score), t))
            }
        }
        hits.sort_by_key(|x| x.0);
        hits.into_iter().take(60).map(|(_, t)| t.clone()).collect()
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Item {
    pub original: Track,
    pub hit: Hit,
    pub skipped: bool,
    pub attempted: bool,
    pub reason: String,
}
impl Item {
    pub fn retryable(&self) -> bool {
        self.hit.id.is_none() && !self.hit.ambiguous && !self.skipped
    }
    pub fn reason(&self) -> &str {
        if self.skipped {
            "Пропущено вручную"
        } else if self.hit.ambiguous {
            "Несколько разных записей, нужна проверка"
        } else if self.reason.is_empty() {
            "Не найдено надёжного совпадения"
        } else {
            &self.reason
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Draft {
    pub name: String,
    pub request_id: String,
    pub mode: Mode,
    pub neural: bool,
    pub items: Vec<Item>,
    pub frozen: Option<Value>,
    pub playlist: Option<String>,
    pub saved: HashSet<String>,
}
impl Draft {
    pub fn missing_text(&self) -> String {
        self.items
            .iter()
            .filter(|item| item.hit.id.is_none())
            .map(|item| format!("{} — {}", item.original.artist, item.original.title))
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn ids(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        self.items
            .iter()
            .filter_map(|i| i.hit.id.as_ref())
            .filter(|id| seen.insert(*id))
            .cloned()
            .collect()
    }
    pub fn batch(&mut self) -> Vec<usize> {
        if self.frozen.is_some() {
            return vec![];
        }
        if !self.items.iter().any(|i| i.retryable() && !i.attempted) {
            for i in &mut self.items {
                i.attempted = false
            }
        }
        self.items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.retryable() && !i.attempted)
            .map(|(i, _)| i)
            .take(10)
            .collect()
    }
    pub fn editable(&self) -> bool {
        self.frozen.is_none() || self.playlist.is_some()
    }
    pub fn choose(&mut self, i: usize, id: &str) -> bool {
        if !self.editable() || !valid_id(id) {
            return false;
        }
        let Some(row) = self.items.get_mut(i).filter(|x| x.hit.id.is_none()) else {
            return false;
        };
        row.hit = Hit::matched(id, "manual", 1.);
        row.skipped = false;
        row.reason.clear();
        if self.playlist.is_some() {
            self.saved.insert(id.into());
        }
        true
    }
    pub fn commit(&mut self) -> Result<Value, &'static str> {
        if self.playlist.is_some() {
            return Err("Плейлист уже сохранён");
        }
        if let Some(body) = &self.frozen {
            return Ok(body.clone());
        }
        let ids = self.ids();
        let name = self.name.trim();
        if name.is_empty()
            || name.chars().count() > 80
            || ids.is_empty()
            || self.request_id.is_empty()
        {
            return Err("Укажи название до 80 символов и выбери треки");
        }
        let body = json!({"name":name,"request_id":self.request_id,"track_ids":ids});
        self.frozen = Some(body.clone());
        Ok(body)
    }
    pub fn confirm(&mut self, v: Value) -> Result<(), &'static str> {
        #[derive(Deserialize)]
        struct Receipt {
            id: String,
            track_ids: Vec<String>,
            rejected: Vec<String>,
        }
        let r: Receipt =
            serde_json::from_value(v).map_err(|_| "Не удалось подтвердить сохранение")?;
        if r.id.is_empty() || self.frozen.is_none() {
            return Err("Нет подтверждения сохранения");
        }
        self.playlist = Some(r.id);
        self.saved = r.track_ids.into_iter().collect();
        for item in &mut self.items {
            if item
                .hit
                .id
                .as_ref()
                .is_some_and(|id| r.rejected.contains(id))
            {
                item.hit = Hit::default();
                item.reason = "Запись больше недоступна. Выбери замену.".into()
            }
        }
        Ok(())
    }
}
#[derive(Default)]
pub struct Panel {
    pub history_open: bool,
    pub missing_open: bool,
    pub counts: Option<(usize, usize, usize)>,
    pub file: String,
    pub rows: Vec<Track>,
    pub busy: bool,
    pub progress: String,
    pub manual: Option<usize>,
    pub query: String,
    pub choices: Vec<Track>,
    pub saving: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    History,
    Missing,
    ShareMissing,
    Mode(usize),
    Neural(usize),
    Start,
    Retry,
    Stop,
    Save,
    Manual(usize),
    Lookup(bool),
    Choose(usize),
    Skip,
    Close,
}

/// Only the latest draft needs original metadata. History stores counts and links.
#[derive(Serialize, Deserialize)]
pub struct Summary {
    pub request_id: String,
    pub name: String,
    pub matched: usize,
    pub total: usize,
    pub playlist: Option<String>,
}
impl Draft {
    pub fn remember(&self, history: &mut Vec<Summary>) {
        if self.items.is_empty() {
            return;
        }
        history.retain(|e| e.request_id != self.request_id);
        history.insert(
            0,
            Summary {
                request_id: self.request_id.clone(),
                name: self.name.clone(),
                matched: self.items.iter().filter(|i| i.hit.id.is_some()).count(),
                total: self.items.len(),
                playlist: self.playlist.clone(),
            },
        );
        history.truncate(10)
    }
}

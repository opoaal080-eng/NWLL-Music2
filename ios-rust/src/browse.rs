mod listening;
use crate::{
    collections::key,
    library::{Library, Playlist},
    ui::{track_names, Page},
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    #[default]
    Original,
    Title,
    Artist,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub pins: Vec<String>,
    pub alphabetical: bool,
    pub likes_order: Order,
    pub playlist_order: Order,
    pub offline_order: Order,
    pub recent: Vec<String>,
    listens: VecDeque<Listen>,
    outbox: listening::Outbox,
    #[serde(skip)]
    pub(crate) revision: u64,
    #[serde(skip)]
    ranking: std::cell::RefCell<Option<Ranking>>,
}
struct Ranking {
    days: u64,
    from: u64,
    until: u64,
    ids: Vec<String>,
}
#[derive(Serialize, Deserialize)]
struct Listen {
    id: String,
    at: u64,
    seconds: f64,
    session: String,
}

/// Only the library branch is suspended. Modal pages and navigation from
/// Search are not part of the library, even when they display the same artist.
pub struct LibraryTab {
    pub stack: Vec<(Page, usize)>,
    pub positions: HashMap<(Page, usize), f64>,
    pub query: Option<String>,
    pub artist_tracks: Vec<String>,
}
impl LibraryTab {
    pub fn capture(
        current: &Page,
        offset: usize,
        stack: &[(Page, usize)],
        positions: &HashMap<(Page, usize), f64>,
        query: Option<String>,
        artist_tracks: &[String],
    ) -> Option<Self> {
        if stack.first().map_or(current, |(p, _)| p) != &Page::Library {
            return None;
        }
        let mut path = stack.to_vec();
        path.push((current.clone(), offset));
        path.retain(|(p, _)| {
            p.collection()
                || matches!(
                    p,
                    Page::Library
                        | Page::Lists
                        | Page::Catalog
                        | Page::Daily
                        | Page::Smart
                        | Page::Artists
                )
        });
        let positions = path
            .iter()
            .map(|k| (k.clone(), positions.get(k).copied().unwrap_or_default()))
            .collect();
        let artist = path.iter().any(|(p, _)| matches!(p, Page::Artist(_)));
        Some(Self {
            stack: path,
            positions,
            query,
            artist_tracks: if artist {
                artist_tracks.to_vec()
            } else {
                vec![]
            },
        })
    }

    pub fn destination(&mut self, db: &Library) -> (Page, usize) {
        // A playlist may have been deleted while the tab was away.
        if let Some(i) = self.stack.iter().position(|(page, _)| match page {
            Page::List(id) => !db.lists.iter().any(|list| &list.id == id),
            Page::Selection(id) => !db.daily.playlists.iter().any(|list| &list.id == id),
            Page::Rule(id) => !db.session.smart.iter().any(|list| &list.id == id),
            _ => false,
        }) {
            self.stack.truncate(i);
            self.query = None;
            self.positions.retain(|key, _| self.stack.contains(key));
        }
        self.stack.pop().unwrap_or((Page::Library, 0))
    }
}

#[derive(Default)]
pub struct Session {
    pub library_tab: Option<LibraryTab>,
    pub actions: crate::batch::Actions,
    pub failed_downloads: std::collections::BTreeMap<String, String>,
    pub task: Option<(String, ListTask)>,
    pub premium_until: u64,
    pub family_until: u64,
    pub rhythm: Option<(Vec<String>, bool)>,
    pub wave_serial: u64,
    pub query: Option<String>,
    pub days: u64,
    pub shown: Vec<String>,
    pub downloads: VecDeque<String>,
    pub copying: Option<CopyPlan>,
    pub editing: HashSet<String>,
}
#[derive(Default)]
pub struct CopyPlan {
    pub source: String,
    pub dest: String,
    pub expected: Vec<String>,
    pub remaining: VecDeque<String>,
}
impl CopyPlan {
    pub fn prepare(&mut self, ids: Vec<String>, version: u64) {
        self.remaining = ids.iter().cloned().collect();
        if version >= 2 {
            self.remaining.make_contiguous().reverse()
        }
        self.expected = ids;
    }
    pub fn verified(&self, ids: &[String]) -> bool {
        !self.dest.is_empty()
            && self.dest != self.source
            && ids.len() == self.expected.len()
            && ids.iter().collect::<HashSet<_>>() == self.expected.iter().collect()
    }
}
pub fn copy_name(name: &str, lists: &[Playlist]) -> String {
    let base = name.trim().chars().take(70).collect::<String>();
    let names: HashSet<_> = lists.iter().map(|p| key(&p.name)).collect();
    for i in 1..=lists.len() + 1 {
        let suffix = if i == 1 {
            " (копия)".to_owned()
        } else {
            format!(" (копия {i})")
        };
        let candidate = format!(
            "{}{}",
            base.chars()
                .take(80 - suffix.chars().count())
                .collect::<String>(),
            suffix
        );
        if !names.contains(&key(&candidate)) {
            return candidate;
        }
    }
    unreachable!()
}
// The two trailing fields are absent on older releases.
#[derive(Deserialize)]
struct Position(
    Option<String>,
    f64,
    #[serde(default)] Option<Listen>,
    #[serde(default)] Option<listening::Outbox>,
);

impl Preferences {
    // Track changes still save the entire library. In between, only the
    // current listen and the bounded queue of pending reports can change.
    pub(crate) fn checkpoint(
        &self,
        current: Option<&str>,
        pos: f64,
    ) -> serde_json::Result<Vec<u8>> {
        let last = self
            .listens
            .back()
            .filter(|l| Some(l.id.as_str()) == current);
        serde_json::to_vec(&(current, pos, last, &self.outbox))
    }

    pub(crate) fn restore_checkpoint(
        &mut self,
        current: Option<&str>,
        bytes: &[u8],
    ) -> Option<f64> {
        let Position(id, pos, last, outbox) = serde_json::from_slice(bytes).ok()?;
        if id.as_deref() != current || !pos.is_finite() || pos < 0. {
            return None;
        }
        if let Some(l) = last.filter(|l| Some(l.id.as_str()) == current) {
            self.listen(&l.id, &l.session, l.at, l.seconds);
        }
        if let Some(outbox) = outbox {
            self.outbox = outbox;
        }
        Some(pos)
    }
    pub(crate) fn sessions(&self) -> impl Iterator<Item = (&str, u64, f64)> {
        self.listens
            .iter()
            .map(|s| (s.id.as_str(), s.at, s.seconds))
    }
    fn history_changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.ranking.get_mut().take();
    }
    pub fn forget(&mut self, id: &str) {
        self.history_changed();
        self.listens.retain(|v| v.id != id);
        self.outbox.forget(id)
    }
    pub fn remember(&mut self, s: &str) {
        let s = s.trim();
        if !(2..=128).contains(&s.chars().count()) {
            return;
        }
        let k = key(s);
        self.recent.retain(|v| key(v) != k);
        self.recent.insert(0, s.into());
        self.recent.truncate(8)
    }
    pub fn toggle_pin(&mut self, id: String) {
        if self.pins.contains(&id) {
            self.pins.retain(|v| *v != id)
        } else {
            self.pins.insert(0, id)
        }
    }
    pub fn playlists<'a>(&self, lists: &'a [Playlist]) -> Vec<&'a Playlist> {
        let mut items: Vec<_> = lists.iter().collect();
        let pins: HashMap<_, _> = self
            .pins
            .iter()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        items.sort_by_cached_key(|p| {
            (
                pins.get(&p.id).copied().unwrap_or(usize::MAX),
                self.alphabetical.then(|| key(&p.name)),
            )
        });
        items
    }
    pub fn order(&self, page: &Page) -> Order {
        match page {
            Page::Likes => self.likes_order,
            Page::List(_) => self.playlist_order,
            Page::Downloads => self.offline_order,
            _ => Order::Original,
        }
    }
    pub fn listen(&mut self, id: &str, session: &str, at: u64, seconds: f64) {
        if !seconds.is_finite() || seconds <= 0. || id.is_empty() {
            return;
        }
        if let Some(last) = self
            .listens
            .back_mut()
            .filter(|v| v.session == session && v.id == id)
        {
            if last.at == at && last.seconds == seconds {
                return;
            }
            last.seconds = seconds;
            last.at = at;
            self.history_changed();
            return;
        }
        self.history_changed();
        while self.listens.len() >= 16000 {
            self.listens.pop_front();
        }
        self.listens.push_back(Listen {
            id: id.into(),
            at,
            seconds,
            session: session.into(),
        })
    }
    pub fn ranked(&self, days: u64, now: u64) -> Vec<String> {
        let days = days.min(30);
        let mut slot = self.ranking.borrow_mut();
        if let Some(r) = slot.as_ref() {
            if r.days == days && (r.from..r.until).contains(&now) {
                return r.ids.clone();
            }
        }
        // Also expire when a future-dated listen enters the window.
        let mut until = u64::MAX;
        let mut totals: HashMap<&String, (f64, usize)> = HashMap::new();
        for l in &self.listens {
            if l.at > now {
                until = until.min(l.at);
            } else if now - l.at < days * 86400 {
                until = until.min(l.at.saturating_add(days * 86400));
                let v = totals.entry(&l.id).or_default();
                v.0 += l.seconds;
                v.1 += 1;
            }
        }
        let mut entries: Vec<_> = totals.into_iter().collect();
        entries.sort_by(|(a, (ta, na)), (b, (tb, nb))| {
            tb.total_cmp(ta).then(nb.cmp(na)).then(a.cmp(b))
        });
        let ids: Vec<_> = entries.into_iter().map(|(id, _)| id.clone()).collect();
        *slot = Some(Ranking {
            days,
            from: now,
            until,
            ids: ids.clone(),
        });
        ids
    }
}
pub fn project(db: &Library, page: &Page, ids: &[String], online: bool, now: u64) -> Vec<String> {
    project_inner(db, page, ids, online, now, true)
}
pub fn unfiltered(
    db: &Library,
    page: &Page,
    ids: &[String],
    online: bool,
    now: u64,
) -> Vec<String> {
    project_inner(db, page, ids, online, now, false)
}
fn project_inner(
    db: &Library,
    page: &Page,
    ids: &[String],
    online: bool,
    now: u64,
    filter: bool,
) -> Vec<String> {
    if !page.collection() {
        return ids.to_vec();
    }
    let state = &db.session.browse;
    let history = *page == Page::History;
    let ranked = history && state.days != 0;
    let mut out = if ranked {
        db.browse.ranked(state.days, now)
    } else {
        ids.to_vec()
    };
    if !online || out.iter().any(|id| crate::offline::local(id)) {
        let offline: HashSet<_> = db.downloads.iter().collect();
        out.retain(|id| (online && !crate::offline::local(id)) || offline.contains(id))
    }
    if let Some(q) = state
        .query
        .as_deref()
        .filter(|q| filter && !q.trim().is_empty())
    {
        let q = key(q);
        out.retain(|id| {
            db.tracks.get(id).is_some_and(|t| {
                let text = key(&format!(
                    "{} {} {}",
                    t.title,
                    t.artist,
                    t.album.as_deref().unwrap_or("")
                ));
                q.split_whitespace().all(|word| text.contains(word))
            })
        })
    }
    let order = if *page == Page::Likes && state.premium_until.max(state.family_until) <= now {
        Order::Original
    } else {
        db.browse.order(page)
    };
    if order != Order::Original {
        out.sort_by_cached_key(|id| {
            let (title, artist) = track_names(db, id);
            let pair = (key(&title), key(&artist));
            if order == Order::Title {
                pair
            } else {
                (pair.1, pair.0)
            }
        })
    }

    out
}
pub fn suggestions(db: &Library, ids: &[String], query: &str) -> (Vec<String>, Vec<String>) {
    let q = key(query);
    let mut hints = vec![];
    let mut people = vec![];
    if q.chars().count() < 2 {
        return (hints, people);
    }
    let mut seen = HashSet::new();
    let mut artists = HashSet::new();
    for t in ids.iter().take(80).filter_map(|id| db.tracks.get(id)) {
        if crate::offline::local(&t.id) {
            continue;
        }
        for candidate in [&t.title, &t.artist] {
            let k = key(candidate);
            if hints.len() < 3 && k != q && k.contains(&q) && seen.insert(k) {
                hints.push(candidate.trim().into())
            }
        }
        for a in crate::collections::performers(&t.artist) {
            let k = key(&a);
            if people.len() < 3 && k.contains(&q) && artists.insert(k) {
                people.push(a)
            }
        }
        if people.len() == 3 && hints.len() == 3 {
            break;
        }
    }
    (hints, people)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListTask {
    Download,
    Rhythm,
    Share,
}

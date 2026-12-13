use serde::{Deserialize, Serialize};
pub(crate) const CHOICES: [&[(&str, &str)]; 3] = [
    &[
        ("balanced", "На мой вкус"),
        ("discover", "Открытия"),
        ("favorites", "Избранное"),
    ],
    &[
        ("any", "Любое настроение"),
        ("energetic", "Бодрое"),
        ("calm", "Спокойное"),
        ("happy", "Весёлое"),
        ("sad", "Грустное"),
    ],
    &[
        ("any", "Любой язык"),
        ("ru", "Русский"),
        ("foreign", "Иностранный"),
        ("instrumental", "Без слов"),
    ],
];
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Settings([usize; 3]);
impl Settings {
    pub fn choose(&mut self, i: usize, j: usize) {
        if CHOICES.get(i).is_some_and(|row| j < row.len()) {
            self.0[i] = j
        }
    }
    pub fn cycle(&mut self, i: usize) {
        if let Some(options) = CHOICES.get(i) {
            self.0[i] = (self.0[i] % options.len() + 1) % options.len()
        }
    }
    fn choice(&self, i: usize) -> (&'static str, &'static str) {
        let Some(options) = CHOICES.get(i) else {
            return ("", "");
        };
        options.get(self.0[i]).copied().unwrap_or(options[0])
    }
    pub fn label(&self, i: usize) -> &'static str {
        self.choice(i).1
    }
    pub fn query(&self) -> String {
        format!(
            "character={}&mood={}&language={}",
            self.choice(0).0,
            self.choice(1).0,
            self.choice(2).0
        )
    }
}

use crate::library::{normalized, Library, Track};
use std::collections::{HashMap, HashSet};
fn tokens(t: &Track) -> impl Iterator<Item = String> + '_ {
    t.title
        .split(|c: char| !c.is_alphanumeric())
        .chain(t.artist.split(|c: char| !c.is_alphanumeric()))
        .filter(|s| s.chars().count() >= 4)
        .map(normalized)
}
pub fn seed_artists(db: &Library, seeds: &[String]) -> Vec<String> {
    let mut freq = HashMap::new();
    for (i, t) in seeds
        .iter()
        .take(400)
        .filter_map(|id| db.tracks.get(id))
        .enumerate()
    {
        let a = normalized(&t.artist);
        if a.is_empty() || a == "unknown" {
            continue;
        }
        freq.entry(a).or_insert((0usize, i, &t.artist)).0 += 1;
    }
    let mut counts: Vec<_> = freq.into_values().collect();
    counts.sort_by_key(|(n, i, _)| (std::cmp::Reverse(*n), *i));
    counts
        .into_iter()
        .take(4)
        .map(|(_, _, s)| s.clone())
        .collect()
}
/// NightwellSeededRhythm. Prefer primary providers, then similarity, then original order.
pub fn similar<'a>(
    db: &Library,
    seeds: &[String],
    pool: impl Iterator<Item = &'a String>,
) -> Vec<String> {
    let tracks: Vec<_> = seeds
        .iter()
        .take(400)
        .filter_map(|id| db.tracks.get(id))
        .collect();
    if tracks.is_empty() {
        return vec![];
    }
    let mut seen: HashSet<_> = seeds.iter().collect();
    let artists: HashSet<_> = tracks.iter().map(|t| normalized(&t.artist)).collect();
    let albums: HashSet<_> = tracks
        .iter()
        .filter_map(|t| t.album.as_deref().map(normalized))
        .collect();
    let words: HashSet<_> = tracks.iter().take(40).flat_map(|t| tokens(t)).collect();
    let mut ranked = Vec::new();
    for id in pool {
        if !seen.insert(id) || db.profile.hidden.contains(id) {
            continue;
        }
        let Some(t) = db.tracks.get(id) else { continue };
        let artist = normalized(&t.artist);
        if db.profile.hidden_artists.contains(&artist) {
            continue;
        }
        let mut score = if !artist.is_empty() && artists.contains(&artist) {
            7.
        } else {
            0.
        };
        if t.album
            .as_deref()
            .map(normalized)
            .is_some_and(|s| !s.is_empty() && albums.contains(&s))
        {
            score += 4.5
        }
        score += (tokens(t).filter(|s| words.contains(s)).count() as f64 * 0.65).min(3.);
        score +=
            (db.profile.taste.get(&artist).copied().unwrap_or_default() * 0.35).clamp(-1.2, 1.);
        if score >= 0.7 {
            let backup = t
                .source
                .as_ref()
                .is_some_and(|s| s.eq_ignore_ascii_case("audius"));
            ranked.push((backup, score, artist, normalized(&t.title), id))
        }
    }
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    let mut counts = HashMap::new();
    let mut recordings = HashSet::new();
    let mut selected = vec![];
    let mut extra = vec![];
    for (backup, _, artist, title, id) in ranked {
        if !recordings.insert((artist.clone(), title)) {
            continue;
        }
        let n = counts.entry(artist.clone()).or_insert(0);
        if *n >= 5 && !artist.is_empty() {
            extra.push((backup, id));
            continue;
        }
        *n += 1;
        selected.push((backup, id));
        if selected.len() == 110 {
            break;
        }
    }
    if selected.len() < 8 {
        selected.extend(extra);
        selected.sort_by_key(|r| r.0)
    }
    selected
        .into_iter()
        .take(110)
        .map(|(_, s)| s.clone())
        .collect()
}

/// Only the owner of the playing queue refills it. A queue generation survives
/// skips but changes when a playlist, a new mix or a remote queue replaces it.
#[derive(Default)]
pub struct Refill {
    generation: u64,
    request: Option<Settings>,
    retry_at: u64,
    failures: u8,
    pub waiting: bool,
}
impl Refill {
    fn align(&mut self, db: &Library) {
        if self.generation != db.queue.generation {
            *self = Self {
                generation: db.queue.generation,
                ..Default::default()
            }
        }
    }
    pub fn wait(&mut self, db: &Library) {
        self.align(db);
        self.waiting = true;
        self.failures = 0;
        self.retry_at = 0;
    }
    pub fn request(&mut self, db: &Library, now: u64) -> Option<(u64, String)> {
        self.align(db);
        let q = &db.queue;
        if !q.wave
            || q.current().is_none()
            || self.request.is_some()
            || now < self.retry_at
            || q.ids.len() - q.index - 1 > 16
        {
            return None;
        }
        self.request = Some(db.wave_settings.clone());
        let mut seen = HashSet::new();
        let exclude = q
            .ids
            .iter()
            .rev()
            .chain(db.history.iter().take(60))
            .chain(db.profile.hidden.iter().take(70))
            .filter(|s| valid_id(s) && seen.insert(*s))
            .take(200)
            .cloned()
            .collect::<Vec<_>>()
            .join(",");
        let artists = seed_artists(
            db,
            &q.ids
                .iter()
                .rev()
                .filter(|id| valid_id(id))
                .take(30)
                .cloned()
                .collect::<Vec<_>>(),
        )
        .join(",");
        Some((
            self.generation,
            format!(
                "{}&exclude={}&artists={}",
                db.wave_settings.query(),
                crate::api::encode(&exclude),
                crate::api::encode(&artists)
            ),
        ))
    }
    pub fn receive(
        &mut self,
        db: &mut Library,
        generation: u64,
        tracks: Vec<Track>,
        now: u64,
    ) -> RefillResult {
        self.align(db);
        if self.generation != generation
            || self.request.take().as_ref() != Some(&db.wave_settings)
            || !db.queue.wave
            || db.queue.current().is_none()
        {
            return RefillResult::Ignore;
        }
        let q = &db.queue;
        let existing: HashSet<_> = q.ids.iter().chain(db.history.iter().take(60)).collect();
        let recording = |t: &Track| (normalized(&t.artist), normalized(&t.title));
        let recordings: HashSet<_> = q
            .ids
            .iter()
            .filter_map(|id| db.tracks.get(id))
            .map(recording)
            .collect();
        let fresh = tracks
            .into_iter()
            .map(|mut t| {
                t.resolve_credit();
                db.session.credits.correct(&mut t);
                t
            })
            .filter(|t| {
                valid_id(&t.id)
                    && !existing.contains(&t.id)
                    && !db.profile.blocked(&t.id, now)
                    && !(db.settings.clean && t.explicit == Some(true))
                    && !recordings.contains(&recording(t))
            })
            .take(200)
            .collect::<Vec<_>>();
        let mut ids = db
            .profile
            .arrange(&fresh, q.current().unwrap_or_default(), now);
        ids.truncate(20);
        if ids.is_empty() {
            self.failures = self.failures.saturating_add(1);
            self.retry_at = now + if self.waiting { 1 } else { 8 };
            if self.waiting && self.failures >= 4 {
                self.waiting = false;
                return RefillResult::Exhausted;
            }
            return RefillResult::Ignore;
        }
        db.merge(fresh);
        db.queue.ids.extend(ids);
        self.failures = 0;
        self.retry_at = now
            + if db.queue.ids.len() - db.queue.index - 1 < 8 {
                2
            } else {
                30
            };
        if std::mem::take(&mut self.waiting) {
            RefillResult::Continue
        } else {
            RefillResult::Added
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum RefillResult {
    Ignore,
    Added,
    Continue,
    Exhausted,
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && !crate::offline::local(id)
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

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

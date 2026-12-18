use crate::library::Track;
use nightwell_core::{top_k, NWSearchRank};
use std::collections::{HashMap, HashSet};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

pub fn blank(raw: &str) -> bool {
    !raw.chars().any(char::is_alphanumeric)
}
pub fn key(raw: &str) -> String {
    const LATIN: [&str; 33] = [
        "a", "b", "v", "g", "d", "e", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p", "r", "s",
        "t", "u", "f", "h", "ts", "ch", "sh", "sch", "", "y", "", "e", "yu", "ya", "e",
    ];
    let text = raw.nfkc().collect::<String>().to_lowercase();
    let mut out = String::new();
    for word in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
    {
        let ru = word
            .chars()
            .filter(|c| matches!(c, 'а'..='я' | 'ё'))
            .count();
        let mixed = ru <= 2 && word.chars().filter(char::is_ascii_alphabetic).count() > ru;
        if !out.is_empty() {
            out.push(' ')
        }
        for c in word.chars() {
            if mixed {
                if let Some(i) = "аеорсухкмтвн".chars().position(|v| v == c) {
                    out.push(b"aeopcyxkmtbh"[i] as char);
                    continue;
                }
            }
            match c {
                'а'..='я' => out.push_str(LATIN[c as usize - 'а' as usize]),
                'ё' => out.push('e'),
                _ => out.push(c),
            }
        }
    }
    out.nfd().filter(|&c| !is_combining_mark(c)).collect()
}
pub(crate) fn phonetic(s: &str) -> String {
    [
        ("shch", "sch"),
        ("kh", "h"),
        ("yo", "e"),
        ("ye", "e"),
        ("iy", "i"),
        ("ii", "i"),
    ]
    .iter()
    .fold(s.to_string(), |s, (a, b)| s.replace(a, b))
}
fn layout(raw: &str) -> String {
    let mut en = "qwertyuiop[]asdfghjkl;'zxcvbnm,.";
    let mut ru = "йцукенгшщзхъфывапролджэячсмитьбю";
    let s = raw.to_lowercase();
    if s.chars().any(|c| ru.contains(c)) {
        std::mem::swap(&mut en, &mut ru)
    }
    let map: HashMap<_, _> = en.chars().zip(ru.chars()).collect();
    s.chars()
        .map(|c| map.get(&c).copied().unwrap_or(c))
        .collect::<String>()
}
fn parts(s: &str) -> (String, HashSet<&str>) {
    let mut core = String::new();
    let mut versions = HashSet::new();
    for token in s.split_whitespace() {
        match token {
            "feat" | "ft" | "featuring" | "official" => break,
            "remaster" | "remastered" | "mp3" | "flac" | "m4a" => continue,
            "live" | "remix" | "cover" | "acoustic" | "instrumental" | "karaoke" | "sped"
            | "slowed" | "reverb" => {
                versions.insert(token);
            }
            "remiks" => {
                versions.insert("remix");
            }
            _ => core.push_str(token),
        }
    }
    (core, versions)
}
fn covers(query: &str, fields: &str) -> bool {
    let mut words = query.split_whitespace().peekable();
    while let Some(w) = words.next() {
        if !fields
            .split_whitespace()
            .any(|v| v == w || words.peek().is_none() && w.chars().count() >= 2 && v.starts_with(w))
        {
            return false;
        }
    }
    true
}
pub struct Query {
    text: String,
    compact: String,
    alternate: String,
    sound: String,
}
impl Query {
    pub fn new(raw: &str) -> Self {
        let text = key(raw);
        Self {
            compact: text.replace(' ', ""),
            alternate: if raw.chars().count() >= 4 {
                key(&layout(raw)).replace(' ', "")
            } else {
                String::new()
            },
            sound: phonetic(&text),
            text,
        }
    }
    pub fn score(&self, title: &str, artist: &str) -> i64 {
        if self.compact.is_empty() {
            return 0;
        }
        let name = key(title);
        let artist = key(artist);
        let fields = format!("{name} {artist}");
        let n = name.replace(' ', "");
        let a = artist.replace(' ', "");
        let exact = |q: &str, name: &str| {
            q == name || q == format!("{a}{name}") || q == format!("{name}{a}")
        };
        let layout =
            !self.alternate.is_empty() && (exact(&self.alternate, &n) || self.alternate == a);
        if !layout && !covers(&self.text, &fields) && !covers(&self.sound, &phonetic(&fields)) {
            return 0;
        }
        if exact(&self.compact, &n) {
            return 10000;
        }
        let (core, v) = parts(&name);
        let (wanted, q) = parts(&self.text);
        let penalty = if v != q { 2200 } else { 0 };
        if !wanted.is_empty() && exact(&wanted, &core) {
            return 10000 - penalty;
        }
        if layout && self.alternate == n {
            return 9200 - penalty;
        }
        if self.compact == a {
            return 8500;
        }
        if self.text.split_whitespace().all(|w| fields.contains(w)) {
            return 7500 - penalty;
        }
        if n.starts_with(&self.compact) {
            return 6800 - penalty;
        }
        if n.contains(&self.compact) || a.contains(&self.compact) {
            return 6000 - penalty;
        }
        6200 - penalty
    }
    pub fn ordered<'a>(
        &self,
        tracks: impl Iterator<Item = &'a Track>,
        owned: &HashSet<String>,
        providers: &HashMap<String, i64>,
        limit: usize,
    ) -> Vec<String> {
        self.ordered_fields(
            tracks.map(|t| (&t.id, t.title.as_str(), t.artist.as_str())),
            owned,
            providers,
            limit,
        )
    }
    pub fn ordered_fields<'a>(
        &self,
        tracks: impl Iterator<Item = (&'a String, &'a str, &'a str)>,
        owned: &HashSet<String>,
        providers: &HashMap<String, i64>,
        limit: usize,
    ) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut ids = Vec::new();
        let mut rows = Vec::new();
        for (id, title, artist) in tracks {
            if !seen.insert(id) {
                continue;
            }
            let score = self.score(title, artist);
            if score > 0 {
                rows.push(NWSearchRank {
                    score,
                    provider: *providers.get(id).unwrap_or(&i64::MAX),
                    owned: owned.contains(id) as u64,
                    offset: ids.len() as u64,
                });
                ids.push(id);
            }
        }
        let k = top_k(&mut rows, limit);
        rows[..k]
            .iter()
            .map(|r| ids[r.offset as usize].clone())
            .collect()
    }
}

pub fn variants(raw: &str) -> Vec<String> {
    let literal = raw.trim();
    let plain = literal
        .nfkc()
        .collect::<String>()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let mut items = vec![
        literal.to_owned(),
        plain.to_lowercase().replace(['э', 'ё'], "е"),
    ];
    if plain.chars().any(|c| matches!(c, 'А'..='я' | 'ё' | 'Ё')) {
        items.push(key(&plain))
    }
    if plain.chars().count() >= 4 {
        items.push(layout(literal))
    }
    items.push(plain);
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|s| s.chars().count() >= 2 && seen.insert(s.to_lowercase()))
        .take(4)
        .collect()
}

#[derive(Default)]
struct Slot {
    attempts: usize,
    failures: usize,
    ready: f64,
    complete: bool,
    snapshot: Vec<String>,
}
#[derive(Default)]
pub struct Plan {
    queries: Vec<String>,
    slots: Vec<Slot>,
    queue: Vec<usize>,
    calls: usize,
    backup: bool,
    matched: bool,
    strong: bool,
}
pub struct Step {
    pub priority: usize,
    pub query: String,
    pub provider: &'static str,
    pub wait: f64,
}
impl Plan {
    pub fn new(query: &str) -> Self {
        let queries = variants(query);
        let n = queries.len();
        Self {
            queries,
            slots: (0..2 * n).map(|_| Slot::default()).collect(),
            queue: (0..n).collect(),
            ..Self::default()
        }
    }
    pub fn next(&mut self, now: f64) -> Option<Step> {
        let n = self.queries.len();
        if n == 0 || self.calls >= 12 || self.strong && self.slots[0].complete {
            return None;
        }
        if !self.backup && (self.queue.is_empty() || self.calls >= 12 - n) {
            if self.matched && self.slots[..n].iter().all(|s| s.complete) {
                return None;
            }
            self.backup = true;
            self.queue = (n..2 * n).collect();
        }
        let choice = self
            .queue
            .iter()
            .position(|&i| self.slots[i].ready <= now)
            .or_else(|| {
                (0..self.queue.len()).min_by(|&a, &b| {
                    self.slots[self.queue[a]]
                        .ready
                        .total_cmp(&self.slots[self.queue[b]].ready)
                })
            })?;
        let priority = self.queue.remove(choice);
        let slot = &mut self.slots[priority];
        self.calls += 1;
        slot.attempts += 1;
        Some(Step {
            priority,
            query: self.queries[priority % n].clone(),
            provider: if self.backup { "audius" } else { "soundcloud" },
            wait: (slot.ready - now).max(0.),
        })
    }
    pub fn failed(&mut self, i: usize, now: f64) {
        let Some(slot) = self.slots.get_mut(i) else {
            return;
        };
        slot.failures += 1;
        if slot.failures == 1 && slot.attempts < 5 {
            slot.ready = now + 1.5;
            self.queue.push(i)
        }
    }
    pub fn received(
        &mut self,
        i: usize,
        mut ids: Vec<String>,
        relevant: bool,
        pending: bool,
        retry: Option<f64>,
        now: f64,
    ) {
        let Some(slot) = self.slots.get_mut(i) else {
            return;
        };
        ids.append(&mut slot.snapshot);
        let mut seen = HashSet::new();
        ids.retain(|id| seen.insert(id.clone()));
        slot.snapshot = ids;
        self.matched |= i < self.queries.len() && relevant;
        if !pending {
            slot.complete = true;
            self.strong |= relevant
        } else if slot.attempts < 5 {
            slot.ready = now + retry.filter(|v| v.is_finite()).unwrap_or(1.5).clamp(1., 4.);
            self.queue.push(i)
        }
    }
    pub fn results(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        self.slots
            .iter()
            .flat_map(|s| s.snapshot.iter())
            .filter(|id| seen.insert(*id))
            .cloned()
            .collect()
    }
}

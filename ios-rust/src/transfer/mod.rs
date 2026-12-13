//! On-device transfer. The source document never leaves the device.
mod model;
mod prepare;
mod similarity;
use crate::library::Track;
pub use model::predict;
pub use prepare::prepare;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use similarity::{grams, Meta, Pair};
use std::collections::{HashMap, HashSet};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Safe,
    #[default]
    Balanced,
    Wide,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct Hit {
    pub id: Option<String>,
    pub method: String,
    pub score: f64,
    pub ambiguous: bool,
}
impl Hit {
    fn matched(id: &str, method: &str, score: f64) -> Self {
        Self {
            id: Some(id.into()),
            method: method.into(),
            score,
            ambiguous: false,
        }
    }
    fn ambiguous() -> Self {
        Self {
            ambiguous: true,
            ..Self::default()
        }
    }
    pub fn exact(&self) -> bool {
        matches!(self.method.as_str(), "isrc" | "exact")
    }
}
impl Mode {
    fn rank(self, p: Pair, neural: bool) -> Option<(f64, &'static str)> {
        let f = p.f;
        if self == Self::Safe && f[12] != 1. {
            return None;
        }
        let (t, a, s, nt, na, ns) = match self {
            Self::Safe => (0.96, 0.94, 0.96, 0.94, 0.93, 0.985),
            Self::Balanced => (0.90, 0.87, 0.91, 0.79, 0.82, 0.96),
            Self::Wide => (0.85, 0.81, 0.87, 0.70, 0.72, 0.92),
        };
        if neural
            && f[0] >= nt
            && f[4] >= na
            && (f[0] >= 0.86 || (f[8] == 1. && f[7] >= 0.65 && f[4] >= 0.93))
            && (f[15] >= 0.32 || f[9] == 1.)
        {
            let prob = predict(&f);
            if prob >= ns {
                return Some((p.score.max(0.55 * p.score + 0.45 * prob), "neural"));
            }
        }
        (f[0] >= t && f[4] >= a && p.score >= s).then_some((p.score, "metadata"))
    }
}
type Index = HashMap<String, Vec<usize>>;
#[derive(Default)]
pub struct Catalog {
    entries: Vec<Meta>,
    titles: Index,
    artists: Index,
    codes: Index,
    grams: Index,
}
fn valid_id(id: &str) -> bool {
    (1..=100).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
fn trigrams(s: &str, prefix: &str) -> impl Iterator<Item = String> {
    let prefix = prefix.to_string();
    grams(s).into_iter().map(move |g| format!("{prefix}:{g}"))
}
impl Catalog {
    pub fn new(rows: &[Track]) -> Self {
        Self::build(rows, || false).expect("uncancelled")
    }
    fn build(rows: &[Track], cancelled: impl Fn() -> bool) -> Result<Self, &'static str> {
        let mut index = Self::default();
        let mut seen = HashSet::new();
        for (i, t) in rows.iter().take(100000).enumerate() {
            if i % 128 == 0 && cancelled() {
                return Err("Остановлено");
            }
            if !valid_id(&t.id) {
                continue;
            }
            let e = Meta::new(t);
            if e.variants.is_empty() || !seen.insert(&t.id) {
                continue;
            }
            let n = index.entries.len();
            if let Some(c) = &e.isrc {
                index.codes.entry(c.clone()).or_default().push(n)
            }
            let push = |map: &mut Index, k: String, limit| {
                let bucket = map.entry(k).or_default();
                if bucket.len() < limit && bucket.last() != Some(&n) {
                    bucket.push(n)
                }
            };
            for v in &e.variants {
                push(&mut index.titles, v.core().into(), usize::MAX);
                for a in &v.credits {
                    push(&mut index.artists, a.clone(), usize::MAX)
                }
                for g in trigrams(v.core(), "t").chain(trigrams(&v.artist, "a")) {
                    push(&mut index.grams, g, 2000)
                }
            }
            index.entries.push(e)
        }
        Ok(index)
    }
    pub fn find(&self, t: &Track, mode: Mode, neural: bool) -> Hit {
        let q = Meta::new(t);
        let entries = &self.entries;
        let mut titles = HashSet::<usize>::new();
        for v in &q.variants {
            if let Some(ids) = self.titles.get(v.core()) {
                titles.extend(ids)
            }
        }
        let mut exact = vec![];
        let mut method = "isrc";
        if let Some(ids) = q.isrc.as_ref().and_then(|c| self.codes.get(c)) {
            exact.extend(
                ids.iter()
                    .copied()
                    .filter(|&n| q.valid(&entries[n]).is_some()),
            )
        }
        if exact.is_empty() {
            method = "exact";
            exact.extend(titles.iter().copied().filter(|&n| {
                q.valid(&entries[n])
                    .is_some_and(|p| p.f[9] == 1. && p.f[10] == 1. && p.f[12] == 1.)
            }))
        }
        if !exact.is_empty() {
            let delta = |n: usize| {
                q.duration.map_or(0., |x| {
                    entries[n].duration.map_or(f64::INFINITY, |y| (x - y).abs())
                })
            };
            exact.sort_by(|&a, &b| {
                delta(a)
                    .total_cmp(&delta(b))
                    .then(entries[a].id.cmp(&entries[b].id))
            });
            let first = exact[0];
            if method != "isrc"
                && exact[1..].iter().any(|&n| {
                    if entries[first].same(&entries[n]) {
                        return false;
                    }
                    let tolerance = (q.duration.unwrap_or_default() * 0.02).max(3.);
                    !(delta(n).is_finite()
                        && delta(first) <= tolerance
                        && delta(n) - delta(first) > tolerance)
                })
            {
                return Hit::ambiguous();
            }
            return Hit::matched(&entries[first].id, method, 1.);
        }
        let mut votes: HashMap<usize, f64> = HashMap::new();
        for n in titles {
            votes.insert(n, 20.);
        }
        for v in &q.variants {
            for a in &v.credits {
                for &n in self.artists.get(a).into_iter().flatten() {
                    *votes.entry(n).or_default() += 3.
                }
            }
            for (field, prefix, weight) in [(v.core(), "t", 3.), (&v.artist, "a", 1.)] {
                let mut keys: Vec<_> = trigrams(field, prefix).collect();
                keys.sort();
                for g in keys {
                    if let Some(ids) = self.grams.get(&g) {
                        let w = weight / ((ids.len() + 2) as f64).log2();
                        for &n in ids {
                            *votes.entry(n).or_default() += w
                        }
                    }
                }
            }
        }
        if entries.len() <= 500 {
            for n in 0..entries.len() {
                *votes.entry(n).or_default() += 1.
            }
        }
        let mut votes: Vec<_> = votes.into_iter().collect();
        votes.sort_by(|(a, x), (b, y)| y.total_cmp(x).then(entries[*a].id.cmp(&entries[*b].id)));
        let mut ranked: Vec<_> = votes
            .into_iter()
            .take(900)
            .filter_map(|(n, _)| {
                let (score, method) = mode.rank(q.valid(&entries[n])?, neural)?;
                Some((score, &entries[n], method))
            })
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.id.cmp(&b.1.id)));
        let Some(&(score, winner, method)) = ranked.first() else {
            return Hit::default();
        };
        let margin = if mode == Mode::Safe { 0.045 } else { 0.025 };
        if ranked[1..]
            .iter()
            .any(|(s, e, _)| score - s < margin && !winner.same(e))
        {
            return Hit::ambiguous();
        }
        Hit::matched(&winner.id, method, score)
    }
}

mod draft;
pub mod worker;
pub use draft::*;
pub mod remote;

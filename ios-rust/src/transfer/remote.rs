use super::*;
use crate::{credits::song, search::key};
use std::{collections::VecDeque, time::Instant};

pub fn queries(t: &Track, mode: Mode) -> Vec<String> {
    let title = similarity::clean(&t.title);
    let primary = similarity::artists(&t.artist)
        .into_iter()
        .next()
        .unwrap_or_else(|| t.artist.clone());
    let mut words: Vec<_> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|x| !x.is_empty())
        .enumerate()
        .collect();
    let mut list = vec![
        format!("{} {}", t.artist, song(&t.title)),
        format!("{primary} {title}"),
    ];
    if title.chars().count() >= 4 {
        list.push(title.clone())
    }
    list.push(key(&format!("{primary} {title}")));
    if words.len() > 2 {
        words.sort_by_key(|(_, w)| std::cmp::Reverse(w.chars().count()));
        words.truncate(2);
        words.sort();
        list.push(format!("{primary} {} {}", words[0].1, words[1].1))
    }
    if primary.chars().count() >= 4 {
        list.push(primary)
    }
    if title.chars().count() >= 4 {
        list.push(key(&title))
    }
    let mut seen = HashSet::new();
    list.into_iter()
        .map(|x| x.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|x| {
            let k = prepare::raw_key(x);
            !k.is_empty() && seen.insert(k)
        })
        .take(match mode {
            Mode::Safe => 3,
            Mode::Balanced => 5,
            Mode::Wide => 7,
        })
        .collect()
}

#[derive(Deserialize, Clone, Default)]
pub struct Page {
    pub tracks: Vec<Track>,
    #[serde(default, rename = "search_pending")]
    pub pending: bool,
    #[serde(rename = "search_retry_after")]
    pub delay: Option<f64>,
}
pub trait Source {
    fn fetch(&self, task: Task) -> Option<Page>;
    fn pause(&self, seconds: f64) -> bool;
}
#[derive(Default)]
struct Pages {
    pages: VecDeque<(String, Page, usize)>,
    bytes: usize,
}
impl Pages {
    fn get(&mut self, source: &impl Source, p: &'static str, q: &str) -> Option<Page> {
        let k = q.to_lowercase();
        if let Some((_, page, _)) = self.pages.iter().find(|r| r.0 == k) {
            return Some(page.clone());
        }
        let page = source.fetch(Task::Search(p, q.into()))?;
        if !page.pending {
            let n = serde_json::to_vec(&page.tracks).ok()?.len();
            if n <= 1_000_000 {
                self.bytes += n;
                self.pages.push_back((k, page.clone(), n));
                while self.bytes > 8_000_000 || self.pages.len() > 64 {
                    self.bytes -= self.pages.pop_front()?.2
                }
            }
        }
        Some(page)
    }
}
#[derive(Default)]
pub struct Providers {
    primary: Pages,
    fallback: Pages,
}
#[derive(Default)]
struct Pool {
    rows: Vec<Track>,
    index: HashMap<String, usize>,
}
impl Pool {
    fn merge(&mut self, rows: &[Track], limit: usize) {
        for t in rows.iter().take(limit) {
            if !valid_id(&t.id) {
                continue;
            }
            if let Some(&i) = self.index.get(&t.id) {
                self.rows[i] = t.clone()
            } else if self.rows.len() < 2000 {
                self.index.insert(t.id.clone(), self.rows.len());
                self.rows.push(t.clone())
            }
        }
    }
    fn rank(&self, t: &Track, m: Mode, neural: bool) -> Hit {
        Catalog::new(&self.rows).find(t, m, neural)
    }
    fn winner(&self, h: &Hit) -> Option<Track> {
        Some(self.rows[*self.index.get(h.id.as_ref()?)?].clone())
    }
}
impl Providers {
    pub fn search(
        &mut self,
        source: &impl Source,
        item: &mut Item,
        m: Mode,
        neural: bool,
    ) -> Option<Track> {
        let t = &item.original;
        let mut primary = Pool::default();
        let mut all = Pool::default();
        let start = Instant::now();
        let mut evidence = false;
        let mut calls = 0;
        let mut complete = 0;
        let variants = queries(t, m);
        'search: for q in &variants {
            for attempt in 1..=7 {
                if calls >= 24 || start.elapsed().as_secs() >= 75 {
                    break 'search;
                }
                calls += 1;
                let first = self.primary.get(source, "soundcloud", q);
                let mut page = first.as_ref();
                if let Some(p) = page {
                    primary.merge(&p.tracks, 500);
                    let h = primary.rank(t, m, neural);
                    if h.exact() {
                        item.hit = h;
                        item.attempted = true;
                        all.merge(&primary.rows, 1000);
                        item.hit = all.rank(t, m, neural);
                        return all.winner(&item.hit);
                    }
                    evidence |= h.ambiguous || (!p.pending && h.id.is_some());
                }
                let fallback;
                let pending = if evidence {
                    all.merge(&primary.rows, 1000);
                    page.is_none_or(|p| p.pending)
                } else if page.is_some_and(|p| p.pending) && attempt < 7 {
                    all.merge(&primary.rows, 1000);
                    true
                } else {
                    fallback = self.fallback.get(source, "audius", q);
                    if let Some(p) = &fallback {
                        page = Some(p);
                        all.merge(&p.tracks, 1000);
                        p.pending
                    } else if let Some(partial) = page {
                        all.merge(&partial.tracks, 1000);
                        true
                    } else if attempt == 1 && source.pause(1.5) {
                        continue;
                    } else {
                        break;
                    }
                };
                if !pending {
                    complete += 1;
                    let hit = all.rank(t, m, neural);
                    if hit.exact() {
                        item.hit = hit;
                        item.attempted = true;
                        return all.winner(&item.hit);
                    }
                    break;
                }
                if attempt < 7
                    && !source.pause(page.and_then(|p| p.delay).unwrap_or(1.5).clamp(1., 4.))
                {
                    return None;
                }
            }
        }
        item.attempted = true;
        item.hit = all.rank(t, m, neural);
        if complete < variants.len() && !item.hit.exact() {
            item.hit.id = None;
            item.reason = "Часть запросов не завершилась. Можно повторить поиск.".into()
        }
        all.winner(&item.hit)
    }
}
pub fn manual(source: &impl Source, q: &str) -> Vec<Track> {
    let mut rows = vec![];
    let mut seen = HashSet::new();
    for i in 0..3 {
        let Some(p) = source.fetch(Task::Search("", q.into())) else {
            break;
        };
        rows.extend(
            p.tracks
                .into_iter()
                .filter(|t| valid_id(&t.id) && seen.insert(t.id.clone())),
        );
        if !p.pending || i == 2 || !source.pause(2.) {
            break;
        }
    }
    rows.truncate(60);
    rows
}

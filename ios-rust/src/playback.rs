use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Default, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Queue {
    #[serde(skip)]
    pub generation: u64,
    pub ids: Vec<String>,
    pub index: usize,
    pub manual: HashSet<String>,
    pub repeat: u8,
    pub shuffle: bool,
    pub smart_shuffle: bool,
    pub remaining: u8,
    pub recent: Vec<String>,
    pub wave: bool,
    /// The collection selected at playback start, independent of the visible page.
    pub source: String,
    pub position: f64,
}

impl Queue {
    pub fn current(&self) -> Option<&str> {
        self.ids.get(self.index).map(String::as_str)
    }
    pub fn start(&mut self, ids: &[String], index: usize, wave: bool) {
        self.start_from(ids, index, wave, "")
    }
    pub fn source_name(&self) -> &str {
        if self.wave {
            "Твой ритм"
        } else {
            self.source.trim()
        }
    }
    pub fn start_from(&mut self, ids: &[String], index: usize, wave: bool, source: &str) {
        if index >= ids.len() {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        self.ids = ids.to_vec();
        self.manual.clear();
        self.recent.clear();
        self.wave = wave;
        self.source = source.trim().to_owned();
        self.select(index);
    }
    pub fn select(&mut self, index: usize) {
        if index >= self.ids.len() {
            return;
        }
        self.remaining = 0;
        self.index = index;
        self.recent.retain(|v| v != &self.ids[index]);
        self.recent.insert(0, self.ids[index].clone());
        if !self.wave {
            self.recent.truncate(50);
        }
        self.position = 0.;
        for id in &self.ids[..=index] {
            if self.manual.is_empty() {
                break;
            }
            self.manual.remove(id);
        }
    }
    /// Original queue positions of selected rhythm tracks still behind the
    /// playhead. A jump, a random starting point or a moved request can leave
    /// unplayed entries in the prefix, so the prefix alone is not history.
    pub fn wave_history(&self) -> Vec<usize> {
        if !self.wave || self.index == 0 || self.current().is_none() {
            return Vec::new();
        }
        let mut positions: std::collections::HashMap<_, _> = self.ids[..self.index]
            .iter()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        positions.remove(&self.ids[self.index]);
        self.recent
            .iter()
            .rev()
            .filter_map(|id| positions.remove(id))
            .collect()
    }
    pub fn insert(&mut self, id: &str, next: bool) -> bool {
        if id.is_empty() || self.current().is_none_or(|current| current == id) {
            return false;
        }
        self.index -= self.ids[..self.index].iter().filter(|x| *x == id).count();
        self.ids.retain(|x| x != id);
        let (mut requests, rest): (Vec<_>, Vec<_>) = self
            .ids
            .drain(self.index + 1..)
            .partition(|x| self.manual.contains(x));
        requests.insert(if next { 0 } else { requests.len() }, id.to_owned());
        self.manual = requests.iter().cloned().collect();
        self.ids.extend(requests);
        self.ids.extend(rest);
        true
    }
    pub fn remove(&mut self, index: usize) {
        if index > self.index && index < self.ids.len() {
            self.manual.remove(&self.ids.remove(index));
        }
    }
    pub fn cycle_shuffle(&mut self) {
        (self.shuffle, self.smart_shuffle) = match (self.shuffle, self.smart_shuffle) {
            (false, _) => (true, false),
            (true, false) => (true, true),
            (true, true) => (false, false),
        };
    }
    pub fn set_count(&mut self, total: u8) {
        self.remaining = if total > 1 { total.min(99) } else { 0 };
        self.repeat = 0;
    }
    /// Preview and swipe commit must choose the same track, including shuffle.
    pub fn next_index(&self, random: usize) -> Option<usize> {
        self.current()?;
        if !self.manual.is_empty() {
            if let Some(i) =
                (self.index + 1..self.ids.len()).find(|&i| self.manual.contains(&self.ids[i]))
            {
                return Some(i);
            }
        }
        if self.shuffle && self.ids.len() > 1 && !self.wave {
            let first = (self.index + 1 + random % (self.ids.len() - 1)) % self.ids.len();
            if self.smart_shuffle {
                let avoid = &self.recent[..self.recent.len().min(self.ids.len() - 1)];
                return (0..self.ids.len())
                    .map(|i| (first + i) % self.ids.len())
                    .find(|&i| i != self.index && !avoid.contains(&self.ids[i]))
                    .or(Some(first));
            }
            return Some(first);
        }
        if self.index + 1 < self.ids.len() {
            Some(self.index + 1)
        } else if self.repeat == 1 && !self.wave {
            Some(0)
        } else {
            None
        }
    }
    pub fn swipe_pages(&self, seed: usize) -> Vec<usize> {
        if self.current().is_none() {
            return vec![];
        }
        let mut pages = Vec::with_capacity(3);
        if self.index > 0 {
            pages.push(self.index - 1)
        }
        pages.push(self.index);
        if let Some(i) = self.next_index(seed).filter(|&i| i != self.index) {
            pages.push(i)
        }
        pages
    }
    /// Only commit when the native pager has reached a whole page. A cancelled
    /// swipe or a completion from a previous track is a no-op.
    pub fn swipe_target(
        &self,
        pages: &[usize],
        origin: &str,
        index: usize,
        width: f64,
        offset: f64,
    ) -> Option<usize> {
        if self.index != index
            || self.current() != Some(origin)
            || !offset.is_finite()
            || !width.is_finite()
            || width <= 0.
        {
            return None;
        }
        let page = (offset / width).round();
        if page < 0. || (offset - page * width).abs() > 1. {
            return None;
        }
        let target = *pages.get(page as usize)?;
        (target != index && target < self.ids.len()).then_some(target)
    }
    pub fn advance(&mut self, automatic: bool, random: usize) -> bool {
        if self.current().is_none() {
            return false;
        }
        if automatic && (self.remaining > 1 || self.repeat == 2 && !self.wave) {
            self.remaining = self.remaining.saturating_sub(1);
            self.position = 0.;
            return true;
        }
        self.remaining = 0;
        let Some(next) = self.next_index(random) else {
            return false;
        };
        self.select(next);
        true
    }
    pub fn previous(&mut self) {
        self.select(if self.position > 3. {
            self.index
        } else {
            self.index.saturating_sub(1)
        });
    }
}
pub fn fraction(position: f64, duration: f64) -> f64 {
    if position.is_finite() && duration.is_finite() && duration > 0. {
        (position / duration).clamp(0., 1.)
    } else {
        0.
    }
}
/// The loading arc shows the buffered part of the track. Until the
/// duration and at least one percent are available, use an indeterminate arc.
pub fn mini_progress(position: f64, duration: f64, loading: Option<f64>) -> (f64, bool) {
    match loading {
        Some(seconds) => {
            let buffer = fraction(seconds, duration);
            if buffer < 0.01 {
                (0.22, true)
            } else {
                (buffer, false)
            }
        }
        None => (fraction(position, duration), false),
    }
}
pub fn clock(seconds: f64) -> String {
    let s = if seconds.is_finite() {
        seconds.clamp(0., i32::MAX as f64) as u32
    } else {
        0
    };
    format!("{}:{:02}", s / 60, s % 60)
}

#[derive(Default)]
pub struct Recovery {
    attempts: u8,
    due: Option<u64>,
}
impl Recovery {
    pub fn schedule(&mut self, now: u64) -> bool {
        if self.due.is_some() {
            return true;
        }
        if self.attempts >= 3 {
            return false;
        }
        self.due = Some(now + (1 << self.attempts));
        self.attempts += 1;
        true
    }
    pub fn ready(&mut self, now: u64) -> bool {
        if self.due.is_some_and(|t| t <= now) {
            self.due = None;
            true
        } else {
            false
        }
    }
}

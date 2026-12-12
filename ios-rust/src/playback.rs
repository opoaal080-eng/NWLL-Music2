use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Default, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Queue {
    pub ids: Vec<String>,
    pub index: usize,
    pub manual: HashSet<String>,
    pub repeat: u8,
    pub shuffle: bool,
    pub smart_shuffle: bool,
    pub remaining: u8,
    pub recent: Vec<String>,
    pub wave: bool,
    pub position: f64,
}

impl Queue {
    pub fn current(&self) -> Option<&str> {
        self.ids.get(self.index).map(String::as_str)
    }
    pub fn start(&mut self, ids: &[String], index: usize, wave: bool) {
        if index >= ids.len() {
            return;
        }
        let first = index
            .saturating_sub(100)
            .min(ids.len().saturating_sub(1000));
        self.ids = ids[first..ids.len().min(first + 1000)].to_vec();
        self.manual.clear();
        self.recent.clear();
        self.wave = wave;
        self.select(index - first);
    }
    pub fn select(&mut self, index: usize) {
        if index >= self.ids.len() {
            return;
        }
        self.remaining = 0;
        self.index = index;
        self.recent.retain(|v| v != &self.ids[index]);
        self.recent.insert(0, self.ids[index].clone());
        self.recent.truncate(50);
        self.position = 0.;
        for id in &self.ids[..=index] {
            self.manual.remove(id);
        }
    }
    pub fn insert(&mut self, id: &str, next: bool) -> bool {
        if id.is_empty() || self.current().is_none_or(|current| current == id) {
            return false;
        }
        if self.ids.len() >= 1000 && !self.ids.iter().any(|x| x == id) {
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
        if let Some(i) =
            (self.index + 1..self.ids.len()).find(|&i| self.manual.contains(&self.ids[i]))
        {
            return Some(i);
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

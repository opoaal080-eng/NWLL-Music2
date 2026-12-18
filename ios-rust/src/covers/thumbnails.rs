//! Decoded image lifetimes are independent of UIKit view lifetimes.
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Weak};

pub(crate) const SMALL: u16 = 170;
pub(crate) const SHELF: u16 = 360;
pub(crate) const LARGE: u16 = 1024;
pub(crate) const SYSTEM: u16 = 512;
pub(crate) type Key = (String, u16);

pub(crate) struct Thumbnails<T> {
    recent: VecDeque<(Key, Option<T>)>,
    pending: HashMap<Key, Arc<()>>,
}
impl<T> Default for Thumbnails<T> {
    fn default() -> Self {
        Self {
            recent: VecDeque::new(),
            pending: HashMap::new(),
        }
    }
}

impl<T> Thumbnails<T> {
    pub fn get(&mut self, key: &Key) -> Option<&Option<T>> {
        let i = self.recent.iter().position(|(k, _)| k == key)?;
        let hit = self.recent.remove(i)?;
        self.recent.push_front(hit);
        Some(&self.recent.front()?.1)
    }
    pub fn request(&mut self, key: Key) -> Option<Weak<()>> {
        use std::collections::hash_map::Entry;
        match self.pending.entry(key) {
            Entry::Occupied(_) => None,
            Entry::Vacant(slot) => Some(Arc::downgrade(slot.insert(Arc::new(())))),
        }
    }
    pub fn finish(&mut self, key: Key, ticket: &Weak<()>, image: Option<T>) -> bool {
        if !self
            .pending
            .get(&key)
            .is_some_and(|p| Weak::ptr_eq(ticket, &Arc::downgrade(p)))
        {
            return false;
        }
        self.pending.remove(&key);
        let capacity = match key.1 {
            LARGE => 4,
            SHELF => 20,
            SYSTEM => 2,
            _ => 72,
        };
        if let Some((i, _)) = self
            .recent
            .iter()
            .enumerate()
            .filter(|(_, (k, _))| k.1 == key.1)
            .nth(capacity - 1)
        {
            self.recent.remove(i);
        }
        self.recent.push_front((key, image));
        true
    }
    pub fn invalidate(&mut self, id: &str) {
        self.recent.retain(|(k, _)| k.0 != id);
        self.pending.retain(|k, _| k.0 != id);
    }
    pub fn cancel_unused(&mut self, keep: impl Fn(&Key) -> bool) {
        self.pending.retain(|key, _| keep(key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacement_and_account_changes_reject_late_thumbnails() {
        let mut cache = Thumbnails::default();
        let k = ("track".to_owned(), SMALL);
        let stale = cache.request(k.clone()).unwrap();
        assert!(cache.request(k.clone()).is_none());
        cache.invalidate(&k.0);
        let current = cache.request(k.clone()).unwrap();
        assert!(!cache.finish(k.clone(), &stale, Some("external")));
        assert!(cache.finish(k.clone(), &current, Some("server")));
        assert_eq!(cache.get(&k), Some(&Some("server")));
        let mut other = Thumbnails::default();
        other.request(k.clone());
        assert!(!other.finish(k, &current, Some("server")));
    }
    #[test]
    fn scrolling_keeps_hot_images_and_cancels_stale_work() {
        let mut cache = Thumbnails::default();
        let key = |n: usize| (n.to_string(), LARGE);
        for n in 0..5 {
            let ticket = cache.request(key(n)).unwrap();
            assert!(cache.finish(key(n), &ticket, Some(n)));
            assert_eq!(cache.get(&key(0)), Some(&Some(0)));
        }
        assert!(cache.get(&key(1)).is_none());
        let ticket = cache.request(key(8)).unwrap();
        cache.cancel_unused(|k| k.1 == SYSTEM);
        assert!(ticket.upgrade().is_none());
        assert!(cache.request(key(8)).is_some());
    }
}

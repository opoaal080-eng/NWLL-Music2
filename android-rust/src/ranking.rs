//! Keep Unicode folding and fuzzy ranking off the native input loop.
//! At most one scan can run per account. Replace stale work with the latest query.
use super::*;
use std::sync::{mpsc, Arc, OnceLock};

struct Catalog {
    rows: Vec<(String, String, String, bool)>,
    // Sort once on the worker, preserving deterministic tie-breaking.
    order: OnceLock<Vec<usize>>,
}

#[derive(Default)]
pub(super) struct Ranking {
    snapshot: Option<Arc<Catalog>>,
    revision: u64,
    running: Option<mpsc::Receiver<(u64, Vec<String>)>>,
}
impl App {
    pub fn update_search(&mut self, query: String) {
        if self.query == query {
            return;
        }
        self.query = query;
        self.results.clear();
        self.scroll = 0.;
        self.rank();
        if self.online && self.query.chars().count() >= 2 && !music::search::blank(&self.query) {
            self.get(Job::Search(self.query.clone()));
        }
    }
    pub fn invalidate_search(&mut self) {
        self.ranking.snapshot = None;
    }
    pub fn rank(&mut self) {
        self.ranking.revision = self.ranking.revision.wrapping_add(1);
        if music::search::blank(&self.query) {
            self.results.clear();
            return;
        }
        if self.ranking.running.is_none() {
            self.scan()
        }
    }
    fn scan(&mut self) {
        let snapshot = self
            .ranking
            .snapshot
            .get_or_insert_with(|| {
                Arc::new(Catalog {
                    rows: self
                        .db
                        .tracks
                        .values()
                        .map(|t| {
                            (
                                t.id.clone(),
                                t.title.clone(),
                                t.artist.clone(),
                                t.explicit == Some(true),
                            )
                        })
                        .collect(),
                    order: OnceLock::new(),
                })
            })
            .clone();
        let owned = self.db.likes.iter().cloned().collect();
        let clean = self.db.settings.clean;
        let query = music::search::Query::new(&self.query);
        let work = move || {
            let order = snapshot.order.get_or_init(|| {
                let mut ids: Vec<_> = (0..snapshot.rows.len()).collect();
                ids.sort_unstable_by_key(|i| &snapshot.rows[*i].0);
                ids
            });
            let ids = order
                .iter()
                .map(|&i| &snapshot.rows[i])
                .filter(|t| !clean || !t.3);
            query.ordered_fields(
                ids.map(|t| (&t.0, t.1.as_str(), t.2.as_str())),
                &owned,
                &HashMap::new(),
                200,
            )
        };
        if self.preview {
            self.results = work();
            return;
        }
        let rev = self.ranking.revision;
        let (tx, rx) = mpsc::channel();
        self.ranking.running = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send((rev, work()));
        });
    }
    pub fn poll_rank(&mut self) -> bool {
        let Some(rx) = &self.ranking.running else {
            return false;
        };
        let result = rx.try_recv();
        if matches!(result, Err(mpsc::TryRecvError::Empty)) {
            return false;
        }
        self.ranking.running = None;
        if let Ok((rev, ids)) = result {
            if rev == self.ranking.revision {
                self.results = ids;
                return true;
            }
            if !music::search::blank(&self.query) {
                self.scan()
            }
        }
        false
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slow_old_results_cannot_replace_the_latest_query() {
        let mut a = App::new(std::env::temp_dir(), true);
        a.preview = false;
        a.online = false;
        a.update_search("Северный".into());
        a.update_search("Пульс".into());
        let start = std::time::Instant::now();
        while !a.poll_rank() {
            assert!(start.elapsed().as_secs() < 3);
            std::thread::sleep(std::time::Duration::from_millis(1))
        }
        assert!(!a.results.is_empty());
        assert!(a.results.iter().all(|id| a.db.tracks[id].title == "Пульс"));
        a.update_search("Путь".into());
        a.update_search("".into());
        assert!(a.results.is_empty());
    }
}

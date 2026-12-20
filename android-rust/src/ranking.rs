//! Keep Unicode folding and fuzzy ranking off the native input loop.
//! At most one scan can run per account. Replace stale work with the latest query.
use super::*;
use std::sync::{mpsc, Arc, OnceLock};
use std::time::{Duration, Instant};

struct Catalog {
    rows: Vec<(String, String, String, bool)>,
    // Sort once on the worker, preserving deterministic tie-breaking.
    order: OnceLock<Vec<usize>>,
}

#[derive(Default)]
pub(super) struct Ranking {
    snapshot: Option<Arc<Catalog>>,
    generation: u64,
    pub token: Arc<()>,
    plan: music::search::Plan,
    start: Option<Instant>,
    provider: Option<(Instant, Job)>,
    scan_ticket: Arc<()>,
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
        let r = &mut self.ranking;
        r.generation = r.generation.wrapping_add(1);
        r.token = Arc::new(());
        r.plan = Default::default();
        r.provider = None;
        r.start =
            (self.online && self.query.chars().count() >= 2 && !music::search::blank(&self.query))
                .then(|| Instant::now() + Duration::from_millis(240));
        self.rank();
    }
    pub fn current_search(&self, job: &Job) -> bool {
        match job {
            Job::Search(q) => q == &self.query,
            Job::Provider { generation, .. } => *generation == self.ranking.generation,
            _ => true,
        }
    }
    fn schedule_provider(&mut self, at: Instant) {
        let r = &mut self.ranking;
        r.provider = r.plan.next(now() as f64).map(|step| {
            (
                at + Duration::from_secs_f64(step.wait),
                Job::Provider {
                    generation: r.generation,
                    priority: step.priority,
                    query: step.query,
                    provider: step.provider,
                },
            )
        });
    }
    pub fn poll_search(&mut self, at: Instant) {
        if !self.online {
            return;
        }
        if self.ranking.start.is_some_and(|t| t <= at) {
            self.ranking.start = None;
            self.ranking.plan = music::search::Plan::new(&self.query);
            self.get(Job::Search(self.query.clone()));
            self.schedule_provider(at);
        }
        if self
            .ranking
            .provider
            .as_ref()
            .is_some_and(|(t, _)| *t <= at)
        {
            if let Some((_, job)) = self.ranking.provider.take() {
                self.get(job);
            }
        }
    }
    pub fn provider_reply(
        &mut self,
        priority: usize,
        tracks: Option<Vec<library::Track>>,
        v: &Value,
    ) {
        if let Some(rows) = tracks {
            let query = music::search::Query::new(&self.query);
            let relevant = rows.iter().any(|t| query.score(&t.title, &t.artist) > 0);
            let ids = self.db.merge(rows);
            let changed = !ids.is_empty();
            self.ranking.plan.received(
                priority,
                ids,
                relevant,
                v["search_pending"] == true,
                v["search_retry_after"].as_f64(),
                now() as f64,
            );
            if changed {
                self.invalidate_search();
                self.rank();
            }
        } else {
            self.ranking.plan.failed(priority, now() as f64);
        }
        self.schedule_provider(Instant::now());
    }
    pub fn invalidate_search(&mut self) {
        self.ranking.snapshot = None;
    }
    pub fn rank(&mut self) {
        self.ranking.scan_ticket = Arc::new(());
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
        let ticket = Arc::downgrade(&self.ranking.scan_ticket);
        let saved = self
            .db
            .lists
            .iter()
            .filter_map(|p| self.db.contents.get(&p.id))
            .flatten();
        let owned = self
            .db
            .downloads
            .iter()
            .chain(&self.db.likes)
            .chain(saved)
            .cloned()
            .collect();
        let providers = self
            .ranking
            .plan
            .results()
            .into_iter()
            .enumerate()
            .map(|(i, id)| (id, i as i64))
            .collect();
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
                .take_while(|_| ticket.strong_count() != 0)
                .map(|&i| &snapshot.rows[i])
                .filter(|t| !clean || !t.3);
            query.ordered_fields(
                ids.map(|t| (&t.0, t.1.as_str(), t.2.as_str())),
                &owned,
                &providers,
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
    fn typing_coalesces_both_requests_and_rejects_late_providers() {
        let mut a = App::new(std::env::temp_dir(), true);
        a.preview = false;
        a.online = true;
        a.pending.clear();
        a.update_search("ма".into());
        a.poll_search(Instant::now());
        assert!(a.pending.is_empty());
        a.update_search("мартин".into());
        a.poll_search(Instant::now() + Duration::from_secs(1));
        assert_eq!(a.pending.len(), 2);
        let Effect::Http(req) = a.pending.pop().unwrap() else {
            panic!()
        };
        assert!(req.path.contains("provider=soundcloud"));
        assert!(a.current_search(&req.job));
        a.update_search("правда".into());
        assert!(!a.current_search(&req.job));
        a.receive(
            req.job,
            200,
            json!({"tracks":[{"id":"stale","title":"мартин","artist":"X"}]}),
        );
        assert!(!a.db.tracks.contains_key("stale"));
    }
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

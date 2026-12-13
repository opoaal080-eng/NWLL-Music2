//! CPU and disk work stay outside UIKit. A worker owns no account credentials.
//! Dropping its receiver cancels the import and discards late network replies.
use super::*;
use remote::{Page, Source};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
    time::Duration,
};

pub struct Progress {
    pub label: String,
    pub checked: usize,
    pub total: usize,
    pub matched: usize,
}
pub enum Event {
    Request(Task, Sender<(isize, Value)>),
    Progress(Progress),
    Matched(Draft, Vec<Track>),
    Choices(Vec<Track>),
    Failed(String),
}
pub struct Worker {
    pub events: Receiver<Event>,
    cancelled: Arc<AtomicBool>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed)
    }
}
pub enum Work {
    Match(Draft, Vec<Track>),
    Retry(Draft),
    Manual(String, bool),
}
struct Context {
    tx: Sender<Event>,
    file: PathBuf,
    cancelled: Arc<AtomicBool>,
}
impl Worker {
    pub fn start(file: PathBuf, work: Work) -> Self {
        let (tx, events) = channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let ctx = Context {
            tx,
            file,
            cancelled: cancelled.clone(),
        };
        std::thread::spawn(move || {
            let result = ctx.run(work).unwrap_or_else(|e| Event::Failed(e.into()));
            let _ = ctx.tx.send(result);
        });
        Self { events, cancelled }
    }
}
impl Source for Context {
    fn fetch(&self, task: Task) -> Option<Page> {
        let (status, v) = self.call(task).ok()?;
        if status != 200 {
            return None;
        }
        serde_json::from_value(v).ok()
    }
    fn pause(&self, s: f64) -> bool {
        for _ in 0..(s * 10.).ceil() as usize {
            if self.cancelled.load(Ordering::Relaxed) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100))
        }
        true
    }
}
impl Context {
    fn call(&self, task: Task) -> Result<(isize, Value), &'static str> {
        let (tx, rx) = channel();
        self.tx
            .send(Event::Request(task, tx))
            .map_err(|_| "Остановлено")?;
        rx.recv().map_err(|_| "Остановлено")
    }
    fn catalog(&self, refresh: bool) -> Result<Cache, &'static str> {
        let mut cache: Cache = std::fs::read(&self.file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if refresh || cache.revision.is_empty() {
            let (status, v) = self.call(Task::Catalog(cache.revision.clone()))?;
            match status {
                200 => {}
                404 => return Err("На сервере нужен Local-First Transfer 2.0"),
                _ => return Err("Не удалось обновить каталог. Повтори перенос."),
            }
            let save = v["full"] == true || v["revision"] != cache.revision;
            cache.update(v)?;
            if save && !self.cancelled.load(Ordering::Relaxed) {
                if let Ok(data) = serde_json::to_vec(&cache) {
                    let _ = crate::library::atomic(&self.file, &data);
                }
            }
        }
        Ok(cache)
    }
    fn progress(
        &self,
        label: &str,
        checked: usize,
        total: usize,
        matched: usize,
    ) -> Result<(), &'static str> {
        self.tx
            .send(Event::Progress(Progress {
                label: label.into(),
                checked,
                total,
                matched,
            }))
            .map_err(|_| "Остановлено")
    }
    fn run(&self, work: Work) -> Result<Event, &'static str> {
        let mut found = vec![];
        let draft = match work {
            Work::Manual(q, remote) => {
                return Ok(Event::Choices(if remote {
                    remote::manual(self, &q)
                } else {
                    self.catalog(false)?.manual(&q)
                }))
            }
            Work::Match(mut draft, rows) => {
                let cache = self.catalog(true)?;
                self.progress("Индексируем каталог на iPhone…", 0, rows.len(), 0)?;
                let index =
                    Catalog::build(&cache.tracks, || self.cancelled.load(Ordering::Relaxed))?;
                let total = rows.len();
                for (i, original) in rows.into_iter().enumerate() {
                    if i % 5 == 0 {
                        self.progress("Поиск совпадений", i, total, found.len())?
                    }
                    let hit = index.find(&original, draft.mode, draft.neural);
                    if let Some(id) = &hit.id {
                        if let Ok(n) = cache.tracks.binary_search_by(|t| t.id.cmp(id)) {
                            found.push(cache.tracks[n].clone())
                        }
                    }
                    draft.items.push(Item {
                        original,
                        hit,
                        ..Default::default()
                    });
                }
                draft
            }
            Work::Retry(mut draft) => {
                let mut providers = remote::Providers::default();
                let batch = draft.batch();
                for (n, &i) in batch.iter().enumerate() {
                    self.progress("Поиск в источниках", n, batch.len(), found.len())?;
                    if let Some(t) =
                        providers.search(self, &mut draft.items[i], draft.mode, draft.neural)
                    {
                        found.push(t)
                    }
                }
                draft
            }
        };
        Ok(Event::Matched(draft, found))
    }
}

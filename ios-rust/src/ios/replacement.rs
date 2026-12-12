use super::*;
use crate::{
    offline::local,
    replacement::{limit, Change, Matcher, Outcome, Recording, Session, Target},
};
use std::sync::mpsc::TryRecvError;

impl App {
    pub(super) unsafe fn find_replacement(&mut self, original: String) {
        if local(&original) || self.db.session.replacement.pending.is_some() {
            self.notice = "Дождись завершения замены".into();
            return;
        }
        let Some(t) = self.db.tracks.get(&original) else {
            self.notice = "Нет данных о записи".into();
            return;
        };
        let matcher = Matcher::new(t);
        let query = format!("{} {}", t.artist, t.title);
        let mut seen = HashSet::new();
        let db = &self.db;
        let sources = db
            .downloads
            .iter()
            .chain(&db.catalog)
            .chain(&self.results)
            .chain(&db.likes)
            .chain(&db.queue.ids);
        let local_ids: HashSet<_> = db.downloads.iter().collect();
        let rows: Vec<_> = sources
            .filter(|id| {
                seen.insert(*id)
                    && (self.connected || local_ids.contains(*id))
                    && !db.damaged.contains(*id)
            })
            .filter_map(|id| db.tracks.get(id))
            .map(Recording::from)
            .collect();
        let (tx, rx) = channel();
        // Keep normalization and comparison of the catalog off the UI thread.
        let _ = std::thread::Builder::new()
            .name("recordings".into())
            .spawn(move || {
                let _ = tx.send(matcher.ranked(rows));
            });
        let serial = db.session.replacement.serial.wrapping_add(1);
        let mut state = Session {
            serial,
            original: original.clone(),
            worker: Some(rx),
            searching: self.connected,
            ..Default::default()
        };
        if self.connected {
            state.scanning = db.lists.iter().map(|p| p.id.clone()).collect();
            self.get(Job::Alternatives(serial, query));
            if let Some(id) = state.scanning.front() {
                self.get(Job::CheckList(serial, id.clone()))
            }
        }
        self.db.session.replacement = state;
        let page = Page::Replacement(original);
        if self.page == page {
            self.reset_collection()
        } else {
            self.positions.retain(|(p, _), _| p != &page);
            self.act(view::Action::Go(page));
        }
    }

    pub(super) fn poll_replacements(&mut self) -> bool {
        let s = &mut self.db.session.replacement;
        let Some(rx) = &s.worker else { return false };
        match rx.try_recv() {
            Ok(rows) => {
                s.results.extend(rows);
                limit(&mut s.results)
            }
            Err(TryRecvError::Disconnected) => s.message = "Не удалось проверить медиатеку".into(),
            Err(TryRecvError::Empty) => return false,
        }
        s.worker = None;
        matches!(self.page, Page::Replacement(_))
    }
    fn playable_candidate(&self, id: &str) -> bool {
        let state = &self.db.session.replacement;
        matches!(&self.page,Page::Replacement(old) if *old==state.original)
            && state.eligible(id)
            && self
                .db
                .tracks
                .get(&state.original)
                .zip(self.db.tracks.get(id))
                .is_some_and(|(original, candidate)| {
                    Matcher::new(original).score(&Recording::from(candidate)) > 0
                })
            && ((self.connected && !local(id))
                || (audio(&self.dir, id).is_file() && !self.db.damaged.iter().any(|d| d == id)))
    }
    pub(super) unsafe fn audition(&mut self, id: String) {
        if !self.playable_candidate(&id) {
            self.notice = "Запись недоступна".into();
            return;
        }
        if self.db.queue.current() == Some(&id) {
            self.toggle();
            return;
        }
        let mut q = self.db.queue.clone();
        if !q.audition(&id) {
            self.notice = "В очереди нет места".into();
            return;
        }
        self.report(true);
        self.db.queue = q;
        self.start()
    }
    pub(super) fn choose_recording(&mut self, serial: u64, new: String, target: Target) {
        if self.db.session.replacement.serial == serial && self.playable_candidate(&new) {
            self.db.session.replacement.selected = Some((new, target));
            self.reset_collection()
        }
    }
    pub(super) unsafe fn confirm_recording(&mut self) {
        let Some((new, target)) = self.db.session.replacement.selected.take() else {
            return;
        };
        let old = self.db.session.replacement.original.clone();
        self.reset_collection();
        if !self.playable_candidate(&new)
            || !self
                .db
                .targets(&old, &new, self.connected)
                .contains(&target)
        {
            self.notice = "Список изменился. Выбери запись ещё раз".into();
            return;
        }
        let before = match &target {
            Target::Queue => {
                let current = self.db.queue.current() == Some(&old);
                let playing = self.player.playing;
                if current {
                    self.report(true)
                }
                if self.db.queue.replace_recording(&old, &new) {
                    if current {
                        self.start_at(None, playing)
                    }
                    self.db.session.replacement.message = "Трек заменён в очереди".into();
                }
                return;
            }
            Target::Likes => self.db.likes.clone(),
            Target::List(id) => self.db.contents.get(id).cloned().unwrap_or_default(),
        };
        let s = &mut self.db.session.replacement;
        if let Some(c) = Change::new(s.serial, target, old, new, before) {
            s.scanning.clear();
            s.pending = Some(c.clone());
            s.message.clear();
            self.send(Job::Replace(c), json!({}))
        }
    }

    pub(super) unsafe fn replacement_reply(&mut self, job: Job, status: isize, v: Value) -> bool {
        let valid = (200..300).contains(&status) && status != 202 && v["ok"] != false;
        let visible = matches!(self.page, Page::Replacement(_));
        let s = &mut self.db.session.replacement;
        match job {
            Job::Alternatives(serial, _) if visible && serial == s.serial && s.searching => {
                s.searching = false;
                if let Some((t, rows)) = self
                    .db
                    .tracks
                    .get(&s.original)
                    .zip(serde_json::from_value::<Vec<Track>>(v["tracks"].clone()).ok())
                    .filter(|_| valid)
                {
                    let m = Matcher::new(t);
                    let ids = self.db.merge(rows);
                    let s = &mut self.db.session.replacement;
                    let rows = ids
                        .iter()
                        .filter_map(|id| self.db.tracks.get(id))
                        .map(Recording::from);
                    s.results.extend(m.ranked(rows));
                    limit(&mut s.results);
                    self.dirty = true;
                } else if s.message.is_empty() {
                    s.message = "Доступны только результаты с устройства".into();
                }
            }
            Job::CheckList(serial, id)
                if visible && serial == s.serial && s.scanning.front() == Some(&id) =>
            {
                s.scanning.pop_front();
                if let Some(next) = s.scanning.front().cloned() {
                    self.get(Job::CheckList(serial, next))
                }
                if let Some(rows) = serde_json::from_value(v["tracks"].clone())
                    .ok()
                    .filter(|_| valid)
                {
                    self.db.playlist_snapshot(
                        &id,
                        rows,
                        v["playlist_order_version"].as_u64().unwrap_or_default(),
                    );
                    self.dirty = true
                }
            }
            Job::Replace(mut c) if s.pending.as_ref() == Some(&c) => {
                let outcome = if valid {
                    c.advance(&v)
                } else {
                    Outcome::Failed
                };
                match outcome {
                    Outcome::Next(stage) => {
                        // Use the fresh preflight order for legacy playlists.
                        if let Target::List(id) = &c.target {
                            if c.stage == crate::replacement::Stage::Read {
                                if let Ok(rows) = serde_json::from_value(v["tracks"].clone()) {
                                    c.before = self
                                        .db
                                        .playlist_snapshot(
                                            id,
                                            rows,
                                            v["playlist_order_version"]
                                                .as_u64()
                                                .unwrap_or_default(),
                                        )
                                        .into();
                                }
                            }
                        }
                        c.stage = stage;
                        self.db.session.replacement.pending = Some(c.clone());
                        self.send(Job::Replace(c), json!({}));
                        return false;
                    }
                    Outcome::Done(ids, version) => {
                        s.pending = None;
                        if let Target::List(_) = &c.target {
                            if let Ok(rows) = serde_json::from_value(v["tracks"].clone()) {
                                self.db.merge(rows);
                            }
                        }
                        self.db.finish_change(&c, ids, version);
                        self.db.session.replacement.message =
                            format!("Трек заменён · {}", c.target.label(&self.db));
                        self.dirty = true;
                        if c.target == Target::Likes {
                            if self.db.queue.current() == Some(&c.new) {
                                self.configure_sound()
                            }
                            if self.db.settings.auto_download && !self.db.downloads.contains(&c.new)
                            {
                                self.enqueue_downloads(vec![c.new]);
                            }
                        }
                    }
                    Outcome::Failed => {
                        s.pending = None;
                        s.message = "Замена не подтверждена. Проверь список".into();
                        match c.target {
                            Target::Likes => self.get(Job::Likes),
                            Target::List(id) => self.get(Job::Playlist(id)),
                            Target::Queue => {}
                        }
                    }
                }
                if !visible {
                    self.notice = self.db.session.replacement.message.clone()
                }
            }
            _ => return false,
        }
        true
    }
}

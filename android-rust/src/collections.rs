use super::*;
use music::{api::encode, library::Track, offline::local};
use music::{
    batch::{hosted_url, Progress, Share, Step, Transfer},
    ui::Action,
};

impl App {
    pub(super) fn confirm_queue(&mut self, save: bool) {
        if save && self.page != Page::SaveQueue || !save && self.page != Page::ClearQueue {
            return;
        }
        let snapshot = self.db.session.browse.actions.queue_snapshot.clone();
        if save {
            let name = self.input(0).trim().to_owned();
            if !(1..=80).contains(&name.chars().count()) {
                self.notice = "Название должно содержать от 1 до 80 символов".into();
                return;
            }
            self.act(Action::Back);
            if self.page == Page::Queue {
                self.begin_transfer(Step::Create(name), snapshot)
            }
        } else {
            let cleared = self.db.queue.clear_upcoming(&snapshot);
            self.act(Action::Back);
            self.notice = if cleared {
                "Следующие треки удалены"
            } else {
                "Очередь изменилась. Проверь список"
            }
            .into()
        }
    }
    pub(super) fn begin_transfer(&mut self, step: Step, ids: Vec<String>) {
        if self.preview || !self.online {
            self.notice = "Для сохранения нужна сеть".into();
            return;
        }
        let state = &mut self.db.session.browse.actions;
        if state.transfer.is_some() || self.db.session.replacement.pending.is_some() {
            self.notice = "Дождись завершения текущего изменения".into();
            return;
        }
        let serial = state.next_serial();
        let Some(t) = Transfer::new(serial, self.page.clone(), step, &ids) else {
            self.notice = "Нет доступных серверных треков".into();
            return;
        };
        state.report = None;
        state.transfer = Some(t);
        self.scroll = 0.;
        self.send_transfer()
    }
    fn send_transfer(&mut self) {
        if let Some(t) = &self.db.session.browse.actions.transfer {
            self.get(Job::Transfer(t.serial, t.step.clone()))
        }
    }
    pub(super) fn batch_reply(&mut self, serial: u64, step: Step, status: isize, v: Value) -> bool {
        match self.db.transfer_reply(serial, step, status, v) {
            Progress::Stale => return false,
            Progress::Continue => {
                self.send_transfer();
                self.save = true;
                return false;
            }
            Progress::Finished => {
                self.save = true;
                if let Some((source, msg)) = &self.db.session.browse.actions.report {
                    if source != &self.page {
                        self.notice = msg.clone()
                    }
                    if matches!(source, Page::Queue | Page::TransferList) {
                        self.get(Job::Lists)
                    }
                }
            }
        }
        true
    }

    pub(super) fn hosted_share(&mut self, playlist: Option<String>) {
        if self.preview || !self.online {
            return;
        }
        let ids = match (&self.page, &playlist) {
            (Page::Likes, None) => self
                .db
                .likes
                .iter()
                .filter(|id| !music::offline::local(id))
                .cloned()
                .collect(),
            (Page::Lists, Some(id)) if self.db.lists.iter().any(|p| &p.id == id) => {
                self.db.contents.get(id).cloned().unwrap_or_default()
            }
            (Page::List(current), Some(id)) if current == id => {
                self.db.contents.get(id).cloned().unwrap_or_default()
            }
            _ => return,
        };
        let state = &mut self.db.session.browse.actions;
        if state.share.is_some() {
            self.notice = "Ссылка уже создаётся…".into();
            return;
        }
        let serial = state.next_serial();
        let share = Share {
            serial,
            page: self.page.clone(),
            playlist,
            ids,
        };
        let body = share.body();
        state.share = Some(share);
        self.notice = "Создаём ссылку…".into();
        self.send(Job::ShareLink(serial), body)
    }
    pub(super) fn share_reply(&mut self, serial: u64, status: isize, v: Value) -> bool {
        let pending = &mut self.db.session.browse.actions.share;
        if pending.as_ref().is_none_or(|s| s.serial != serial) {
            return false;
        }
        let share = pending.take().unwrap();
        if share.page != self.page {
            return false;
        }
        self.notice.clear();
        if (200..300).contains(&status) && v["ok"] != false {
            if let Some(link) = v["path"].as_str().and_then(hosted_url) {
                self.pending.push(Effect::Share(link));
                return true;
            }
        }
        if let Some(id) = share.playlist.as_ref().filter(|_| share.ids.is_empty()) {
            self.act(Action::ListAction(
                id.clone(),
                music::browse::ListTask::Share,
            ));
        } else {
            self.notice = "Ссылка недоступна. Подготовлен список треков".into();
            self.share_tracks(share.playlist.as_deref(), &share.ids)
        }
        true
    }
    fn similar(&self, seeds: &[String], extra: &[String]) -> Vec<String> {
        let db = &self.db;
        if !self.online {
            return music::wave::similar(db, seeds, db.downloads.iter());
        }
        music::wave::similar(
            db,
            seeds,
            db.catalog
                .iter()
                .chain(&self.results)
                .chain(&db.downloads)
                .chain(&db.likes)
                .chain(
                    db.lists
                        .iter()
                        .filter_map(|p| db.contents.get(&p.id))
                        .flatten(),
                )
                .chain(&db.queue.ids)
                .chain(extra),
        )
    }
    pub(super) fn share_tracks(&mut self, playlist: Option<&str>, ids: &[String]) {
        if let Some(text) = music::batch::text_export(&self.db, playlist, ids) {
            self.pending.push(Effect::Share(text))
        } else {
            self.notice = "В списке нет треков".into()
        }
    }

    pub(super) fn run_list_action(&mut self, id: String, task: music::browse::ListTask) {
        use music::browse::ListTask;
        let ids = self.db.contents.get(&id).cloned().unwrap_or_default();
        if ids.is_empty() {
            self.notice = "Нет доступных треков".into();
            return;
        }
        self.notice.clear();
        match task {
            ListTask::Rhythm => self.seed_tracks(ids, false),
            ListTask::Download => {
                for id in ids {
                    self.act(Action::Download(id))
                }
            }
            ListTask::Share => self.share_tracks(Some(&id), &ids),
        }
    }
    pub(super) fn seeded(&mut self, id: Option<String>) {
        let single = id.is_some();
        let seeds = id.map_or_else(|| self.ids(), |id| vec![id]);
        self.seed_tracks(seeds, single)
    }
    fn seed_tracks(&mut self, seeds: Vec<String>, single: bool) {
        if seeds.is_empty() {
            self.notice = "Нет треков для подбора".into();
            return;
        }

        let picked = self.similar(&seeds, &[]);
        if picked.len() < 25 && self.online && !seeds.iter().any(|id| local(id)) {
            let artists = music::wave::seed_artists(&self.db, &seeds).join(",");
            let exclude = seeds
                .iter()
                .take(100)
                .chain(picked.iter().filter(|id| !local(id)).take(70))
                .cloned()
                .collect::<Vec<_>>()
                .join(",");
            let query = format!(
                "{}&artists={}&exclude={}",
                self.db.wave_settings.query(),
                encode(&artists),
                encode(&exclude)
            );
            let s = &mut self.db.session.browse;
            s.wave_serial += 1;
            let serial = s.wave_serial;
            s.rhythm = Some((seeds, single));
            self.get(Job::Seeded(serial, query));
            self.notice = "Подбираем похожие треки…".into()
        } else {
            self.db.session.browse.rhythm = None;
            self.play_mix(seeds, single, picked)
        }
    }
    pub(super) fn complete_mix(&mut self, serial: u64, tracks: Vec<Track>) -> bool {
        if serial != self.db.session.browse.wave_serial {
            return false;
        }
        let Some((seeds, single)) = self.db.session.browse.rhythm.take() else {
            return false;
        };
        let extra = self.db.merge(tracks);
        let ids = self.similar(&seeds, &extra);
        self.play_mix(seeds, single, ids);
        true
    }
    fn play_mix(&mut self, seeds: Vec<String>, single: bool, mut ids: Vec<String>) {
        if self.db.settings.clean {
            ids.retain(|id| {
                self.db
                    .tracks
                    .get(id)
                    .is_none_or(|t| t.explicit != Some(true))
            })
        }
        if ids.is_empty() {
            self.notice = "Не нашлось похожих треков".into();
            return;
        }
        if single {
            ids.insert(0, seeds[0].clone())
        }
        self.notice.clear();

        self.db.queue.start(&ids, 0, true);
        self.start();
        self.save = true
    }
}

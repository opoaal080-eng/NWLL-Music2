use super::*;
use crate::{
    batch::{hosted_url, Progress, Share, Step, Transfer},
    ui::Action,
};

impl App {
    fn chosen_ids(&self) -> Vec<String> {
        if !self.page.collection() {
            return Vec::new();
        }
        let order =
            crate::browse::unfiltered(&self.db, &self.page, self.ids(), self.connected, now());
        self.db.session.browse.actions.chosen(&order)
    }
    pub(super) unsafe fn selected_action(&mut self, action: Action) {
        use Action::*;
        if !self.page.collection() {
            return;
        }
        let b = &mut self.db.session.browse;
        match action {
            SelectTracks => {
                b.actions.selected = if b.actions.selected.is_some() {
                    None
                } else {
                    Some(HashSet::new())
                };
                b.actions.report = None;
                self.reset_collection();
            }
            ToggleVisible => b.actions.toggle_visible(&b.shown),
            ToggleTrack(id) => {
                if let Some(selected) = b
                    .actions
                    .selected
                    .as_mut()
                    .filter(|_| b.shown.contains(&id))
                {
                    if !selected.remove(&id) {
                        selected.insert(id);
                    }
                }
            }
            _ => {
                let ids = self.chosen_ids();
                if ids.is_empty() {
                    self.notice = "Выбери треки".into();
                    return;
                }
                match action {
                    PlaySelected(shuffle) => self.play_collection(ids, shuffle),
                    DownloadSelected => self.enqueue_downloads(ids),
                    AddSelected(id) if self.db.lists.iter().any(|p| p.id == id) => {
                        self.begin_transfer(Step::Read(id), ids)
                    }
                    _ => {}
                }
            }
        }
    }

    pub(super) unsafe fn confirm_queue(&mut self, save: bool) {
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
            self.reset_collection();
            self.notice = if cleared {
                "Следующие треки удалены"
            } else {
                "Очередь изменилась. Проверь список"
            }
            .into()
        }
    }
    pub(super) unsafe fn begin_transfer(&mut self, step: Step, ids: Vec<String>) {
        if !self.connected {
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
        self.reset_collection();
        self.send_transfer()
    }
    unsafe fn send_transfer(&self) {
        if let Some(t) = &self.db.session.browse.actions.transfer {
            self.get(Job::Transfer(t.serial, t.step.clone()))
        }
    }
    pub(super) unsafe fn batch_reply(
        &mut self,
        serial: u64,
        step: Step,
        status: isize,
        v: Value,
    ) -> bool {
        match self.db.transfer_reply(serial, step, status, v) {
            Progress::Stale => return false,
            Progress::Continue => {
                self.send_transfer();
                self.dirty = true;
                return false;
            }
            Progress::Finished => {
                self.dirty = true;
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

    pub(super) unsafe fn hosted_share(&mut self, playlist: Option<String>) {
        if !self.connected {
            return;
        }
        let ids = match (&self.page, &playlist) {
            (Page::Likes, None) => self
                .db
                .likes
                .iter()
                .filter(|id| !crate::offline::local(id))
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
    pub(super) unsafe fn share_reply(&mut self, serial: u64, status: isize, v: Value) -> bool {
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
                let url: Obj = msg_send![class!(NSURL),URLWithString:&*ns(&link)];
                if !url.is_null() {
                    self.share_item(url);
                    return true;
                }
            }
        }
        if let Some(id) = share.playlist.as_ref().filter(|_| share.ids.is_empty()) {
            self.act(Action::ListAction(
                id.clone(),
                crate::browse::ListTask::Share,
            ));
        } else {
            self.notice = "Ссылка недоступна. Подготовлен список треков".into();
            self.share_tracks(share.playlist.as_deref(), &share.ids)
        }
        true
    }
}

use super::*;
use crate::live::{Prepared, State};

impl App {
    pub(super) fn claim_live_playback(&mut self) {
        if !self.connected || !self.player.playing || self.db.queue.current().is_none_or(crate::offline::local) {
            return;
        }
        let s = &mut self.db.session.live;
        s.claim = true;
        s.requested = false;
        s.fetching = None;
        s.prepared = None;
        s.next_poll = 0;
    }
    pub(super) fn request_live_handoff(&mut self) {
        if self.connected && self.db.session.live.remote.is_some() {
            let s = &mut self.db.session.live;
            s.requested = true;
            s.claim = false;
            s.next_poll = 0;
        }
    }
    pub(super) unsafe fn tick_live(&mut self) {
        if !self.connected || self.account.is_empty() { return; }
        let application: Obj = msg_send![class!(UIApplication), sharedApplication];
        let application_state: isize = msg_send![application, applicationState];
        if application_state != 0 && !self.player.playing { return; }
        let s = &mut self.db.session.live;
        if s.busy || (!s.requested && !s.claim && now() < s.next_poll) { return; }
        let handoff = std::mem::take(&mut s.requested);
        s.busy = true;
        s.next_poll = now().saturating_add(5);
        self.get(Job::LiveRead(handoff));
    }
    pub(super) unsafe fn receive_live(&mut self, job: Job, status: isize, v: Value) -> bool {
        let visible = matches!(self.page, Page::Home | Page::Search);
        let before = self.db.session.live.remote.is_some();
        let success = status == 200 && v["ok"] != false;
        if !success {
            let s = &mut self.db.session.live;
            let handoff = matches!(job, Job::LiveRead(true) | Job::LiveQueue | Job::LiveWrite(true));
            s.busy = false;
            s.fetching = None;
            s.prepared = None;
            if matches!(job, Job::LiveWrite(_)) { s.owner = false; }
            if status == 404 { s.remote = None; }
            s.next_poll = now().saturating_add(if status == 404 { 60 } else { 5 });
            // Do not hammer an unavailable endpoint or steal playback by retrying a write.
            if !s.requested { s.claim = false; }
            if handoff { self.notice = v["error"].as_str().unwrap_or("Не удалось перенести воспроизведение").into(); return true; }
            return visible && before != s.remote.is_some();
        }
        match job {
            Job::LiveRead(handoff) => {
                let Ok(remote) = serde_json::from_value::<State>(v) else {
                    let s = &mut self.db.session.live;
                    s.busy = false;
                    s.claim = false;
                    if handoff { self.notice = "Не удалось прочитать состояние воспроизведения".into(); return true; }
                    return false;
                };
                let mine = remote.device_id == self.device;
                let other = remote.other(&self.device);
                let was_owner = self.db.session.live.owner;
                let claim = self.db.session.live.claim;
                {
                    let s = &mut self.db.session.live;
                    s.owner = mine;
                    s.remote = if other { Some(remote.clone()) } else { None };
                }
                if was_owner && !mine && !claim && self.player.playing {
                    self.toggle();
                    self.player.interrupted = false;
                    self.pending_draw = true;
                }
                if handoff && other && !claim {
                    self.db.session.live.fetching = Some(remote);
                    self.get(Job::LiveQueue);
                    return visible && !before;
                }
                // A local explicit play requests ownership; passive polling never starts music.
                let takeover = claim && !mine;
                if !handoff && (mine || takeover) {
                    if let Some(state) = State::from_queue(&self.db.queue,self.player.playing,remote.revision,&self.device) {
                        let app: Obj = msg_send![class!(UIApplication), sharedApplication];
                        let app_state: isize = msg_send![app, applicationState];
                        if takeover || app_state == 0 {
                            self.db.session.live.claim = false;
                            self.send(Job::LiveWrite(false),state.body(&self.device,takeover));
                            return visible && before != other;
                        }
                    }
                }
                let s = &mut self.db.session.live;
                s.busy = false;
                s.claim = false;
                if handoff && !other { self.notice = "На другом устройстве нет доступного трека".into(); return true; }
            }
            Job::LiveQueue => {
                let remote = self.db.session.live.fetching.take();
                let rows = serde_json::from_value::<Vec<Track>>(v["tracks"].clone()).ok();
                if let Some(p) = remote.zip(rows).and_then(|(state,tracks)| Prepared::new(state,tracks)) {
                    if !self.db.session.live.claim {
                        let body = p.state.body(&self.device,true);
                        self.db.session.live.prepared = Some(p);
                        self.send(Job::LiveWrite(true),body);
                        return false;
                    }
                }
                self.db.session.live.busy = false;
                if !self.db.session.live.claim {
                    self.notice = "Трек больше недоступен на сервере".into();
                    return true;
                }
            }
            Job::LiveWrite(handoff) => {
                let s = &mut self.db.session.live;
                s.busy = false;
                if v["revision"].as_u64().is_none() {
                    s.prepared = None;
                    if handoff { self.notice = "Сервер не подтвердил перенос".into(); return true; }
                    return false;
                }
                s.owner = true;
                s.remote = None;
                if handoff {
                    let prepared = s.prepared.take();
                    if !s.claim {
                        if let Some(p) = prepared {
                            self.report(false);
                            p.install(&mut self.db.queue);
                            self.db.merge(p.tracks);
                            self.start_at(None,p.state.playing);
                            self.notice = "Воспроизведение перенесено".into();
                            self.dirty = true;
                            return true;
                        }
                    }
                }
            }
            _ => {}
        }
        visible && before != self.db.session.live.remote.is_some()
    }
}

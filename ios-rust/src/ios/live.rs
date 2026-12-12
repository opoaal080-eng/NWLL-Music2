use super::*;
use crate::live::{Prepared, State};

impl App {
    pub(super) fn claim_live_playback(&mut self) {
        if self.db.session.together.joined() || !self.player.playing { return; }
        let s = &mut self.db.session.live;
        s.shadow = false;
        s.requested = false;
        if !self.connected || self.db.queue.current().is_none_or(crate::offline::local) {
            s.claim = false;
            return;
        }
        s.claim = true;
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
        if self.db.session.together.joined() || !self.connected || self.account.is_empty() { return; }
        let application: Obj = msg_send![class!(UIApplication), sharedApplication];
        let application_state: isize = msg_send![application, applicationState];
        if application_state != 0 && !self.player.playing { return; }
        if self.live_stream.is_none() && now() >= self.db.session.live.stream_retry {
            self.db.session.live.stream_retry = now().saturating_add(30);
            self.live_stream = network::start_live_stream(self);
        }
        // Advance the local silent mirror between server snapshots.
        if self.db.session.live.shadow && !self.player.playing {
            let s = &self.db.session.live;
            if let Some(remote) = s.remote.as_ref().filter(|r| self.db.queue.current() == Some(r.track_id.as_str())) {
                let elapsed = if remote.playing { s.remote_at.map_or(0., |t| t.elapsed().as_secs_f64().min(8.)) } else {0.};
                let duration = self.duration();
                self.db.queue.position = (remote.position.max(0.) + elapsed).min(if duration > 0. {duration} else {86400.});
                self.progress();
            }
        }
        if self.db.session.live.busy { return; }
        if self.db.session.live.requested || self.db.session.live.claim {
            let s = &mut self.db.session.live;
            let handoff = std::mem::take(&mut s.requested);
            s.busy = true;
            s.next_poll = now().saturating_add(2);
            self.get(Job::LiveRead(handoff));
            return;
        }
        if let Some(remote) = self.db.session.live.pending_event.take() {
            self.pending_draw |= self.apply_live_state(remote);
            if self.db.session.live.busy { return; }
        }
        let s = &mut self.db.session.live;
        if !s.stream_ready && now() >= s.next_poll {
            s.busy = true;
            s.next_poll = now().saturating_add(2);
            self.get(Job::LiveRead(false));
            return;
        }
        if s.owner {
            if let Some(revision) = s.revision {
                if let Some(state) = State::from_queue(&self.db.queue,self.player.playing,revision,&self.device) {
                    let due = s.last_publish.as_ref().is_none_or(|(last,at)| {
                        let elapsed = at.elapsed().as_secs_f64();
                        state.changed(last,elapsed) || elapsed >= if state.playing {2.} else {10.}
                    });
                    if due {
                        let body = state.body(&self.device,false);
                        s.last_publish = Some((state,Instant::now()));
                        s.busy = true;
                        self.send(Job::LiveWrite(false),body);
                    }
                }
            }
        }
    }
    unsafe fn install_live_mirror(&mut self, p: Prepared) -> bool {
        let track_changed = self.db.queue.current() != Some(p.state.track_id.as_str());
        let changed = !self.db.session.live.shadow || track_changed || self.db.queue.ids != p.state.queue
            || self.db.queue.repeat != p.state.repeat || self.db.queue.shuffle != p.state.shuffle || self.db.queue.wave != p.state.wave;
        if !self.db.session.live.shadow || track_changed { self.stop_audio(); }
        p.install(&mut self.db.queue);
        self.db.merge(p.tracks);
        self.db.session.live.shadow = true;
        self.db.session.live.remote_at = Some(Instant::now());
        // Passive mirroring must not add listening history or start an audio decoder.
        self.dirty = true;
        if !changed { self.progress(); }
        changed
    }
    unsafe fn apply_live_state(&mut self, remote: State) -> bool {
        let s = &self.db.session.live;
        if s.revision.is_some_and(|r| remote.revision < r) { return false; }
        let mine = remote.device_id == self.device;
        let other = remote.other(&self.device);
        let lost = s.owner && !mine;
        let mut changed = false;
        if lost && self.player.playing {
            self.toggle();
            self.player.interrupted = false;
            changed = true;
        }
        {
            let s = &mut self.db.session.live;
            s.revision = Some(remote.revision);
            s.owner = mine;
            s.remote = if other {Some(remote.clone())} else {None};
            s.remote_at = Some(Instant::now());
            if mine || !other { s.shadow = false; }
        }
        if other && !self.player.playing && !self.db.session.live.claim && !self.db.session.live.requested {
            // Reuse loaded metadata; only request queue when structure changed.
            if self.db.session.live.shadow && self.db.session.live.mirrored_queue == remote.queue
                && self.db.queue.current() == Some(remote.track_id.as_str()) {
                self.db.queue.position = remote.position.clamp(0.,86400.);
                changed |= self.db.queue.repeat != remote.repeat.min(2) || self.db.queue.shuffle != remote.shuffle || self.db.queue.wave != remote.wave;
                self.db.queue.repeat = remote.repeat.min(2);
                self.db.queue.shuffle = remote.shuffle;
                self.db.queue.wave = remote.wave;
                self.progress();
            } else if remote.queue.len() <= 1000 {
                let tracks: Vec<_> = remote.queue.iter().filter_map(|id| self.db.tracks.get(id).cloned()).collect();
                if tracks.len() == remote.queue.len() {
                    let raw = remote.queue.clone();
                    if let Some(p) = Prepared::new(remote,tracks) {
                        self.db.session.live.mirrored_queue = raw;
                        changed |= self.install_live_mirror(p);
                    }
                } else {
                    let s = &mut self.db.session.live;
                    s.fetching = Some(remote);
                    s.fetch_takeover = false;
                    s.busy = true;
                    self.get(Job::LiveQueue);
                }
            }
        }
        changed
    }
    pub(super) unsafe fn receive_live(&mut self, job: Job, status: isize, v: Value) -> bool {
        if self.db.session.together.joined() { return false; }
        if job == Job::LiveEnd {
            self.live_stream = None;
            let s = &mut self.db.session.live;
            s.stream_ready = false;
            s.stream_retry = now().saturating_add(if matches!(status,404|405|415) {60} else {5});
            s.next_poll = 0;
            return false;
        }
        if job == Job::LiveEvent {
            if let Ok(state) = serde_json::from_value::<State>(v) {
                let s = &mut self.db.session.live;
                s.stream_ready = true;
                if s.revision.is_some_and(|r| state.revision < r) { return false; }
                if s.busy || s.claim || s.requested {
                    if s.pending_event.as_ref().is_none_or(|r| state.revision >= r.revision) { s.pending_event = Some(state); }
                } else { return self.apply_live_state(state); }
            }
            return false;
        }
        let success = status == 200 && v["ok"] != false;
        if !success {
            let s = &mut self.db.session.live;
            let handoff = matches!(job, Job::LiveRead(true) | Job::LiveWrite(true)) || (job == Job::LiveQueue && s.fetch_takeover);
            s.busy = false;
            s.fetching = None;
            s.prepared = None;
            if matches!(job, Job::LiveWrite(_)) { s.owner = false; s.last_publish = None; }
            s.next_poll = now().saturating_add(if status == 404 {30} else {2});
            s.claim = false;
            if handoff { self.notice = v["error"].as_str().unwrap_or("Не удалось перенести воспроизведение").into(); return true; }
            return false;
        }
        match job {
            Job::LiveRead(handoff) => {
                let Ok(remote) = serde_json::from_value::<State>(v) else {
                    self.db.session.live.busy = false;
                    self.db.session.live.claim = false;
                    return false;
                };
                let claim = self.db.session.live.claim;
                self.db.session.live.revision = Some(remote.revision);
                if handoff && remote.other(&self.device) && !claim {
                    let s = &mut self.db.session.live;
                    s.fetching = Some(remote);
                    s.fetch_takeover = true;
                    self.get(Job::LiveQueue);
                    return false;
                }
                if claim {
                    self.db.session.live.claim = false;
                    if let Some(state) = State::from_queue(&self.db.queue,self.player.playing,remote.revision,&self.device) {
                        let body = state.body(&self.device,remote.device_id != self.device);
                        self.db.session.live.last_publish = Some((state,Instant::now()));
                        self.send(Job::LiveWrite(false),body);
                        return false;
                    }
                }
                self.db.session.live.busy = false;
                self.apply_live_state(remote)
            }
            Job::LiveQueue => {
                let s = &mut self.db.session.live;
                let remote = s.fetching.take();
                let takeover = s.fetch_takeover;
                let rows = serde_json::from_value::<Vec<Track>>(v["tracks"].clone()).ok();
                if let Some((state,tracks)) = remote.zip(rows) {
                    let raw = state.queue.clone();
                    if let Some(mut p) = Prepared::new(state,tracks) {
                        if !s.claim && !s.requested {
                            if takeover {
                                p.state.playing = true;
                                let body = p.state.body(&self.device,true);
                                s.prepared = Some(p);
                                self.send(Job::LiveWrite(true),body);
                                return false;
                            } else if !self.player.playing {
                                s.busy = false;
                                s.mirrored_queue = raw;
                                return self.install_live_mirror(p);
                            }
                        }
                    }
                }
                s.busy = false;
                if takeover { self.notice = "Трек больше недоступен на сервере".into(); return true; }
                false
            }
            Job::LiveWrite(handoff) => {
                let s = &mut self.db.session.live;
                s.busy = false;
                let Some(revision) = v["revision"].as_u64() else { s.prepared = None; s.owner = false; return false; };
                s.revision = Some(revision);
                s.owner = true;
                s.remote = None;
                s.shadow = false;
                if handoff {
                    let p = s.prepared.take();
                    if !s.claim {
                        if let Some(p) = p {
                            self.report(false);
                            p.install(&mut self.db.queue);
                            self.db.merge(p.tracks);
                            self.start_at(None,true);
                            self.dirty = true;
                            return true;
                        }
                    }
                }
                false
            }
            _ => false
        }
    }
}

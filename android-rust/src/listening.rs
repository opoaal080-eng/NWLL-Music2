use super::*;

/// Keep the playing session separate from the queue: the queue can already
/// point to the next song before its decoder is activated.
#[derive(Default)]
pub(super) struct SessionTime {
    id: String,
    session: String,
    total: f64,
    submitted: f64,
    learned: f64,
}

impl App {
    pub(super) fn begin_listen(&mut self, id: &str) {
        self.checkpoint_listen(false);
        self.listening = SessionTime {
            id: id.into(),
            session: uuid(),
            ..Default::default()
        };
    }

    pub(super) fn heard(&mut self, delta: f64) -> bool {
        if !(0.0..1.5).contains(&delta) || self.db.queue.current() != Some(&self.listening.id) {
            return false;
        }
        let l = &mut self.listening;
        l.total += delta;
        let checkpoint = l.total - l.learned >= 5.;
        if checkpoint {
            self.db.browse.listen(&l.id, &l.session, now(), l.total);
            if let Some(t) = self.db.tracks.get(&l.id) {
                self.db
                    .profile
                    .learn(t, l.total - l.learned, false, self.db.queue.wave, now());
            }
            l.learned = l.total;
        }
        if l.total - l.submitted >= if l.submitted == 0. { 5. } else { 20. } {
            self.checkpoint_listen(false);
        }
        checkpoint
    }

    pub(super) fn checkpoint_listen(&mut self, skipped: bool) {
        let l = &mut self.listening;
        if l.total > 0. && (l.total > l.submitted || skipped) {
            self.db
                .browse
                .record_play(&l.id, &l.session, now(), l.total, skipped);
            l.submitted = l.total;
            self.position_dirty = true;
        }
    }

    pub(super) fn sync_listening(&mut self) {
        if self.online
            && self.signed()
            && !self.preview
            && !self.db.session.access.limited
            && !self.session.csrf.is_empty()
        {
            if let Some(body) = self.db.browse.next_report(now()) {
                self.send(Job::Report, body);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_follows_played_time_not_seek_position_or_queue_selection() {
        let mut a = App::new(std::env::temp_dir(), true);
        a.preview = false;
        a.online = true;
        a.session.account = "fixture".into();
        a.session.csrf = "fixture".into();
        a.db.queue.start(&["one".into(), "two".into()], 0, false);
        a.begin_listen("one");
        for _ in 0..21 {
            a.heard(0.5);
        }
        a.heard(150.);
        a.heard(-12.);
        a.sync_listening();
        let body = a
            .pending
            .iter()
            .find_map(|e| match e {
                Effect::Http(r) if r.job == Job::Report => Some(r.body.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(body["seconds"], 5.);
        a.db.queue.select(1);
        a.begin_listen("two");
        a.receive(Job::Report, 200, json!({"ok":true}));
        let end = a.db.browse.next_report(now()).unwrap();
        assert_eq!(end["track_id"], "one");
        assert_eq!(end["seconds"], 10.5);
        assert_eq!(end["session_id"], body["session_id"]);
        assert_ne!(end["session_id"], a.listening.session);
    }

    #[test]
    fn account_view_reloads_after_sync_during_initial_fetch() {
        let mut a = App::new(std::env::temp_dir(), true);
        a.preview = false;
        a.online = true;
        a.session.account = "fixture".into();
        a.session.csrf = "fixture".into();
        a.page = Page::Identity;
        a.db.browse.record_play("one", "id", now(), 28., false);
        a.act(Action::IdentitySource(true));
        a.receive(Job::Access, 200, json!({"premium":false}));
        a.receive(
            Job::Premium,
            200,
            json!({"premium":true,"expires_at":now()+3600}),
        );
        a.receive(Job::Report, 200, json!({"ok":true}));
        a.receive(
            Job::Statistics,
            200,
            json!({"seconds":0,"sessions":0,"artists":[],"tracks":[],"months":[]}),
        );
        assert_eq!(
            a.pending
                .iter()
                .filter(|e| matches!(e,Effect::Http(r) if r.job==Job::Statistics))
                .count(),
            2
        );
        a.receive(
            Job::Statistics,
            200,
            json!({"seconds":28,"sessions":1,"artists":[],"tracks":[],"months":[]}),
        );
        assert!(
            matches!(a.db.session.identity.remote,music::identity::Remote::Ready(data) if data.seconds==28.)
        );
    }
}

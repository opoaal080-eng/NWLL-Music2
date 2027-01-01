//! Only a registered Android installation may start an authenticated stream.
use super::*;

#[derive(Default)]
pub(super) struct Connection {
    pub checking: bool,
    pub(super) retry_at: Option<u64>,
    failures: u8,
    // Many endpoints can reject one device token at the same time.
    verify_after: u64,
    pub(super) verifying: bool,
    awaiting_track: Option<u64>,
    // Only one session renewal per selection, including across decoder failover.
    renewed_stream: bool,
}

pub(super) fn android_id(id: &str) -> bool {
    id.strip_prefix("android_")
        .is_some_and(|suffix| (12..=100).contains(&suffix.len()) && music::device::valid_id(suffix))
}

impl Session {
    // The device registration outlives the login. Scope the credential to
    // both account and installation. Do not retain cookies, CSRF or email.
    fn binding_path(&self, root: &std::path::Path) -> PathBuf {
        library::scoped(root, ORIGIN, &self.account).join("android-binding.json")
    }

    pub(super) fn remember_binding(&self, root: &std::path::Path) {
        if self.account.is_empty() || !android_id(&self.device) || self.token.is_empty() {
            return;
        }
        let path = self.binding_path(root);
        let value = music::device::binding(&self.device, &self.device, &self.token);
        let _ = library::atomic(&path, value.as_bytes());
    }

    pub(super) fn restore_binding(&mut self, root: &std::path::Path) {
        if self.account.is_empty() || !self.token.is_empty() || !android_id(&self.device) {
            return;
        }
        if let Ok(saved) = fs::read_to_string(self.binding_path(root)) {
            let (id, token) = music::device::restore(&self.device, &saved);
            if saved.starts_with('{') && id == self.device && (32..=128).contains(&token.len())
                && token.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            {
                self.token = token;
            }
        }
    }

    pub(super) fn forget_binding(&mut self, root: &std::path::Path) {
        self.token.clear();
        let _ = fs::remove_file(self.binding_path(root));
        self.save(root);
    }

    // Builds up to 67 persisted just the UUID. Preserve that installation's
    // suffix and the login cookie, but discard any ID-bound token.
    pub(super) fn ensure_android_id(&mut self, root: &std::path::Path) {
        use std::io::Read;
        if android_id(&self.device) {
            return;
        }
        let suffix =
            if self.device.len() == 32 && self.device.bytes().all(|c| c.is_ascii_hexdigit()) {
                self.device.clone()
            } else {
                let mut id = [0; 16];
                if fs::File::open("/dev/urandom")
                    .and_then(|mut f| f.read_exact(&mut id))
                    .is_err()
                {
                    self.device.clear();
                    return;
                }
                id.iter().map(|b| format!("{b:02x}")).collect()
            };
        self.device = format!("android_{suffix}");
        self.token.clear();
        self.save(root);
    }
}
impl App {
    pub(super) fn register_device(&mut self) {
        let body = music::device::registration(
            "android", "Nightwell Android", &self.session.device, &self.session.token,
        );
        self.connection.checking = true;
        self.send(Job::Register, body);
    }

    pub(super) fn check_connection(&mut self) {
        if self.preview || self.connection.checking || self.busy || self.challenge.is_some() {
            return;
        }
        self.connection.checking = true;
        self.connection.retry_at = None;
        self.db.session.api_offline = false;
        self.get(Job::Me);
    }
    // Only the session endpoint can confirm that a login has expired. Avoid
    // restarting all catalog requests if an optional endpoint rejected us.
    pub(super) fn verify_session(&mut self) -> bool {
        if self.connection.checking {
            return true;
        }
        if self.preview
            || self.busy
            || self.challenge.is_some()
            || !self.signed()
            || now() < self.connection.verify_after
        {
            return false;
        }
        self.connection.verify_after = now() + 30;
        self.connection.verifying = true;
        self.check_connection();
        true
    }

    pub(super) fn reconnect(&mut self, foreground: bool) {
        if self
            .connection
            .retry_at
            .is_some_and(|at| foreground || now() >= at)
        {
            self.check_connection();
        }
    }
    pub(super) fn connection_failed(&mut self, status: isize) {
        self.online = false;
        self.connection.checking = false;
        self.db.session.home.awaiting_catalog = false;
        self.db.session.api_offline = true;
        self.db.refresh_home(false, now());
        if status <= 0 || matches!(status, 408 | 500..=599) {
            let delay = [3, 10, 30, 60][self.connection.failures.min(3) as usize];
            self.connection.failures = self.connection.failures.saturating_add(1);
            self.connection.retry_at = Some(now() + delay);
        }
        if self.connection.awaiting_track.take() == Some(self.gen) && self.loading {
            self.loading = false;
            self.pending.push(Effect::Stop);
            // The screen already shows notice, including the full player.
        }
    }
    pub(super) fn renew_stream(&mut self, status: i32) -> bool {
        if status != 401
            || self.connection.renewed_stream
            || !self.loading
            || self.preview
            || !self.signed()
            || self.session.cookie.is_empty()
            || self.busy
            || self.challenge.is_some()
            || self.db.session.access.limited
        {
            return false;
        }
        self.connection.renewed_stream = true;
        self.connection.awaiting_track = Some(self.gen);
        self.online = false;
        self.check_connection();
        true
    }

    pub(super) fn connected(&mut self) -> bool {
        let old = std::mem::take(&mut self.connection);
        self.online = true;
        self.notice.clear();
        self.db.session.access.limited = false;
        self.db.session.access.rebind = None;
        self.db.session.api_offline = false;
        self.connection.renewed_stream = old.renewed_stream;
        self.connection.verify_after = old.verify_after;
        if old.awaiting_track == Some(self.gen) && self.loading {
            self.pending.push(Effect::Play(self.gen));
        }
        // A token refresh needs no second copy of the user's entire catalog.
        old.renewed_stream && old.awaiting_track.is_some() && old.failures == 0
    }
    pub(super) fn request_track(&mut self, id: &str) {
        self.connection.renewed_stream = false;
        if self.online
            || !self.signed()
            || self.session.cookie.is_empty()
            || music::offline::local(id)
            || library::audio(&self.dir, id).is_file()
        {
            self.pending.push(Effect::Play(self.gen));
        } else if self.db.session.access.limited {
            self.loading = false;
            self.pending.push(Effect::Stop);
            self.act(Action::Go(Page::Devices));
        } else {
            // A tap on a cached catalog row can beat /me and device registration.
            self.connection.awaiting_track = Some(self.gen);
            self.check_connection();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn root() -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("nw-android-{}-{}", std::process::id(), random()));
        fs::create_dir_all(&path).unwrap();
        path
    }
    #[test]
    fn relogin_only_restores_binding_for_the_same_account_and_phone() {
        let dir = root();
        let mut a = App::new(dir.clone(), false);
        let id = a.session.device.clone();
        let key = "a".repeat(43);
        a.session.cookie = "nw_session=secret".into();
        a.receive(Job::Auth(false), 200, json!({"user":{"id":"a"},"csrf":"private"}));
        a.receive(Job::Register, 200, json!({"ok":true,"device_token":key}));
        let saved = fs::read_to_string(a.session.binding_path(&dir)).unwrap();
        assert!(!saved.contains("secret") && !saved.contains("private"));
        a.receive(Job::Logout, 200, Value::Null);
        let mut a = App::new(dir.clone(), false);
        assert!(a.session.token.is_empty() && a.session.cookie.is_empty());
        a.receive(Job::Auth(false), 200, json!({"user":{"id":"b"}}));
        assert!(a.session.token.is_empty());
        a.receive(Job::Auth(false), 200, json!({"user":{"id":"a"}}));
        assert!(matches!(a.pending.pop(), Some(Effect::Http(r))
            if r.job==Job::Register && r.body["device_token"]==key && r.body["device_id"]==id));
        a.session.device = "android_0123456789abcdef".into();
        a.session.token.clear();
        a.session.restore_binding(&dir);
        assert!(a.session.token.is_empty());
        a.session.device=id;
        a.session.restore_binding(&dir);
        a.receive(Job::Register, 401, json!({"code":"invalid_device_token"}));
        a.session.restore_binding(&dir);
        assert!(a.session.token.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_key_requires_an_exact_inactive_device_and_explicit_confirmation() {
        use music::access::Change;
        for current in [true, false] {
            let dir = root();
            let mut a = App::new(dir.clone(), false);
            let id = a.session.device.clone();
            a.session.cookie = "nw_session=test".into();
            a.receive(Job::Me, 200, json!({"user":{"id":"a"}}));
            a.pending.clear();
            a.loading = true;
            a.connection.awaiting_track = Some(a.gen);
            a.receive(Job::Register, 401, json!({"code":"device_token_required"}));
            assert!(a.page==Page::Devices && !a.loading && a.notice.is_empty() && a.signed());
            assert!(!a.pending.iter().any(|e|matches!(e, Effect::Alert(_))));
            let Some(Effect::Http(request)) = a.pending.pop() else { panic!() };
            assert!(matches!(request.job, Job::Devices(_)));
            a.pending.clear();
            a.receive(request.job, 200, json!({"count":2,"limit":2,"devices":[
                {"id":id,"name":"Phone","platform":"android","current":current,"blocked":false},
                {"id":"another","name":"Other","platform":"android","current":false,"blocked":false}]}));
            let change = Change::Unlink(id.clone());
            assert!(!a.db.session.access.allows(&Change::Unlink("another".into())));
            assert_eq!(a.db.session.access.allows(&change), !current);
            assert!(a.pending.is_empty());
            if !current {
                let view = ui::scene(&a.model(&[]), 360., 800., 26., 20.);
                assert!(view.content.iter().any(|(_,item)| matches!(item,Item::Text(s,..) if s=="Обновить привязку")));
                a.act(Action::AccessChange(change.clone()));
                assert!(a.page==Page::ConfirmAccess(change.clone()) && a.pending.is_empty());
                a.act(Action::Back);
                assert!(a.pending.is_empty());
                a.act(Action::AccessChange(change.clone()));
                a.act(Action::AccessChange(change));
                let Some(Effect::Http(delete)) = a.pending.pop() else {panic!()};
                assert!(delete.method=="DELETE" && delete.path.ends_with(&id));
                a.receive(delete.job, 200, json!({"ok":true}));
                assert!(matches!(a.pending.pop(), Some(Effect::Http(r)) if r.job==Job::Me));
                a.receive(Job::Me, 200, json!({"user":{"id":"a"}}));
                assert!(matches!(a.pending.pop(), Some(Effect::Http(r)) if r.job==Job::Register && r.body["device_id"]==id));
                a.receive(Job::Register, 200, json!({"ok":true,"device_token":"b".repeat(43)}));
                assert!(a.online && a.db.session.access.rebind.is_none() && !a.db.session.access.limited);
            }
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn rejected_key_is_removed_once_and_does_not_log_out_or_change_device() {
        for accept in [false, true] {
            let dir = root();
            let mut a = App::new(dir.clone(), false);
            let device = a.session.device.clone();
            a.session.cookie = "nw_session=valid".into();
            a.receive(Job::Auth(false), 200, json!({"user":{"id":"user"}}));
            a.receive(Job::Register, 200, json!({"ok":true,"device_token":"old"}));
            a.pending.clear();
            a.receive(Job::Profile, 403, json!({"code":"invalid_device_token"}));
            assert!(matches!(a.pending.pop(), Some(Effect::Http(r)) if r.job == Job::Me));
            a.receive(Job::Me, 200, json!({"user":{"id":"user"},"csrf":"fresh"}));
            assert!(matches!(a.pending.pop(), Some(Effect::Http(r)) if r.job == Job::Register && r.body["device_token"]=="old"));
            let denial = json!({"error":"Недействительный ключ устройства."});
            a.receive(Job::Register, 401, denial.clone());
            assert!(matches!(a.pending.pop(), Some(Effect::Http(r)) if r.job == Job::Register &&
                r.body["device_id"]==device && r.body.get("device_token").is_none()));
            assert!(Session::load(&dir).token.is_empty());
            if accept {
                a.receive(Job::Register, 200, json!({"ok":true,"device_token":"new"}));
                assert!(a.online && Session::load(&dir).token=="new");
            } else {
                a.receive(Job::Register, 401, denial);
                assert!(a.pending.is_empty() && !a.connection.checking && !a.online);
                assert!(a.connection.retry_at.is_none());
            }
            let saved = Session::load(&dir);
            assert!(a.signed() && saved.device==device && saved.cookie=="nw_session=valid");
            assert_eq!(saved.csrf, "fresh");
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn secondary_rejections_verify_once_and_preserve_login_on_resume() {
        let dir = root();
        let mut a = App::new(dir.clone(), false);
        a.session.cookie = "nw_session=valid".into();
        a.receive(Job::Auth(false), 200, json!({"user":{"id":"user"}}));
        a.receive(
            Job::Register,
            200,
            json!({"ok":true,"device_token":"device"}),
        );
        a.pending.clear();
        let epoch = a.epoch;
        for job in [Job::Profile, Job::Daily, Job::Likes] {
            a.receive(job, 401, Value::Null);
            a.reconnect(true);
        }
        assert!(matches!(a.pending.as_slice(), [Effect::Http(r)] if r.job == Job::Me));
        a.pending.clear();
        a.receive(Job::Me, 200, json!({"user":{"id":"user"},"csrf":"updated"}));
        a.receive(Job::Premium, 401, Value::Null);
        assert!(a.signed() && a.online && a.epoch == epoch && a.pending.is_empty());
        assert!(a.page == Page::Home);
        let mut resumed = App::new(dir.clone(), false);
        assert_eq!(resumed.session.cookie, "nw_session=valid");
        assert_eq!(resumed.session.csrf, "updated");
        resumed.receive(Job::Me, 503, Value::Null);
        assert!(resumed.signed());
        resumed.reconnect(true);
        resumed.receive(Job::Me, 401, Value::Null);
        assert!(!resumed.signed() && resumed.page == Page::Account);
        assert!(Session::load(&dir).cookie.is_empty());
        assert_eq!(resumed.session.device, a.session.device);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn registration_errors_cannot_loop_or_discard_valid_session() {
        let dir = root();
        let mut a = App::new(dir.clone(), false);
        a.session.cookie = "nw_session=test".into();
        a.receive(Job::Auth(false), 200, json!({"user":{"id":"user"}}));
        a.pending.clear();
        a.receive(Job::Register, 401, Value::Null);
        assert!(matches!(a.pending.pop(), Some(Effect::Http(r)) if r.job == Job::Me));
        a.receive(Job::Me, 200, json!({"user":{"id":"user"}}));
        assert!(matches!(a.pending.pop(), Some(Effect::Http(r)) if r.job == Job::Register));
        a.receive(Job::Register, 401, Value::Null);
        assert!(a.signed() && !a.online && !a.connection.checking && a.pending.is_empty());
        a.receive(Job::Me, 200, json!({"user":null}));
        assert!(!a.signed());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn migrate_device_without_losing_account_or_rotating_on_restart() {
        let dir = root();
        let initial = Session::load(&dir);
        assert!(initial.device.starts_with("android_"));
        assert_eq!(initial.device.len(), 40);
        assert_eq!(initial.device, Session::load(&dir).device);
        let id = "0123456789abcdef0123456789abcdef";
        Session {
            device: id.into(),
            token: "old".into(),
            account: "user".into(),
            cookie: "nw_session=test".into(),
            ..Default::default()
        }
        .save(&dir);
        let mut a = App::new(dir.clone(), false);
        assert_eq!(a.session.cookie, "nw_session=test");
        assert_eq!(a.session.device, format!("android_{id}"));
        assert_eq!(a.session.device, Session::load(&dir).device);
        assert!(a.session.token.is_empty());
        a.receive(Job::Me, 200, json!({"user":{"id":"user"},"csrf":"csrf"}));
        assert!(a.pending.iter().any(|e|matches!(e,Effect::Http(r) if r.job==Job::Register &&
            r.body["device_id"]==a.session.device && r.body["platform"]=="android" && r.body.get("device_token").is_none())));
        a.receive(Job::Register, 200, json!({"ok":true,"device_token":"new"}));
        assert!(a.online);
        assert_eq!(Session::load(&dir).token, "new");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn registration_gates_streams_but_not_local_audio() {
        let dir = root();
        let mut a = App::new(dir.clone(), false);
        a.session.account = "user".into();
        a.session.cookie = "nw_session=test".into();
        a.db.queue
            .start(&["local_file".into(), "catalog".into()], 0, false);
        a.start();
        assert!(a.pending.iter().any(|e| matches!(e, Effect::Play(_))));
        a.pending.clear();
        a.db.queue.index = 1;
        a.start();
        assert!(a.pending.is_empty());
        a.receive(Job::Me, 503, Value::Null);
        assert!(!a.loading && !a.online);
        a.pending.clear();
        a.reconnect(true);
        a.reconnect(true);
        assert_eq!(a.pending.len(), 1);
        a.receive(Job::Me, 200, json!({"user":{"id":"user"}}));
        a.start();
        a.start();
        assert!(!a.pending.iter().any(|e| matches!(e, Effect::Play(_))));
        a.receive(Job::Register, 200, json!({"ok":true}));
        assert_eq!(
            a.pending
                .iter()
                .filter(|e| matches!(e, Effect::Play(_)))
                .count(),
            1
        );
        assert!(a
            .pending
            .iter()
            .any(|e| matches!(e,Effect::Play(g) if *g==a.gen)));
        assert!(a.notice.is_empty() && a.online);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn stream_revalidation_is_bounded_and_respects_cancellation() {
        let dir = root();
        let mut a = App::new(dir.clone(), false);
        a.session.account = "user".into();
        a.session.cookie = "nw_session=test".into();
        a.receive(Job::Me, 200, json!({"user":{"id":"user"}}));
        a.receive(Job::Register, 200, json!({"ok":true,"device_token":"old"}));
        a.db.queue.start(&["catalog".into()], 0, false);
        a.start();
        a.pending.clear();
        assert!(!a.renew_stream(403));
        assert!(a.renew_stream(401));
        assert_eq!(a.pending.len(), 1);
        assert!(matches!(a.pending.pop(),Some(Effect::Http(r)) if r.job==Job::Me));
        a.receive(Job::Me, 200, json!({"user":{"id":"user"}}));
        a.pending.clear();
        a.receive(Job::Register, 200, json!({"ok":true,"device_token":"new"}));
        assert_eq!(a.session.token, "new");
        assert!(matches!(a.pending.as_slice(), [Effect::Play(g)] if *g == a.gen));
        assert!(!a.renew_stream(401));
        a.start();
        assert!(a.renew_stream(401));
        a.receive(Job::Me, 200, json!({"user":{"id":"user"}}));
        a.act(Action::Toggle);
        a.pending.clear();
        a.receive(Job::Register, 200, json!({"ok":true}));
        assert_eq!(a.session.token, "new");
        assert!(a.pending.is_empty() && !a.loading);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn device_limit_shows_registered_devices_and_requires_confirmation() {
        let dir = root();
        let mut a = App::new(dir.clone(), false);
        a.receive(Job::Me, 200, json!({"user":{"id":"user"}}));
        a.pending.clear();
        a.receive(Job::Register, 409, json!({"code":"device_limit","limit":2}));
        assert!(a.page == Page::Devices && a.db.session.access.limited);
        assert!(a.connection.retry_at.is_none());
        let Some(Effect::Http(r)) = a.pending.pop() else {
            panic!()
        };
        assert!(matches!(r.job, Job::Devices(_)) && a.pending.is_empty());
        a.receive(r.job,200,json!({"count":1,"limit":1,"devices":[{"id":"other","name":"phone","platform":"android","current":false,"blocked":false}]}));
        let change = music::access::Change::Unlink("other".into());
        a.act(Action::AccessChange(change.clone()));
        assert!(a.pending.is_empty() && a.page == Page::ConfirmAccess(change.clone()));
        a.act(Action::AccessChange(change));
        let Some(Effect::Http(r)) = a.pending.pop() else {
            panic!()
        };
        assert_eq!(r.method, "DELETE");
        a.receive(r.job, 200, json!({"ok":true}));
        assert!(a
            .pending
            .iter()
            .any(|e| matches!(e,Effect::Http(r) if r.job==Job::Me)));
        fs::remove_dir_all(dir).unwrap();
    }
}

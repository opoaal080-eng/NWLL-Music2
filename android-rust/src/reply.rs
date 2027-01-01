use super::*;
use music::ui::{Action, Page};
impl App {
    pub fn receive(&mut self, job: Job, status: isize, mut v: Value) {
        let rows = if (200..300).contains(&status) {
            job.take_tracks(&mut v)
        } else {
            None
        };
        self.receive_rows(job, status, v, rows);
    }
    pub(super) fn receive_rows(
        &mut self,
        job: Job,
        status: isize,
        mut v: Value,
        tracks: Option<Vec<library::Track>>,
    ) {
        use Job::*;
        if !self.current_search(&job) {
            return;
        }
        if let Provider { priority, .. } = &job {
            self.provider_reply(*priority, tracks, &v);
            return;
        }
        let persistent = !matches!(
            job,
            Search(_)
                | Statistics
                | Quality
                | Premium
                | Renewal
                | Access
                | Register
                | Me
                | Profile
                | ReadPlayback(_)
        );
        let home_data = matches!(
            job,
            Register | Tracks | Likes | Lists | Daily | Like(..) | Playlist(_) | Download(_)
        );
        if matches!(job, Tracks) {
            self.db.session.home.awaiting_catalog = false;
        }
        match job {
            Widget(_) | WidgetState => {
                self.widget_reply(job, status, &v);
                return;
            }
            Import(g, t) => {
                self.import_reply(g, t, status, v);
                return;
            }
            Together(code, task) => {
                self.room_reply(code, task, status, v);
                return;
            }
            Alternatives(..) | CheckList(..) | Replace(..) => {
                self.replacement_reply(job, status, v);
                return;
            }
            Transfer(g, t) => {
                self.batch_reply(g, t, status, v);
                return;
            }
            ShareLink(g) => {
                self.share_reply(g, status, v);
                return;
            }
            _ => (),
        }
        if matches!(job, Auth(_) | Register) {
            self.busy = false
        }
        if matches!(job, Wave(_)) {
            self.wave_loading = false
        }
        if let Download(id) = &job {
            self.downloading.remove(id);
        }
        if job == Logout {
            self.reset_account();
            return;
        }
        if let Support(serial, t) = &job {
            use music::support::Outcome;
            match self.db.session.support.finish(*serial, t, status, v) {
                Outcome::Created(id) | Outcome::Reload(id) => {
                    self.act(Action::Go(Page::Ticket(id)))
                }
                _ => (),
            }
            return;
        }
        if let Manage(g, c) = &job {
            let Some(ok) = self.db.session.access.finish(*g, c, status, &v) else {
                return;
            };
            if self.page == Page::ConfirmAccess(c.clone()) {
                self.act(Action::Back);
            }
            if ok && self.db.session.access.limited && matches!(c, music::access::Change::Unlink(_))
            {
                // Never offer a second removal while registration is in flight.
                self.db.session.access.devices = None;
                self.check_connection();
            } else {
                self.act(Action::RefreshAccess);
            }
            return;
        }
        if let Devices(g) = job {
            self.db
                .session
                .access
                .read_devices(g, status, v, &self.session.device);
            return;
        }
        if let Family(g) = job {
            self.db
                .session
                .access
                .read_family(g, status, v, &self.session.account);
            return;
        }
        if job == Report {
            let synced = self.db.browse.report_done(status, &v, now());
            self.position_dirty = true;
            if self.page == Page::Identity
                && self
                    .db
                    .session
                    .identity
                    .refresh_after_sync(synced && !self.db.browse.reports_pending())
            {
                self.get(Statistics);
            }
            return;
        }
        if job == Statistics {
            use music::identity::Remote;
            let rights = &self.db.session.browse;
            self.db.session.identity.remote =
                if status == 403 || rights.premium_until.max(rights.family_until) <= now() {
                    Remote::Locked
                } else if status == 200 {
                    self.db.account_statistics(v)
                } else {
                    Remote::Failed
                };
            if self.page == Page::Identity && self.db.session.identity.refresh_after_sync(false) {
                self.get(Statistics);
            }
            return;
        }
        if let PublishPlayback(_) = job {
            self.live.complete(status, v["revision"].as_u64());
            return;
        }
        if matches!(job, Me | Register | Auth(_)) {
            self.connection.checking = false;
        }
        // An existing ID is not proof of ownership. A fresh login with a
        // missing key needs explicit confirmation of the old binding.
        let lost = job == Register && status == 401 && v["code"] == "device_token_required"
            && self.session.token.is_empty();
        if self.signed() && (lost || (status == 409 && v["code"] == "device_limit")) {
            self.db.session.access.rebind = lost.then(|| self.session.device.clone());
            self.db.session.access.limited = true;
            self.connection_failed(status);
            if self.page != Page::Devices || job == Register {
                self.act(Action::Go(Page::Devices));
            }
            return;
        }
        if music::device::rejected(status, &v)
            || (job == Register && status == 401 && v["code"] == "device_required")
        {
            if job == Register && self.signed() && !self.session.token.is_empty() {
                // Invalidate only on a definitive registration rejection, never
                // on a delayed catalog response. Keep the cookie and device ID.
                self.session.forget_binding(&self.root);
                self.register_device();
            } else if matches!(job, Me | Register | Auth(_)) {
                self.notice = "Сервер отклонил ключ устройства. Повтори подключение".into();
                self.connection_failed(403);
            } else if self.online && self.verify_session() {
                self.online = false; // Verify the binding too, even for the same user.
            }
            return;
        }
        if matches!(job, Premium | Access) && status != 401 {
            let family = job == Access;
            let end = if status == 200 && v["premium"] == true {
                v["expires_at"]
                    .as_f64()
                    .map(|x| x as u64)
                    .unwrap_or_else(|| if family { now() + 300 } else { 0 })
            } else {
                0
            };
            let rights = &mut self.db.session.browse;
            if family {
                rights.family_until = end;
            } else {
                rights.premium_until = end;
            }
            if self.db.session.identity.remote.checked(
                family,
                rights.premium_until.max(rights.family_until) > now(),
            ) {
                self.get(Statistics)
            }
            return;
        }
        let invalid = match job {
            Register => v["ok"] != true,
            Me | Auth(_) => {
                v["challenge"]["id"].as_str().is_none()
                    && !(job == Me && v.get("user") == Some(&Value::Null))
                    && !v["user"]["id"].as_str().is_some_and(|id| !id.is_empty())
            }
            _ => false,
        };
        if (!(200..300).contains(&status) || invalid) && !(job == Register && status == 404) {
            if matches!(job, CopySource(_) | LoadList(_)) {
                self.copy = None;
                self.db.session.browse.task = None;
                self.notice = "Не удалось загрузить список".into();
            }
            if let Refill(g, _) = job {
                self.refill.receive(&mut self.db, g, vec![], now());
                return;
            }
            if status == 401 && self.signed() && !matches!(job, Auth(_)) {
                if job == Me {
                    self.reset_account();
                    self.notice = "Сессия истекла. Войди снова".into();
                } else if !self.verify_session() && job == Register {
                    // A second registration rejection must not create a login loop.
                    self.notice = "Сервер отклонил регистрацию устройства (401)".into();
                    self.connection_failed(status);
                }
                return;
            }
            if matches!(
                job,
                Auth(_)
                    | Register
                    | Download(_)
                    | Search(_)
                    | Wave(_)
                    | Create
                    | Edit(_)
                    | Rename(_)
                    | Nickname
                    | DeleteList(_)
            ) || job == Me
            {
                self.notice = v["error"]
                    .as_str()
                    .or(v["detail"].as_str())
                    .or(v["message"].as_str())
                    .map(str::to_owned)
                    .unwrap_or_else(|| match status {
                        s if s <= 0 => "Не удалось подключиться к Nightwell".into(),
                        200..=299 => "Некорректный ответ Nightwell".into(),
                        401 => "Проверь данные для входа".into(),
                        _ => format!("Ошибка Nightwell ({status})"),
                    });
            }
            if matches!(job, Me | Register) {
                self.connection_failed(if (200..300).contains(&status) {
                    -1
                } else {
                    status
                });
            }
            return;
        }

        if matches!(job, Tracks) && tracks.is_none() {
            // Keep the last working catalog on a malformed response.
            return;
        }
        let rows = tracks.unwrap_or_default();
        if !rows.is_empty() {
            self.invalidate_search();
        }
        match job {
            Auth(_) | Me => {
                self.notice.clear();
                self.db.session.api_offline = false;
                self.connection.retry_at = None;
                if let Some(csrf) = v["csrf"].as_str() {
                    self.session.csrf = csrf.into()
                }
                if let Some(id) = v["challenge"]["id"].as_str() {
                    self.fields.clear();
                    self.challenge = Some((id.into(), v["challenge"]["action"] == "register"));
                    self.notice = "Код отправлен на почту".into();
                    return;
                }
                if let Some(id) = v["user"]["id"].as_str().filter(|s| !s.is_empty()) {
                    let verifying = std::mem::take(&mut self.connection.verifying);
                    if job == Me && verifying && self.online && self.session.account == id {
                        self.session.save(&self.root);
                        return;
                    }
                    if self.session.account != id {
                        self.epoch += 1;
                        self.ranking = Default::default();
                        self.query.clear();
                        self.results.clear();
                        self.widgets = Default::default();
                        self.connection = Default::default();
                        self.session.remember_binding(&self.root);
                        self.session.token.clear();
                        self.session.account = id.into();
                        self.dir = library::scoped(&self.root, ORIGIN, id);
                        self.db = Library::load(&self.dir).unwrap_or_default();
                    }
                    let _ = fs::create_dir_all(&self.dir);
                    self.fields.clear();
                    self.challenge = None;
                    self.notice.clear();
                    self.session.email = v["user"]["email"].as_str().unwrap_or("").into();
                    self.db.session.support.authorized = v["user"]["is_admin"] == true;
                    self.session.restore_binding(&self.root);
                    self.register_device();
                } else if self.signed() && v["user"].is_null() {
                    self.reset_account();
                    self.notice = "Сессия истекла. Войди снова".into();
                    return;
                }
                self.session.save(&self.root);
            }
            Register => {
                let limited = self.db.session.access.limited;
                if let Some(token) = v["device_token"].as_str() {
                    if let Some(id) = v["device_id"].as_str().filter(|id| connection::android_id(id)) {
                        self.session.device = id.into();
                    }
                    self.session.token = token.into();
                    self.session.remember_binding(&self.root);
                }
                self.session.save(&self.root);
                if self.connected() {
                    return;
                }
                self.db.session.home.awaiting_catalog = true;
                if limited && self.page == Page::Devices {
                    self.db.session.access.message = "Устройство подключено".into();
                    self.act(Action::RefreshAccess);
                }
                if self.page == Page::Account {
                    self.page = Page::Home;
                    self.scroll = 0.;
                }
                for job in [
                    Likes,
                    Lists,
                    Daily,
                    Tracks,
                    ReadPlayback(0),
                    Profile,
                    Artists(vec![]),
                    Smart,
                    Quality,
                    Premium,
                ] {
                    self.get(job)
                }
                for (id, yes) in self.db.pending.clone() {
                    self.get(Like(id, yes))
                }
            }
            ReadPlayback(_) => {
                if let Some(s) = live::Snapshot::parse(v) {
                    if self.live.observe(&s, &self.session.device) {
                        self.playing = false;
                        self.loading = false;
                        self.gen += 1;
                        self.pending.push(Effect::Stop);
                        s.mirror(&mut self.db.queue);
                        if !self.db.tracks.contains_key(&s.track_id) {
                            self.get(Metadata(s.track_id))
                        }
                    }
                    return;
                }
            }
            Tracks => {
                self.db.catalog = self.db.merge(rows);
                self.db.invalidate_home_catalog();
                if !self.query.is_empty() {
                    self.rank()
                }
            }
            Metadata(_) => {
                self.db.merge(rows);
            }
            Artists(batch) => {
                self.db.artists.sync(&self.session.account, &batch, &v);
            }
            Artist(n) => {
                let ids = self.db.merge(rows);
                if self.page == Page::Artist(n) && !ids.is_empty() {
                    self.artist = ids
                }
            }
            Daily => {
                if let Ok(rows) = serde_json::from_value(v) {
                    self.db.set_daily(rows)
                }
            }
            SaveDaily(..) => {
                self.get(Daily);
                self.get(Lists)
            }
            Smart => {
                if let Ok(p) = serde_json::from_value(v["playlists"].take()) {
                    self.db.session.smart = p
                }
            }
            SmartTracks(id) => {
                let ids = self.db.merge(rows);
                self.db.session.smart_tracks.insert(id, ids);
            }
            CreateSmart => self.get(Smart),
            Renewal => {
                self.db.session.services.renewal =
                    Some(v["has_lava_subscription"] == true && v["auto_renewal"] == "active")
            }
            Profile | Nickname => {
                if v["user_id"] == self.session.account {
                    if let Some(n) = v["nickname"].as_str() {
                        if self.db.nickname != n {
                            self.db.nickname = n.into();
                            self.save = true;
                        }
                        let draft = &mut self.db.session.services.nickname_draft;
                        if job == Nickname && draft.as_deref().is_some_and(|s| s.trim() == n) {
                            *draft = None;
                            self.notice = "Ник сохранён".into();
                        }
                        if self.page == Page::Account && draft.is_none() {
                            self.fields = vec![n.into()]
                        }
                    }
                }
            }
            Likes => {
                if let Ok(ids) = serde_json::from_value(v["ids"].take()) {
                    self.db.sync_likes(ids)
                }
            }
            Like(id, yes) => {
                if self.db.pending.get(&id) == Some(&yes) && v["ok"] != false {
                    self.db.pending.remove(&id);
                }
            }
            Lists => {
                if let Ok(lists) = serde_json::from_value(v["playlists"].take()) {
                    self.db.lists = lists
                }
            }
            CopySource(id) if self.copy.as_ref() == Some(&id) => {
                self.copy = None;
                let ids = self.db.merge(rows);
                if let Some(p) = self.db.lists.iter().find(|p| p.id == id) {
                    let name = browse::copy_name(&p.name, &self.db.lists);
                    self.begin_transfer(music::batch::Step::Create(name), ids)
                }
            }
            Seeded(g, _) => {
                let rows = serde_json::from_value(v["tracks"].take()).unwrap_or_default();
                self.complete_mix(g, rows);
            }
            LoadList(id) | Playlist(id) => {
                self.db.playlist_snapshot(
                    &id,
                    rows,
                    v["playlist_order_version"].as_u64().unwrap_or_default(),
                );
                if self
                    .db
                    .session
                    .browse
                    .task
                    .as_ref()
                    .is_some_and(|(key, _)| key == &id)
                {
                    if let Some((id, t)) = self.db.session.browse.task.take() {
                        self.run_list_action(id, t)
                    }
                }
            }
            Create | Rename(_) | DeleteList(_) => {
                if matches!(self.page, Page::Editor(..)) {
                    self.act(Action::Back)
                }
                self.get(Lists)
            }
            Edit(id) => self.get(Playlist(id)),
            Search(q) if q == self.query => {
                self.db.merge(rows);
                self.rank()
            }
            Wave(settings) if settings == self.db.wave_settings => {
                let mut ids =
                    self.db
                        .profile
                        .arrange(&rows, self.db.queue.current().unwrap_or(""), now());
                self.db.merge(rows);
                if self.db.settings.clean {
                    ids.retain(|id| {
                        self.db
                            .tracks
                            .get(id)
                            .is_some_and(|t| t.explicit != Some(true))
                    })
                }
                if ids.is_empty() {
                    self.notice = "Подборка пока пуста".into()
                } else {
                    self.db.queue.start(&ids, 0, true);
                    self.start()
                }
            }
            Refill(g, _) => {
                self.refill.receive(&mut self.db, g, rows, now());
            }
            Lyrics(id) => {
                if let Ok(l) = serde_json::from_value(v) {
                    self.db.lyrics.insert(id, l);
                }
            }
            Download(id) => {
                if let Some(len) = v["bytes"].as_u64() {
                    self.db.downloaded(id, len)
                }
            }
            Quality => {
                self.db.session.quality_available =
                    v["available"] == true || v["options"].is_array()
            }
            _ => (),
        }
        self.save |= persistent;
        if home_data {
            self.db
                .refresh_home(self.online || self.db.session.home.awaiting_catalog, now())
        }
    }
}

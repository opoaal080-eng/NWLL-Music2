use super::*;
use music::{
    support::{Command as HelpCmd, Task},
    ui::{Action::*, Page::*, Setting::*},
};
impl App {
    pub fn input(&self, n: usize) -> String {
        self.fields.get(n).cloned().unwrap_or_default()
    }
    fn navigate(&mut self, mut to: Page) {
        if matches!(to, Search | Home)
            && (self.page == Library || self.history.first().is_some_and(|p| p.0 == Library))
        {
            self.library_tab = Some((self.page.clone(), self.scroll, self.history.clone()));
        }
        let mut offset = 0.;
        if matches!(to, Home | Search | Library) {
            self.history.clear();
            if to == Library && matches!(self.page, Home | Search) {
                if let Some((p, y, h)) = self.library_tab.take() {
                    to = p;
                    offset = y;
                    self.history = h
                }
            }
        } else if self.page != to && self.page != Services {
            if self.history.len() > 32 {
                self.history.remove(0);
            }
            self.history.push((self.page.clone(), self.scroll));
        }
        self.page = to.clone();
        self.scroll = offset;
        self.fields.clear();
        self.db.session.browse.query = None;
        match to {
            Home => self.db.refresh_home(self.online, now()),
            List(id) => self.get(Job::Playlist(id)),
            Daily => self.get(Job::Daily),
            Smart => self.get(Job::Smart),
            Rule(id) => self.get(Job::SmartTracks(id)),
            Lyrics(id) => self.get(Job::Lyrics(id)),
            Artist(name) => {
                self.artist = self
                    .db
                    .tracks
                    .values()
                    .filter(|t| t.artist.eq_ignore_ascii_case(&name))
                    .map(|t| t.id.clone())
                    .collect();
                self.get(Job::Artist(name))
            }
            Devices => self.access(),
            Account => self.get(Job::Profile),
            Sound(id) => {
                self.db.session.editor = music::personal::Editor::new(
                    self.observed_duration(),
                    self.db.sound.get(&id).copied().unwrap_or_default(),
                )
            }
            Identity => self.db.session.identity.clock.now = now(),
            Support => self.support(Task::Inbox(self.db.session.support.admin)),
            Ticket(id) => self.support(Task::Open(self.db.session.support.admin, id)),
            Subscription => {
                self.get(Job::Premium);
                self.get(Job::Renewal)
            }
            _ => (),
        }
    }
    fn access(&mut self) {
        if let Some(g) = self.db.session.access.refresh() {
            self.get(Job::Devices(g));
            self.get(Job::Family(g))
        }
    }
    pub fn support(&mut self, task: Task) {
        if let Some((serial, body)) = self.db.session.support.begin(&task) {
            self.send(Job::Support(serial, task), body)
        }
    }
    pub fn start(&mut self) {
        if let Some(id) = self.db.queue.current().map(String::from) {
            if self.preview {
                self.playing = true;
                return;
            }
            self.gen = self.gen.wrapping_add(1);
            self.duration = 0.;
            self.playing = false;
            self.loading = true;
            self.pending.push(Effect::Play);
            if !self.db.lyrics.contains_key(&id) && self.online {
                self.get(Job::Lyrics(id.clone()))
            }
            self.db.history.retain(|v| v != &id);
            self.db.history.insert(0, id);
            self.db.history.truncate(1000);
            if self.online {
                if let Some((g, q)) = self.refill.request(&self.db, now()) {
                    self.get(Job::Refill(g, q))
                }
            }
        }
    }
    pub fn step(&mut self, auto: bool) {
        if self.db.queue.advance(auto, random()) {
            self.start()
        } else {
            self.playing = false;
            self.pending.push(Effect::Pause);
            self.live.changed()
        }
    }
    pub fn rank(&mut self) {
        self.results = if music::search::blank(&self.query) {
            vec![]
        } else {
            let q = music::search::Query::new(&self.query);
            let mut ids: Vec<_> = self
                .db
                .tracks
                .values()
                .filter(|t| !self.db.settings.clean || t.explicit != Some(true))
                .collect();
            ids.sort_by_key(|t| &t.id);
            q.ordered(
                ids.into_iter(),
                &self.db.likes.iter().cloned().collect(),
                &HashMap::new(),
                200,
            )
        }
    }
    pub fn act(&mut self, action: Action) {
        self.notice.clear();
        let input = self.input(0);
        let name = input.trim();
        match action {
            Go(p) => self.navigate(p),
            Back | CloseSettings => {
                if let Some((p, y)) = self.history.pop() {
                    self.page = p;
                    self.scroll = y
                } else if self.signed() {
                    self.page = Home;
                    self.scroll = 0.
                }
                self.fields.clear();
                self.db.session.browse.query = None;
            }
            Login(reg) => {
                let password = self.input(1);
                if name.is_empty() || password.is_empty() {
                    self.notice = "Введите почту и пароль".into();
                    return;
                }
                self.busy = true;
                self.fields.clear();
                self.send(
                    Job::Auth(reg),
                    json!({"email":name,"password":password,"supports_email_codes":true}),
                )
            }
            Code(resend) => {
                if let Some((id, reg)) = self.challenge.clone() {
                    self.busy = true;
                    self.send(
                        Job::Auth(reg),
                        if resend {
                            json!({"challenge_id":id,"resend":true})
                        } else {
                            json!({"challenge_id":id,"code":name})
                        },
                    )
                }
            }
            Cancel => {
                self.fields.clear();
                self.challenge = None
            }
            Logout => self.get(Job::Logout),
            Refresh => self.get(Job::Me),
            Find | Suggestion(_) => {
                self.query = if let Suggestion(q) = action {
                    q
                } else {
                    name.to_string()
                };
                self.fields = vec![self.query.clone()];
                self.rank();
                self.scroll = 0.;
                if !music::search::blank(&self.query) {
                    self.db.browse.remember(&self.query);
                    self.get(Job::Search(self.query.clone()))
                }
            }
            ClearSearches => self.db.browse.recent.clear(),
            OpenArtist(n) => self.navigate(Artist(n)),
            Play(i) => {
                let ids = self.ids();
                if i < ids.len() {
                    if self.page == Queue {
                        self.db.queue.select(i)
                    } else {
                        let source = self.page.playback_source(&self.db).to_string();
                        self.db.queue.start_from(&ids, i, false, &source)
                    }
                    self.start()
                }
            }
            PlayShelf(m, i) => {
                self.db.queue.start_from(&m.ids, i, false, &m.name);
                self.start()
            }
            PlayOne(id) => {
                self.db.queue.start(&[id], 0, false);
                self.start()
            }
            StartWave | Rhythm(_) => {
                if self.page == Wave {
                    self.act(Back)
                }
                if self.online && !self.preview {
                    self.wave_loading = true;
                    self.get(Job::Wave(self.db.wave_settings.clone()))
                } else {
                    let ids = if self.preview {
                        &self.db.catalog
                    } else {
                        &self.db.downloads
                    };
                    if !ids.is_empty() {
                        self.db.queue.start(ids, random() % ids.len(), true);
                        self.start()
                    } else {
                        self.notice = "Нет доступных треков".into()
                    }
                }
            }
            Toggle if self.loading => {
                self.gen += 1;
                self.loading = false;
                self.pending.push(Effect::Stop)
            }
            Toggle if self.playing => {
                self.playing = false;
                self.live.changed();
                self.pending.push(Effect::Pause)
            }
            Toggle => {
                if self.db.queue.current().is_none() {
                    self.act(StartWave)
                } else if self.preview {
                    self.playing = true
                } else {
                    self.pending.push(Effect::Resume)
                }
            }
            Next => self.step(false),
            Prev => {
                self.db.queue.previous();
                self.start()
            }
            SeekTo(t) => {
                let t = t.clamp(0., self.observed_duration());
                self.db.queue.position = t;
                self.pending.push(Effect::Seek(t))
            }
            ToggleLyrics => {
                if self.page == Karaoke {
                    self.page = Full
                } else {
                    self.page = Karaoke
                }
            }
            SearchLyrics => self.query = input,
            JumpLine(n) => {
                if let Some(l) = self
                    .db
                    .queue
                    .current()
                    .and_then(|id| self.db.lyrics.get(id))
                {
                    if let Some(line) = l.timed().get(
                        (l.active(self.db.queue.position).unwrap_or(0) as isize + n).max(0)
                            as usize,
                    ) {
                        self.act(SeekTo(line.time))
                    }
                }
            }
            SetCount(n) => self.db.queue.set_count(n),
            Repeat => self.db.queue.repeat = (self.db.queue.repeat + 1) % 3,
            Shuffle => self.db.queue.cycle_shuffle(),
            ShuffleAll | ShuffleCollection => {
                let ids = self.ids();
                if !ids.is_empty() {
                    let src = self.page.playback_source(&self.db).to_owned();
                    self.db
                        .queue
                        .start_from(&ids, random() % ids.len(), false, &src);
                    self.db.queue.shuffle = true;
                    self.start()
                }
            }
            Insert(id, next) => {
                self.db.queue.insert(&id, next);
            }
            Remove(i, id) => {
                if self.db.queue.ids.get(i) == Some(&id) {
                    self.db.queue.remove(i)
                }
            }
            MoveNext(i, id) => {
                self.db.queue.promote(i, &id);
            }
            EditQueue => self.db.session.browse.actions.editing_queue ^= true,
            ConfirmQueueClear => {
                let end = self.db.queue.index + 1;
                self.db.queue.ids.truncate(end);
                self.act(Back)
            }
            Like(id) => {
                let yes = !self.db.likes.contains(&id);
                self.db.favorite(id.clone(), yes);
                if self.online && !music::offline::local(&id) {
                    self.get(Job::Like(id.clone(), yes));
                    if yes && self.db.settings.auto_download {
                        self.act(Download(id))
                    }
                }
            }
            Download(id) => {
                if !self.db.downloads.contains(&id) && self.downloading.insert(id.clone()) {
                    self.get(Job::Download(id))
                }
            }
            DownloadAll | DownloadSelected | RetryDownloads | RepairDownloads => {
                let mut ids = self.ids();
                if matches!(action, DownloadSelected) {
                    ids = self.db.session.browse.actions.chosen(&ids)
                }
                if matches!(action, RepairDownloads) {
                    ids = self.db.repairable()
                }
                for id in ids {
                    self.act(Download(id))
                }
            }
            Delete(id) => {
                if fs::remove_file(library::audio(&self.dir, &id)).is_ok() {
                    self.db.forget_audio(&id)
                }
            }
            FavoriteArtist(n) => {
                self.db.artists.toggle(&n);
                let batch = self.db.artists.pending.clone();
                self.send(Job::Artists(batch.clone()),json!({"changes":batch.iter().map(|(name,add)|json!({"name":name,"favorite":add})).collect::<Vec<_>>()}))
            }
            Hide(id) => {
                self.db.profile.hidden.insert(id);
                self.act(Back)
            }
            HideArtist(n) => {
                self.db
                    .profile
                    .hidden_artists
                    .insert(music::collections::key(&n));
                self.act(Back)
            }
            HomeFilterChoice(filter) => self.db.session.home_filter = filter,
            Filter(i, j) => self.db.wave_settings.choose(i, j),
            ResetWave => self.db.wave_settings = Default::default(),
            ThemeChoice(t) => self.db.theme = t,
            Quality(q) => self.db.settings.quality = q,
            SetSwipe(s) => self.db.swipe_up = s,
            Preference(key) => {
                let s = &mut self.db.settings;
                let flag = match key {
                    Depth => &mut s.depth,
                    Clean => &mut s.clean,
                    Seamless => &mut s.seamless,
                    Cards => &mut s.cards,
                    HomeLyrics => &mut s.hide_home,
                    InlineLyrics => &mut s.hide_inline,
                    Kinetic => &mut s.static_text,
                    AutoDownload => &mut s.auto_download,
                };
                *flag ^= true;
            }
            Minutes(n) => self.db.session.timer_minutes = Some(n),
            Sleep(n) => {
                self.sleep = if n == 0 { 0 } else { now() + n * 60 };
                self.act(Back)
            }
            RefreshDaily => self.get(Job::Daily),
            SaveSelection(id) => {
                let saved = self
                    .db
                    .daily
                    .playlists
                    .iter()
                    .find(|p| p.id == id)
                    .and_then(|p| p.saved_playlist_id.clone());
                self.get(Job::SaveDaily(id, saved))
            }
            Period(d) => self.db.session.browse.days = d,
            LocalSearch => {
                self.db.session.browse.query = if self.db.session.browse.query.is_some() {
                    None
                } else {
                    Some(String::new())
                }
            }
            ApplySearch => self.db.session.browse.query = Some(input),
            SortMenu => self.pending.push(Effect::Sort),
            Sort(o) => match self.page {
                Likes => self.db.browse.likes_order = o,
                Downloads => self.db.browse.offline_order = o,
                _ => self.db.browse.playlist_order = o,
            },
            Pin(id) => self.db.browse.toggle_pin(id),
            NewList if (1..=80).contains(&name.chars().count()) => {
                let job = if let Editor(Some(id), false) = &self.page {
                    Job::Rename(id.clone())
                } else {
                    Job::Create
                };
                self.send(job, json!({"name":name}))
            }
            ConfirmDelete(id) if self.page == Editor(Some(id.clone()), true) => {
                self.get(Job::DeleteList(id))
            }
            Change(list, id, add) => {
                self.send(Job::Edit(list), json!({"track":id,"add":add}));
                if matches!(self.page, Add(_)) {
                    self.act(Back)
                }
            }
            SelectTracks => self.db.session.browse.actions.selected = Some(HashSet::new()),
            ToggleTrack(id) => {
                if let Some(set) = &mut self.db.session.browse.actions.selected {
                    if !set.remove(&id) {
                        set.insert(id);
                    }
                }
            }
            ToggleVisible => {
                let ids = self.ids();
                self.db.session.browse.actions.toggle_visible(&ids)
            }
            PlaySelected(shuffle) => {
                let ids = self.db.session.browse.actions.chosen(&self.ids());
                if !ids.is_empty() {
                    self.db.queue.start(&ids, 0, false);
                    self.db.queue.shuffle = shuffle;
                    self.start()
                }
            }
            Share(id) => self.pending.push(Effect::Share(format!(
                "{ORIGIN}/track/{}",
                music::api::encode(&id)
            ))),
            ShareCollection => {
                if let Some(s) = music::batch::text_export(&self.db, None, &self.ids()) {
                    self.pending.push(Effect::Share(s))
                }
            }
            QueueMenu | SelectedMenu | TrackOptions | CollectionMenu(_) => {
                self.pending.push(Effect::Options)
            }
            SaveNickname if music::preferences::nickname_changed(&self.db.nickname, name) => {
                self.send(Job::Nickname, json!({"nickname":name}))
            }
            RefreshAccess => self.access(),
            AccessChange(c) => {
                if c.confirmation().is_some() && self.page != ConfirmAccess(c.clone()) {
                    self.navigate(ConfirmAccess(c))
                } else if let Some(g) = self.db.session.access.begin(&c) {
                    self.send(Job::Manage(g, c), json!({}))
                }
            }
            ShareInvitation => {
                if let Some(link) = self.db.session.access.invitation() {
                    self.pending.push(Effect::Share(link.to_owned()))
                }
            }
            PremiumRefresh => self.get(Job::Premium),
            SmartKind => self.db.session.smart_kind = (self.db.session.smart_kind + 1) % 3,
            CreateRule => {
                let kind =
                    ["favorites", "recently_added", "long_unheard"][self.db.session.smart_kind % 3];
                self.send(
                    Job::CreateSmart,
                    json!({"name":name,"kind":kind,"days":14,"track_limit":50}),
                )
            }
            IdentitySource(account) => {
                self.db.session.identity.account = account;
                if account {
                    self.get(Job::Statistics)
                }
            }
            IdentityPeriod(n) => self.db.session.identity.window = n,
            StoryPeriod(n) => self.db.session.identity.story_period = n,
            StoryPage(n) => self.page = Stories(n),
            SelectCards(n) => self.db.session.identity.selected ^= n,
            SoundPreset(n) => self.db.session.editor.profile.preset(n),
            SoundEnabled => self.db.session.editor.profile.enabled ^= true,
            Neutral => self.db.session.editor.profile = Default::default(),
            ResetSound | SaveSound => {
                if let Sound(id) = &self.page {
                    if matches!(action, ResetSound) {
                        self.db.sound.remove(id);
                    } else {
                        self.db
                            .sound
                            .insert(id.clone(), self.db.session.editor.profile);
                    }
                    self.pending.push(Effect::Sound);
                    self.act(Back)
                }
            }
            ClipFromNow => self.db.session.editor.at(self.db.queue.position),
            LoopClip => self.db.session.editor.looping ^= true,
            SaveClip => {
                if let Sound(id) = &self.page {
                    self.db.session.editor.name = input;
                    if let Some(c) = self.db.session.editor.clip() {
                        self.db.clips.entry(id.clone()).or_default().push(c)
                    }
                }
            }
            Mark(id) => self
                .db
                .moments
                .entry(id)
                .or_default()
                .push((self.db.queue.position * 1000.) as u64),
            RemoveMoment(id, t) => self.db.moments.entry(id).or_default().retain(|v| *v != t),
            PlayMoment(id, t) => {
                if self.db.queue.current() != Some(&id) {
                    self.act(PlayOne(id))
                }
                self.act(SeekTo(t as f64 / 1000.))
            }
            Help(cmd) => {
                let admin = self.db.session.support.admin;
                match cmd {
                    HelpCmd::Refresh => self.support(Task::Inbox(admin)),
                    HelpCmd::Switch(b) => {
                        self.db.session.support.reset(b);
                        self.support(Task::Inbox(b))
                    }
                    HelpCmd::Create => self.support(Task::Create),
                    HelpCmd::Reply(id) => self.support(Task::Reply(admin, id)),
                    HelpCmd::Status(id, i) => self.support(Task::Status(id, i)),
                    HelpCmd::Close => self.act(Back),
                    _ => self.unavailable(),
                }
            }
            _ => self.unavailable(),
        }
        self.save = true
    }
    fn unavailable(&mut self) {
        self.pending
            .push(Effect::Alert("Функция пока недоступна на Android".into()))
    }
}

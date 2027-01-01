use super::*;
use music::{
    support::{Command as HelpCmd, Task},
    ui::{Action::*, Page::*, Setting::*},
};
impl App {
    pub fn swipe_action(&self) -> Option<Action> {
        self.db.swipe_up.action(self.db.queue.current()?)
    }

    pub fn input(&self, n: usize) -> String {
        self.fields.get(n).cloned().unwrap_or_default()
    }
    fn navigate(&mut self, mut to: Page) {
        if to == Services {
            self.services = Some(services::Sheet::new(
                self.page.clone(),
                std::time::Instant::now(),
            ));
            return;
        }
        self.services = None;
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
        } else if self.page != to {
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
            Home => self
                .db
                .refresh_home(self.online || self.db.session.home.awaiting_catalog, now()),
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
            Account if self.signed() => {
                self.db.session.services.nickname_draft = None;
                self.get(Job::Profile);
                self.get(Job::Premium);
                self.get(Job::Access)
            }
            SaveQueue | ClearQueue => {
                self.db.session.browse.actions.queue_snapshot =
                    self.db.queue.from_current().to_vec()
            }
            TransferList => self.db.session.services.imported = self.db.transfer.ids(),
            Sound(id) | Moments(id) => {
                self.db.session.editor = music::personal::Editor::new(
                    if self.db.queue.current() == Some(&id) {
                        self.observed_duration()
                    } else {
                        self.db
                            .tracks
                            .get(&id)
                            .and_then(|t| t.duration)
                            .unwrap_or_default()
                    },
                    self.db.sound.get(&id).copied().unwrap_or_default(),
                )
            }
            Identity => {
                self.checkpoint_listen(false);
                self.db.session.identity.account = false;
                let t = now();
                let c = &mut self.db.session.identity.clock;
                c.now = t;
                c.thirty = t.saturating_sub(30 * 86400);
                c.annual = t.saturating_sub(365 * 86400);
                for (i, d) in c.days.iter_mut().enumerate() {
                    *d = t / 86400 * 86400 - (6 - i.min(6)) as u64 * 86400;
                }
            }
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
            if !self.db.session.access.limited {
                self.get(Job::Family(g))
            }
        }
    }
    pub fn support(&mut self, task: Task) {
        if let Some((serial, body)) = self.db.session.support.begin(&task) {
            self.send(Job::Support(serial, task), body)
        }
    }
    // Only the current track's editor overrides the saved mix during preview.
    pub fn active_sound(&self) -> music::dsp::SoundProfile {
        let Some(id) = self.db.queue.current() else {
            return Default::default();
        };
        match &self.page {
            Sound(editing) if editing == id => self.db.session.editor.profile,
            _ => self.db.sound.get(id).copied().unwrap_or_default(),
        }
    }
    pub fn room_mix(&self) -> music::dsp::RoomMix {
        self.active_sound().room_mix()
    }
    pub fn editing_current_sound(&self) -> bool {
        matches!(&self.page, Sound(id) if self.db.queue.current() == Some(id.as_str()))
    }
    fn refresh_sound(&mut self) {
        if !self.pending.iter().any(|fx| matches!(fx, Effect::Sound)) {
            self.pending.push(Effect::Sound);
        }
    }
    pub fn adjust_parameter(&mut self, key: music::personal::Parameter, fraction: f64, released: bool) {
        let ed = &mut self.db.session.editor;
        let (min, max, _) = ed.range(key);
        ed.change(key, min + (max - min) * fraction.clamp(0., 1.));
        // Room depth already follows the drag. Avoid rebuilding Android's
        // playback parameters for every motion event on slower devices.
        if released && self.editing_current_sound() {
            self.refresh_sound();
        }
    }
    // Scale from the profile volume, not the last rendered volume.
    // Preview, crossfade and normal playback must see the same headroom.
    pub fn track_volume(&self) -> f32 {
        let profile = self.active_sound();
        let s = music::preferences::combined(profile, &self.db.settings);
        let mut db = profile.room_mix().preamp_db(s.bands);
        if self.db.settings.spatial_audio {
            db -= 1.5;
        }
        (s.volume * 10f64.powf(db / 20.)) as f32
    }
    fn clear_clip(&mut self) {
        self.clip = None;
        self.db.session.clip_label = None;
    }
    pub fn clip_boundary(&mut self, t: f64) -> bool {
        let Some(c) = &self.clip else { return false };
        let (end, restart) = c.boundary(self.observed_duration());
        if t < end {
            return false;
        }
        let at = restart.unwrap_or(c.clip.start);
        self.db.queue.position = at;
        if restart.is_none() {
            self.playing = false;
            self.live.changed();
            self.pending.push(Effect::Pause)
        }
        self.pending.push(Effect::Seek(at));
        true
    }
    fn segment(&mut self, id: String, at: f64, clip: Option<music::personal::ActiveClip>) {
        self.act(Back);
        if self.db.queue.current() != Some(&id) {
            self.db.queue.start(&[id.clone()], 0, false)
        }
        self.db.queue.position = at;
        self.start();
        if let Some(c) = clip {
            self.db.session.clip_label = Some((id, c.clip.name.clone()));
            self.clip = Some(c)
        }
    }
    pub fn start(&mut self) {
        self.start_as(true)
    }
    pub fn start_as(&mut self, autoplay: bool) {
        self.begin_track(autoplay, false)
    }
    pub(super) fn begin_track(&mut self, autoplay: bool, prepared: bool) {
        self.clear_clip();
        self.autoplay = autoplay;
        if let Some(id) = self.db.queue.current().map(String::from) {
            self.next_seed = random();
            if self.preview {
                self.playing = autoplay;
                return;
            }
            self.begin_listen(&id);
            self.gen = self.gen.wrapping_add(1);
            self.duration = 0.;
            self.playing = false;
            self.loading = !prepared;
            if !prepared {
                self.request_track(&id);
            }
            if !music::offline::local(&id) && !self.db.lyrics.contains_key(&id) && self.online {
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
        self.checkpoint_listen(!auto);
        if self.db.queue.advance(auto, self.next_seed) {
            self.start()
        } else {
            self.playing = false;
            self.pending.push(Effect::Pause);
            self.live.changed()
        }
    }
    pub fn act(&mut self, action: Action) {
        if matches!(action, Back) {
            if let Some(sheet) = self.services.as_mut() {
                sheet.close(std::time::Instant::now());
                return;
            }
        }
        if matches!(action, Login(_) | Code(_))
            && (self.busy || (self.signed() && self.connection.checking))
        {
            return;
        }
        self.notice.clear();
        // The playing flag is transient. A pause or seek only needs position.json.
        self.position_dirty |= matches!(action, Toggle | SeekTo(_));
        let refresh_preview = self.editing_current_sound()
            && matches!(&action, SoundEnabled | SoundPreset(_) | Neutral | Back | Go(_));
        let persist = !matches!(
            &action,
            Go(_)
                | Back
                | SoundEnabled | SoundPreset(_) | Neutral | SetRoom(_)
                | FlashMenu | SetFlashMode(_) | BeatFlash
                | CloseSettings
                | HomeFilterChoice(_)
                | Coach(_)
                | OpenArtist(_)
                | SortMenu
                | SelectedMenu
                | SelectTracks
                | ToggleTrack(_)
                | ToggleVisible
                | Share(_)
                | ShareCollection
                | ShareInvitation
                | RefreshAccess
                | Refresh
                | SmartKind
                | Period(_)
                | IdentityPeriod(_)
                | StoryPeriod(_)
                | StoryPage(_)
                | SelectCards(_)
                | ApplySearch
                | Help(_)
                | Minutes(_)
                | PremiumRefresh
                | PickFiles
                | PickAvatar
                | ManagePremium
                | ExportCards
                | TrackOptions
                | QueueMenu
                | CollectionMenu(_)
                | Toggle
                | SeekTo(_)
                | ToggleLyrics
                | PinWidget(_)
                | WidgetClaim
                | WidgetRefresh
                | WidgetRevoke
                | LocalSearch
        );
        if self.page == TransferList
            && matches!(action, Go(_) | Back)
            && !self.db.session.services.import.saving
        {
            if matches!(action, Back) && self.db.session.services.import.manual.is_some() {
                self.import_action(music::transfer::Command::Close);
                return;
            }
            self.stop_import();
            self.db.session.services.import.manual = None;
        }
        let input = self.input(0);
        let name = input.trim();
        if self.page == TransferList
            && self.db.session.services.import.saving
            && matches!(action, Go(_) | Back)
        {
            return;
        }
        match action {
            Coach(skip) => ui::coach::advance(&mut self.coach, skip, &self.root),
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
            Refresh => self.check_connection(),
            Find | Suggestion(_) => {
                let value = if let Suggestion(q) = action {
                    q
                } else {
                    name.to_owned()
                };
                self.fields = vec![value.clone()];
                self.update_search(value);
                if !music::search::blank(&self.query) {
                    self.db.browse.remember(&self.query);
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
            Rhythm(id) => self.seeded(id),
            StartWave => {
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
                self.checkpoint_listen(false);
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
                if self.clip.as_ref().is_some_and(|c| !c.contains(t)) {
                    self.clear_clip()
                }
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
            ConfirmQueueSave => self.confirm_queue(true),
            ConfirmQueueClear => self.confirm_queue(false),
            Duplicate(id) if self.copy.is_none() && self.online && !self.preview => {
                self.copy = Some(id.clone());
                self.get(Job::CopySource(id))
            }
            ListAction(id, task) => {
                if self.online && !self.preview {
                    self.db.session.browse.task = Some((id.clone(), task));
                    self.get(Job::LoadList(id))
                } else {
                    self.run_list_action(id, task)
                }
            }
            AddSelected(id) if self.db.lists.iter().any(|x| x.id == id) => {
                let ids = self.db.session.browse.actions.chosen(&self.ids());
                self.begin_transfer(music::batch::Step::Read(id), ids)
            }
            ShareHosted(id) => self.hosted_share(id),
            ImportList if self.page == TransferList && !self.db.session.services.import.busy => {
                self.db.transfer.name = input;
                self.pending.push(Effect::Pick(Pick::List))
            }
            PickFiles => self.pending.push(Effect::Pick(Pick::Audio)),
            PickAvatar => self.pending.push(Effect::Pick(Pick::Avatar)),
            TransferCommand(cmd) if !self.preview => self.import_action(cmd),
            Room(_) | LeaveRoom | InviteRoom | RoomCommand(_) | SendToRoom => {
                self.service_action(action)
            }
            PinWidget(quick) => self.pending.push(Effect::Widget(quick)),
            WidgetClaim | WidgetRefresh | WidgetRevoke => self.widget_action(action),
            ManagePremium => self.pending.push(Effect::Url(ORIGIN.into())),
            FindReplacement(id) => self.find_replacement(id),
            Audition(id) => self.audition(id),
            ReplacementMenu(id) => {
                let state = &self.db.session.replacement;
                let choices = self
                    .db
                    .targets(&state.original, &id, self.online && !self.preview)
                    .into_iter()
                    .map(|t| {
                        (
                            t.label(&self.db),
                            ChooseRecording(state.serial, id.clone(), t),
                        )
                    })
                    .collect::<Vec<_>>();
                if choices.is_empty() {
                    self.notice = "Нет доступных списков для замены".into()
                } else {
                    self.pending.push(Effect::Menu(choices))
                }
            }
            ChooseRecording(serial, id, t) => self.choose_recording(serial, id, t),
            ConfirmRecording => self.confirm_recording(),
            CancelRecording => self.db.session.replacement.selected = None,
            ConfirmImportRemoval(id)
                if self.page == RemoveImport(id.clone()) && music::offline::local(&id) =>
            {
                self.act(Back);
                self.act(Delete(id))
            }
            GlobalSound => {
                self.pending.push(Effect::Sound);
                self.act(Back)
            }
            SetRoom(room) => {
                self.db.session.editor.profile.select_room(room)
            }
            ExportCards => {
                let mask = self.db.session.identity.selected;
                let cards = self
                    .db
                    .stories()
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, c)| (mask & (1 << i) != 0).then_some(c))
                    .collect::<Vec<_>>();
                if !cards.is_empty() {
                    self.pending.push(Effect::Export(cards))
                }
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
                    if music::offline::local(&id) {
                        if self.db.queue.current() == Some(&id) {
                            self.gen += 1;
                            self.playing = false;
                            self.loading = false;
                            self.clear_clip();
                            self.pending.push(Effect::Stop)
                        }
                        let _ = fs::remove_file(library::cover(&self.dir, &id));
                    }
                    self.db.forget_audio(&id)
                }
            }
            FavoriteArtist(n) => {
                self.db.artists.toggle(&n);
                let batch = self.db.artists.pending.clone();
                self.send(Job::Artists(batch.clone()),json!({"changes":batch.iter().map(|(name,add)|json!({"name":name,"favorite":add})).collect::<Vec<_>>()}))
            }
            Hide(id) => {
                if !self.db.profile.hidden.remove(&id) {
                    self.db.profile.hidden.insert(id);
                }
                self.act(Back)
            }
            HideArtist(n) => {
                let key = music::collections::key(&n)
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .collect::<String>();
                if !self.db.profile.hidden_artists.remove(&key) {
                    self.db.profile.hidden_artists.insert(key);
                }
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
                    SpatialAudio => &mut s.spatial_audio,
                    Cards => &mut s.cards,
                    HomeLyrics => &mut s.hide_home,
                    InlineLyrics => &mut s.hide_inline,
                    Kinetic => &mut s.static_text,
                    LyricGlow => &mut s.lyric_glow,
                    AutoDownload => &mut s.auto_download,
                };
                *flag ^= true;
                if matches!(key, SpatialAudio) {
                    self.pending.push(Effect::Sound);
                }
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
                self.fields.clear();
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
            SelectTracks => {
                let s = &mut self.db.session.browse.actions.selected;
                *s = if s.is_some() {
                    None
                } else {
                    Some(HashSet::new())
                }
            }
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
                self.list_target = if let CollectionMenu(v) = action {
                    v
                } else {
                    None
                };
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
            PremiumRefresh => {
                self.get(Job::Premium);
                self.get(Job::Access);
                self.get(Job::Renewal)
            }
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
                if account && !self.db.session.identity.remote.pending() {
                    self.checkpoint_listen(false);
                    self.sync_listening();
                    self.db.session.identity.clock.now = now();
                    if self.online {
                        self.db.session.identity.remote = music::identity::Remote::Checking(0);
                        self.get(Job::Premium);
                        self.get(Job::Access);
                    } else {
                        self.db.session.identity.remote = music::identity::Remote::Failed;
                    }
                }
            }
            IdentityPeriod(n) => self.db.session.identity.window = n,
            StoryPeriod(n) => self.db.session.identity.story_period = n,
            StoryPage(n) => self.page = Stories(n),
            SelectCards(n) => self.db.session.identity.selected = n,
            SoundPreset(n) => self.db.session.editor.profile.preset(n),
            SoundEnabled => {
                self.db.session.editor.flash_menu = false;
                self.db.session.editor.profile.enabled ^= true;
            }
            FlashMenu => self.db.session.editor.toggle_flash_menu(),
            SetFlashMode(mode) => self.db.session.editor.choose_flash_mode(mode),
            BeatFlash => {
                self.db.session.editor.flash_menu = false;
                let profile = &mut self.db.session.editor.profile;
                profile.beat_flash ^= true;
                if profile.beat_flash { self.pending.push(Effect::LampPermission) }
            }
            Neutral => self.db.session.editor.profile.bands = [0.; 5],
            ResetSound | SaveSound => {
                if let Sound(id) = &self.page {
                    if matches!(action, ResetSound) {
                        self.db.sound.remove(id);
                    } else {
                        self.db
                            .sound
                            .insert(id.clone(), self.db.session.editor.profile);
                    }
                    self.act(Back)
                }
            }
            ClipFromNow => self.db.session.editor.at(self.db.queue.position),
            LoopClip => self.db.session.editor.looping ^= true,
            SaveClip => {
                if let Moments(id) = &self.page {
                    self.db.session.editor.name = input;
                    if let Some(c) = self.db.session.editor.clip() {
                        let clips = self.db.clips.entry(id.clone()).or_default();
                        if clips.len() >= 50 {
                            self.notice = "Уже сохранено 50 моментов".into()
                        } else {
                            clips.insert(0, c);
                            self.fields.clear();
                            self.db.session.editor.name.clear();
                            self.notice = "Момент сохранён".into()
                        }
                    }
                }
            }
            StartClip(i) => {
                if let Moments(id) = self.page.clone() {
                    if let Some(c) = self.db.clips.get(&id).and_then(|v| v.get(i)).cloned() {
                        self.segment(
                            id,
                            c.start,
                            Some(music::personal::ActiveClip {
                                clip: c,
                                looping: self.db.session.editor.looping,
                            }),
                        )
                    }
                }
            }
            DeleteClip(i) => {
                if let Moments(id) = &self.page {
                    if let Some(clips) = self.db.clips.get_mut(id).filter(|v| i < v.len()) {
                        clips.remove(i);
                    }
                }
            }
            ClearClip => self.clear_clip(),
            Mark(id) => {
                if self.db.queue.current() == Some(&id) {
                    let t = self.db.queue.position as u64;
                    let times = self.db.moments.entry(id).or_default();
                    if !times.contains(&t) {
                        times.push(t);
                        times.sort_unstable()
                    }
                }
            }
            RemoveMoment(id, t) => self.db.moments.entry(id).or_default().retain(|v| *v != t),
            PlayMoment(id, t) => self.segment(id, t as f64, None),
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
                    HelpCmd::CategoryMenu => self.pending.push(Effect::Menu(
                        music::support::CATEGORIES
                            .iter()
                            .enumerate()
                            .map(|(i, row)| (row.1.into(), Help(HelpCmd::Category(i))))
                            .collect(),
                    )),
                    HelpCmd::Category(i) => self.db.session.support.category = i,
                    HelpCmd::StatusMenu(id) => self.pending.push(Effect::Menu(
                        music::support::STATUSES
                            .iter()
                            .enumerate()
                            .map(|(i, row)| (row.1.into(), Help(HelpCmd::Status(id.clone(), i))))
                            .collect(),
                    )),
                    HelpCmd::AttachMenu(id) => self.pending.push(Effect::Menu(vec![(
                        "Прикрепить файл".into(),
                        Help(HelpCmd::Pick(id, false)),
                    )])),
                    HelpCmd::Pick(id, _) => {
                        if self.db.session.support.writable(&id) {
                            self.pending.push(Effect::Pick(Pick::Attachment))
                        }
                    }
                    HelpCmd::DiscardFile => self.db.session.support.upload = None,
                    HelpCmd::SendFile(id) => self.support(Task::Upload(id)),
                    HelpCmd::Download(id, file) => self.support(Task::Download(id, file)),
                }
            }
            // Keep this match exhaustive when new actions land in the shared UI.
            SaveNickname if name == self.db.nickname => return,
            SaveNickname => self.notice = "Имя должно содержать от 2 до 32 символов".into(),
            NewList => self.notice = "Название должно содержать от 1 до 80 символов".into(),
            Duplicate(_) => {
                self.notice = if self.copy.is_some() {
                    "Копирование уже идёт"
                } else {
                    "Для копирования нужен доступ к серверу"
                }
                .into()
            }
            AddSelected(_) => self.notice = "Плейлист больше недоступен".into(),
            // Ignore stale confirmations and commands while another import is active.
            ImportList | TransferCommand(_) | ConfirmDelete(_) | ConfirmImportRemoval(_) => return,
        }
        if refresh_preview {
            self.refresh_sound();
        }
        self.save |= persist
    }
}

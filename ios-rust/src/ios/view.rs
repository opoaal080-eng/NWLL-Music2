use super::*;
use crate::offline::local;
pub(super) use crate::ui::Action;
use Action::*;
impl App {
    pub(super) fn ids(&self) -> &[String] {
        match &self.page {
            Page::Mix(mix) => &mix.ids,
            Page::Selection(id) => self
                .db
                .daily
                .playlists
                .iter()
                .find(|p| &p.id == id)
                .map_or(&[], |p| p.ids.as_slice()),
            Page::Rule(id) => self
                .db
                .session
                .smart_tracks
                .get(id)
                .map_or(&[], Vec::as_slice),
            Page::TransferList => &self.db.session.services.imported,
            Page::Library => &self.db.likes,
            Page::Catalog => &self.db.catalog,
            Page::History => &self.db.history,
            Page::Artist(_) => &self.artist_tracks,
            Page::Likes => &self.db.likes,
            Page::Search if crate::search::blank(&self.query) => &[],
            Page::Search => &self.results,
            Page::Wave => &self.wave,
            Page::Downloads => &self.db.downloads,
            Page::Queue => &self.db.queue.ids,
            Page::List(id) => self
                .db
                .contents
                .get(id)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            _ => &[],
        }
    }
    pub(super) unsafe fn input(&self, i: usize) -> String {
        self.inputs
            .get(i)
            .map(|p| string(msg_send![*p, text]))
            .unwrap_or_default()
    }
    unsafe fn share(&mut self, id: &str) {
        if local(id) {
            let path = audio(&self.dir, id);
            if self.db.downloads.iter().any(|v| v == id) && path.is_file() {
                let url: Obj =
                    msg_send![class!(NSURL),fileURLWithPath:&*ns(&path.to_string_lossy())];
                self.share_item(url)
            } else {
                self.notice = "Файл недоступен".into()
            }
            return;
        }
        let url: Obj =
            msg_send![class!(NSURL),URLWithString:&*ns(&format!("{ORIGIN}/track/{}",encode(id)))];
        if !url.is_null() {
            self.share_item(url)
        }
    }
    pub(super) unsafe fn share_item(&self, item: Obj) {
        let items: Obj = msg_send![class!(NSArray),arrayWithObject:item];
        self.share_items(items)
    }
    pub(super) unsafe fn share_items(&self, items: Obj) {
        let vc: Obj = msg_send![&*self.window, rootViewController];
        let current: Obj = msg_send![vc, presentedViewController];
        if !current.is_null() {
            return;
        }
        let raw: Obj = msg_send![class!(UIActivityViewController), alloc];
        let sheet:Owned=Retained::from_raw(msg_send![raw,initWithActivityItems:items,applicationActivities:null_mut::<AnyObject>()]).unwrap();
        let popover: Obj = msg_send![&*sheet, popoverPresentationController];
        if !popover.is_null() {
            let _: () = msg_send![popover,setSourceView:&*self.root];
            let rect = NSRect::new(
                NSPoint::new(self.last_size.0 as f64 / 2., self.last_size.1 as f64 * 0.75),
                NSSize::new(1., 1.),
            );
            let _: () = msg_send![popover,setSourceRect:rect];
        }
        let _: () = msg_send![vc,presentViewController:&*sheet,animated:true,completion:null_mut::<AnyObject>()];
    }
    unsafe fn remember_library(&mut self) {
        let query = if self.page.collection()
            && self.db.session.browse.query.is_some()
            && !self.inputs.is_empty()
        {
            Some(self.input(0).trim().to_owned())
        } else {
            self.db.session.browse.query.clone()
        };
        if let Some(mut tab) = crate::browse::LibraryTab::capture(
            &self.page,
            self.offset,
            &self.stack,
            &self.positions,
            query,
            &self.artist_tracks,
        ) {
            // The outgoing scroll offset is normally saved later, during draw().
            if let Some((page, index, view)) = &self.visible {
                if let Some(y) = tab.positions.get_mut(&(page.clone(), *index)) {
                    let p: NSPoint = msg_send![*view, contentOffset];
                    *y = p.y.max(0.);
                }
            }
            self.db.session.browse.library_tab = Some(tab);
        }
    }

    unsafe fn find(&mut self, query: String) {
        self.visible = None;
        if query != self.query {
            self.lookup(query)
        }
    }
    pub(super) unsafe fn lookup(&mut self, query: String) {
        self.rank_request = None;
        self.results.clear();
        self.query = query;
        self.offset = 0;
        self.positions.retain(|(page, _), _| *page != Page::Search);
        self.generation += 1;
        self.fast.clear();
        self.delayed
            .retain(|(_, req, _)| !matches!(req.job, Job::Provider { .. }));
        self.plan = crate::search::Plan::new(&self.query);
        if crate::search::blank(&self.query) {
            return;
        }
        self.search(&[]);
        if self.connected && self.query.chars().count() >= 2 {
            self.get(Job::Search(self.query.clone()));
            self.poll_provider()
        }
    }
    pub(super) unsafe fn sync_artists(&mut self) {
        if !self.connected || self.db.session.syncing_artists {
            return;
        }
        self.db.session.syncing_artists = true;
        let batch: Vec<_> = self.db.artists.pending.iter().take(500).cloned().collect();
        let changes: Vec<_> = batch
            .iter()
            .map(|(name, add)| json!({"name":name,"favorite":add}))
            .collect();
        self.send(
            Job::Artists(batch),
            json!({"account_id":self.account,"changes":changes}),
        )
    }
    pub(super) unsafe fn act(&mut self, action: Action) {
        self.notice.clear();
        // Page history, sheet state and scroll offsets are session-only.
        let navigation = matches!(action, Go(_) | Back | HomeFilterChoice(_));
        let actions = &mut self.db.session.browse.actions;
        if let Some(t) = &actions.transfer {
            if matches!(&action,Change(list,..)|ConfirmDelete(list) if t.step.dest()==Some(list.as_str()))
                || matches!(action, ConfirmRecording)
            {
                self.notice = "Дождись завершения добавления треков".into();
                return;
            }
        }
        if matches!(
            action,
            Back | Go(_) | ShareCollection | ListAction(_, crate::browse::ListTask::Share)
        ) {
            actions.share = None;
        }
        let close_manual =
            matches!(action, Back) && self.db.session.services.import.manual.is_some();
        if matches!(action, Back | Go(_))
            && !close_manual
            && self.page == Page::TransferList
            && !self.db.session.services.import.saving
        {
            self.stop_import();
            self.db.session.services.import.manual = None;
        }
        let actions = &mut self.db.session.browse.actions;
        if matches!(action, Back | Go(_)) {
            actions.selected = None;
            actions.report = None;
            if self.page == Page::Queue {
                actions.editing_queue = false
            }
            if matches!(self.page, Page::SaveQueue | Page::ClearQueue) {
                actions.queue_snapshot.clear()
            }
        }
        if let Some(c) = &self.db.session.replacement.pending {
            use crate::replacement::Target;
            if match (&action, &c.target) {
                (Like(id), Target::Likes) => id == &c.old || id == &c.new,
                (Change(list, ..) | ConfirmDelete(list), Target::List(id)) => list == id,
                _ => false,
            } {
                self.notice = "Дождись завершения замены".into();
                return;
            }
        }
        self.db.session.browse.task = None;
        if matches!(
            action,
            Toggle
                | PlayShelf(..)
                | Play(_)
                | Prev
                | Next
                | PlayOne(_)
                | PlaySelected(_)
                | ShuffleAll
                | ShuffleCollection
        ) {
            self.autoplay_wave = false;
            self.db.session.browse.rhythm = None;
        }
        match action {
            Coach(skip) => {
                if let Some(root) = self.dir.parent() {
                    crate::ui::coach::advance(&mut self.coach, skip, root);
                }
            }
            Help(c) => self.help_action(c),
            RefreshAccess => {
                if self.page == Page::Devices && !self.db.session.access.busy() && !self.busy {
                    self.db.session.access.dismiss();
                    if self.connected || self.db.session.access.limited {
                        self.refresh_access()
                    } else {
                        self.act(Refresh)
                    }
                }
            }
            AccessChange(change) => self.access_action(change),
            ShareInvitation => self.share_invite(),
            IdentitySource(account) => {
                use crate::identity::Remote;
                if account {
                    self.checkpoint_listen(false);
                    self.sync_listening();
                }
                let state = &mut self.db.session.identity;
                state.account = account;
                if account && !state.remote.pending() {
                    if self.connected {
                        state.remote = Remote::Checking(0);
                        self.get(Job::Premium);
                        self.get(Job::Access)
                    } else {
                        state.remote = Remote::Failed
                    }
                }
                self.reset_collection();
            }
            IdentityPeriod(i) => {
                self.db.session.identity.window = i.min(2);
                self.reset_collection()
            }
            StoryPeriod(i) => {
                self.db.session.identity.story_period = i.min(2);
                self.page = Page::Stories(0);
                self.reset_collection();
            }
            StoryPage(i) => self.page = Page::Stories(i.min(3)),
            SelectCards(mask) => self.db.session.identity.selected = mask & 15,
            ExportCards => self.export_cards(),
            Quality(i) => {
                self.db.settings.quality = i;
                self.notice = if self.db.session.quality_available {
                    "Для следующих треков SoundCloud"
                } else {
                    "Сервер поддерживает только авто"
                }
                .into()
            }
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
            PlayMoment(id, t) => {
                self.act(Back);
                self.play_segment(&id, t as f64, None);
            }
            RemoveMoment(id, t) => {
                if let Some(times) = self.db.moments.get_mut(&id) {
                    times.retain(|v| *v != t)
                }
            }
            CloseSettings => {
                while self.page.settings() {
                    self.act(Back);
                }
            }
            PickAvatar => {
                if self.connected {
                    self.pick_avatar()
                } else {
                    self.notice = "Для смены аватара нужна сеть".into()
                }
            }
            SaveNickname => {
                let name = self.input(0).trim().to_owned();
                if !self.connected {
                    self.notice = "Нужно подключение к сети".into()
                } else if name == self.db.nickname {
                    return;
                } else if !crate::preferences::nickname_changed(&self.db.nickname, &name) {
                    self.notice = "Ник должен содержать от 2 до 32 символов".into()
                } else {
                    self.send(Job::Nickname, json!({"nickname":name}));
                    self.notice = "Сохраняем…".into()
                }
            }
            FavoriteArtist(name) => {
                if self.db.artists.toggle(&name) {
                    self.sync_artists()
                } else {
                    self.notice = "Не удалось добавить исполнителя".into()
                }
            }
            RefreshDaily => {
                if !self.connected {
                    self.notice = "Подключись к сети для обновления".into()
                } else if !self.db.session.loading_daily
                    && self.db.session.changing_daily.is_empty()
                {
                    self.db.session.loading_daily = true;
                    self.get(Job::Daily)
                }
            }
            SaveSelection(id) => {
                if !self.connected {
                    self.notice = "Для сохранения нужна сеть".into();
                    return;
                }
                let Some(p) = self.db.daily.playlists.iter().find(|p| p.id == id) else {
                    return;
                };
                if self.db.session.loading_daily {
                    return;
                }
                let saved = if p.saved {
                    let Some(saved) = p.saved_playlist_id.as_ref().filter(|v| !v.is_empty()) else {
                        self.notice = "Обнови подборки, чтобы найти сохранённую копию".into();
                        return;
                    };
                    Some(saved.clone())
                } else {
                    None
                };
                if self.db.session.changing_daily.insert(id.clone()) {
                    let body = if saved.is_none() {
                        json!({"track_ids":p.ids})
                    } else {
                        json!({})
                    };
                    self.send(Job::SaveDaily(id, saved), body)
                }
            }
            SmartKind => self.db.session.smart_kind = (self.db.session.smart_kind + 1) % 3,
            CreateRule => {
                let name = self.input(0).trim().chars().take(60).collect::<String>();
                if !name.is_empty() {
                    let kind = ["favorites", "recently_added", "long_unheard"]
                        [self.db.session.smart_kind % 3];
                    self.send(
                        Job::CreateSmart,
                        json!({"name":name,"kind":kind,"days":14,"track_limit":50}),
                    )
                }
            }
            Preference(setting) => {
                use crate::ui::Setting::*;
                let s = &mut self.db.settings;
                match setting {
                    Clean => s.clean ^= true,
                    Depth => s.depth ^= true,
                    Seamless => s.seamless ^= true,
                    SpatialAudio => {
                        s.spatial_audio ^= true;
                        self.update_spatial();
                    }
                    Cards => s.cards = !s.cards,
                    HomeLyrics => s.hide_home = !s.hide_home,
                    InlineLyrics => s.hide_inline = !s.hide_inline,
                    Kinetic => s.static_text = !s.static_text,
                    LyricGlow => s.lyric_glow ^= true,
                    AutoDownload => s.auto_download = !s.auto_download,
                }
            }
            ImportList => {
                self.db.transfer.name = self.input(0);
                self.pick_files()
            }
            GlobalSound => {
                self.configure_sound();
                self.act(Back)
            }
            InviteRoom | RoomCommand(_) | ManagePremium | WidgetClaim | WidgetRevoke
            | WidgetRefresh | PremiumRefresh | Room(_) | SendToRoom | LeaveRoom => {
                self.service_action(action)
            }
            TransferCommand(cmd) => self.import_action(cmd),
            HideArtist(name) => {
                let key = crate::library::normalized(&name);
                if !self.db.profile.hidden_artists.insert(key.clone()) {
                    self.db.profile.hidden_artists.remove(&key);
                } else {
                    self.wave.retain(|id| {
                        self.db
                            .tracks
                            .get(id)
                            .is_none_or(|t| crate::library::normalized(&t.artist) != key)
                    })
                }
            }
            FindReplacement(id) => self.find_replacement(id),
            Audition(id) => self.audition(id),
            ReplacementMenu(_) => return,
            ChooseRecording(serial, id, target) => self.choose_recording(serial, id, target),
            ConfirmRecording => self.confirm_recording(),
            CancelRecording => {
                self.db.session.replacement.selected = None;
                self.reset_collection()
            }
            SetSwipe(choice) => {
                self.db.swipe_up = choice;
                if self.page == Page::Swipes {
                    self.act(Back)
                }
            }
            Share(id) => self.share(&id),
            ThemeChoice(choice) => self.db.theme = choice,
            Back if self.page == Page::TransferList
                && self.db.session.services.import.manual.is_some() =>
            {
                if !self.db.session.services.import.saving {
                    self.stop_import();
                    self.import_action(crate::transfer::Command::Close);
                }
            }
            Back => {
                if self.db.session.support.writing()
                    && matches!(self.page, Page::Compose | Page::Ticket(_))
                {
                    return;
                }
                if self.page == Page::Account {
                    self.db.session.services.nickname_draft = None;
                } else if self.page == Page::Widgets {
                    self.db.session.services.widget_draft.clear();
                }
                self.capture_help();
                if matches!(self.page, Page::Support | Page::Ticket(_)) {
                    self.support_file = None;
                    self.photo_picker = None;
                }
                if self.page == Page::Support {
                    self.db.session.support.reset(false)
                }
                if matches!(self.page, Page::Ticket(_) | Page::Compose) {
                    self.help_inbox();
                }
                if self.page == Page::Devices {
                    self.db.session.access.dismiss();
                }
                if matches!(self.page, Page::Replacement(_)) {
                    let s = &mut self.db.session.replacement;
                    s.worker = None;
                    s.searching = false;
                    s.scanning.clear();
                }
                let (page, offset) = self.stack.pop().unwrap_or((Page::Home, 0));
                self.page = page;
                self.offset = offset;
            }
            PlayOne(id) => {
                self.report(true);
                let source = if matches!(self.page, Page::Track(_)) {
                    self.stack
                        .last()
                        .map_or("", |(page, _)| page.playback_source(&self.db))
                } else {
                    ""
                }
                .to_owned();
                self.db.queue.start_from(&[id], 0, false, &source);
                self.start();
                self.act(Go(Page::Full));
            }
            OpenArtist(name) => {
                let mut seen = HashSet::new();
                self.artist_tracks = self
                    .db
                    .catalog
                    .iter()
                    .chain(&self.db.likes)
                    .chain(&self.results)
                    .chain(&self.db.downloads)
                    .chain(&self.db.queue.ids)
                    .filter(|id| {
                        self.db.tracks.get(*id).is_some_and(|t| {
                            crate::collections::performers(&t.artist).iter().any(|a| {
                                crate::collections::key(a) == crate::collections::key(&name)
                            })
                        }) && seen.insert(*id)
                    })
                    .cloned()
                    .collect();
                self.act(Go(Page::Artist(name)));
            }
            StartWave => {
                self.db.session.browse.rhythm = None;
                if self.connected {
                    if !self.wave_loading {
                        self.wave_loading = true;
                        self.autoplay_wave = true;
                        self.get(Job::Wave(self.db.wave_settings.clone()))
                    }
                } else if !self.db.downloads.is_empty() {
                    self.report(true);
                    self.db.queue.start(&self.db.downloads, 0, true);
                    self.start()
                } else {
                    self.notice = "Подключись к сети или скачай треки".into()
                }
            }
            Sleep(minutes) => {
                self.sleep_until =
                    (minutes > 0).then(|| Instant::now() + Duration::from_secs(minutes * 60))
            }
            FlashMenu => self.db.session.editor.toggle_flash_menu(),
            SetFlashMode(mode) => self.db.session.editor.choose_flash_mode(mode),
            BeatFlash => {
                self.db.session.editor.flash_menu = false;
                self.db.session.editor.profile.beat_flash ^= true;
            }
            SoundEnabled => {
                self.db.session.editor.flash_menu = false;
                let s = &mut self.db.session.editor.profile;
                s.enabled = !s.enabled;
                self.preview_room()
            }
            SoundPreset(i) => self.db.session.editor.profile.preset(i),
            SetRoom(room) => {
                self.db.session.editor.profile.select_room(room);
                self.preview_room();
            }
            Neutral => self.db.session.editor.profile.bands = [0.; 5],
            SaveSound | ResetSound => {
                self.player.room_preview = None;
                let Page::Sound(id) = self.page.clone() else {
                    return;
                };
                if matches!(action, ResetSound) {
                    self.db.sound.remove(&id);
                    self.db.session.editor.flash_menu = false;
                    self.db.session.editor.profile = Default::default();
                } else {
                    self.db
                        .sound
                        .insert(id.clone(), self.db.session.editor.profile.safe());
                    self.act(Back);
                }
                if self.db.queue.current() == Some(&id) {
                    self.configure_sound()
                }
            }
            SaveClip => {
                let Page::Moments(id) = &self.page else {
                    return;
                };
                if let Some(c) = self.db.session.editor.clip() {
                    let clips = self.db.clips.entry(id.clone()).or_default();
                    if clips.len() >= 50 {
                        self.notice = "Уже 50 моментов. Удали один, чтобы добавить новый".into()
                    } else {
                        clips.insert(0, c);
                        self.db.session.editor.name.clear();
                        self.notice = "Момент сохранён".into();
                    }
                }
            }
            DeleteClip(i) => {
                if let Page::Moments(id) = &self.page {
                    if let Some(clips) = self.db.clips.get_mut(id).filter(|v| i < v.len()) {
                        clips.remove(i);
                    }
                }
            }
            ClipFromNow => self
                .db
                .session
                .editor
                .at(self.player.time().unwrap_or(self.db.queue.position)),
            LoopClip => self.db.session.editor.looping ^= true,
            StartClip(i) => {
                let Page::Moments(id) = self.page.clone() else {
                    return;
                };
                if let Some(c) = self.db.clips.get(&id).and_then(|v| v.get(i)).cloned() {
                    self.act(Back);
                    self.play_segment(
                        &id,
                        c.start,
                        Some(crate::personal::ActiveClip {
                            clip: c,
                            looping: self.db.session.editor.looping,
                        }),
                    );
                }
            }
            ClearClip => self.clear_clip(),
            Minutes(n) => self.db.session.timer_minutes = Some(n.clamp(1, 180)),
            ResetWave => {
                self.autoplay_wave = false;
                self.db.wave_settings = Default::default();
            }
            Filter(i, j) => {
                self.autoplay_wave = false;
                self.db.wave_settings.choose(i, j)
            }
            ToggleLyrics => {
                if self.page == Page::Karaoke {
                    self.page = Page::Full
                } else {
                    self.page = Page::Karaoke;
                    if let Some(id) = self.db.queue.current() {
                        if self.connected
                            && !local(id)
                            && self
                                .db
                                .lyrics
                                .get(id)
                                .is_none_or(|l| l.timed().iter().all(|l| l.words.is_empty()))
                        {
                            self.get(Job::Lyrics(id.into()))
                        }
                    }
                }
            }
            JumpLine(rel) => {
                if let Some(l) = self
                    .db
                    .queue
                    .current()
                    .and_then(|id| self.db.lyrics.get(id))
                {
                    let base = self.displayed_line().unwrap_or(-1);
                    if let Some(line) = l.timed().get((base + rel) as usize) {
                        self.seek(line.time - self.db.queue.position);
                    }
                }
            }
            SearchLyrics => {
                self.lyric_query = self.input(0).trim().to_owned();
                self.visible = None;
                self.positions.retain(|(p, _), _| p != &self.page);
            }
            SetCount(n) => {
                if let Page::RepeatCount(id) = &self.page {
                    if Some(id.as_str()) == self.db.queue.current() {
                        self.db.queue.set_count(n)
                    }
                    self.act(Back);
                }
            }
            CheckUpdate => self.fetch_update(false),
            InstallLocal | RenewLocal | SetupLocal => self.local_update(action),
            DownloadUpdate => self.fetch_update(true),
            ShareUpdate => {
                if let crate::updates::State::Ready(_, file) = &self.db.session.update {
                    let url: Obj = msg_send![class!(NSURL),fileURLWithPath:&*ns(&file.0.to_string_lossy())];
                    self.share_item(url);
                }
            }
            Go(mut page) => {
                if page == Page::Updates {
                    self.db.session.signature_expiry = self.signature_expiry();
                    if !matches!(self.db.session.update, crate::updates::State::Ready(..)) {
                        self.fetch_update(false);
                    }
                }
                if page == Page::Home && self.page == Page::Home {
                    self.visible = None;
                    self.positions.remove(&(Page::Home, 0));
                }
                if matches!(page, Page::Home | Page::Search) {
                    self.remember_library();
                }
                let restore = if page == Page::Library {
                    self.db.session.browse.library_tab.take()
                } else {
                    None
                };
                if self.page == Page::Support {
                    if page == Page::Compose && self.db.session.support.admin {
                        return;
                    }
                    if matches!(page, Page::Ticket(_) | Page::Compose) {
                        self.db.session.support.clear_ticket();
                        self.positions.retain(|(p, _), _| p != &page);
                    }
                }
                if matches!(page, Page::SaveQueue | Page::ClearQueue) {
                    if self.page != Page::Queue {
                        return;
                    }
                    self.db.session.browse.actions.queue_snapshot =
                        self.db.queue.from_current().to_vec();
                    self.positions.retain(|(p, _), _| p != &page);
                }
                if let Page::Sound(id) | Page::Moments(id) = &page {
                    let duration = if self.db.queue.current() == Some(id) {
                        self.duration()
                    } else {
                        self.db
                            .tracks
                            .get(id)
                            .and_then(|t| t.duration)
                            .unwrap_or_default()
                    };
                    self.db.session.editor = crate::personal::Editor::new(
                        duration,
                        self.db.sound.get(id).copied().unwrap_or_default(),
                    );
                    self.positions.retain(|(p, _), _| p != &page);
                }
                if page == Page::TransferList && self.db.transfer.name.is_empty() {
                    self.db.transfer.name = "Перенос музыки".into();
                }
                if page == Page::Identity {
                    self.db.session.identity.account = false
                }
                if page == Page::StoryPicker {
                    if let Page::Stories(index) = self.page {
                        self.db.session.identity.selected = 1 << index.min(3)
                    }
                }
                if page.collection() && self.page != page {
                    self.db.session.browse.query = None;
                    self.positions.retain(|(p, _), _| p != &page);
                }
                if matches!(page, Page::Lyrics(_)) {
                    self.lyric_query.clear();
                }
                if page == Page::Search && !self.query.is_empty() {
                    self.lookup(String::new());
                }
                if let Some(mut tab) = restore {
                    (page, self.offset) = tab.destination(&self.db);
                    // A search result can have the same ID as the suspended artist.
                    if self
                        .visible
                        .as_ref()
                        .is_some_and(|(p, i, _)| tab.positions.contains_key(&(p.clone(), *i)))
                    {
                        self.visible = None;
                    }
                    self.positions.extend(tab.positions);
                    self.stack = tab.stack;
                    self.db.session.browse.query = tab.query;
                    self.artist_tracks = tab.artist_tracks;
                } else {
                    self.page
                        .record_navigation(self.offset, &page, &mut self.stack);
                    self.offset = 0;
                }
                if page == Page::Services
                    || page.tall_sheet()
                    || page == Page::Support
                    || page == Page::Subscription
                {
                    self.positions.remove(&(page.clone(), 0));
                }
                if page == Page::Devices && (self.connected || self.db.session.access.limited) {
                    self.refresh_access()
                }
                if self.connected {
                    match &page {
                        Page::Likes => {
                            self.get(Job::Premium);
                            self.get(Job::Access)
                        }
                        Page::Artists => self.sync_artists(),
                        Page::Artist(name) => self.get(Job::Artist(name.clone())),
                        Page::Daily => self.act(RefreshDaily),
                        Page::Account => {
                            self.get(Job::Profile);
                            self.get(Job::Premium);
                            self.get(Job::Access)
                        }
                        Page::Subscription => self.service_action(PremiumRefresh),
                        Page::Support => self.help_inbox(),
                        Page::Ticket(id) => self.help_request(crate::support::Task::Open(
                            self.db.session.support.admin,
                            id.clone(),
                        )),
                        Page::Smart => self.get(Job::Smart),
                        Page::Rule(id) => self.get(Job::SmartTracks(id.clone())),
                        Page::Lists => self.get(Job::Lists),
                        Page::List(id) => self.get(Job::Playlist(id.clone())),
                        Page::Lyrics(id) if !local(id) => self.get(Job::Lyrics(id.clone())),
                        _ => {}
                    }
                }

                self.page = page;
            }

            Refresh => {
                if !self.busy && self.ready_for_login() {
                    self.busy = true;
                    self.get(Job::Me)
                }
            }
            Login(register) => {
                if self.busy || !self.ready_for_login() {
                    return;
                }
                let email = self.input(0).trim().to_owned();
                let password = self.input(1);
                if email.is_empty() || password.is_empty() {
                    self.notice = "Введите почту и пароль".into();
                    return;
                }
                self.busy = true;
                self.send(
                    Job::Auth(register),
                    json!({"email":email,"password":password,"supports_email_codes":true}),
                );
            }
            Code(resend) => {
                if self.busy || !self.ready_for_login() {
                    return;
                }
                if let Some((id, register)) = &self.challenge {
                    self.busy = true;
                    self.send(
                        Job::Auth(*register),
                        if resend {
                            json!({"challenge_id":id,"resend":true})
                        } else {
                            json!({"challenge_id":id,"code":self.input(0).trim()})
                        },
                    )
                }
            }
            Cancel => self.challenge = None,
            Logout => {
                self.live.reset();
                self.live.disabled = true;
                self.busy = true;
                self.send(Job::Logout, json!({}))
            }
            Find => {
                let s = self.input(0).trim().to_owned();
                self.db.browse.remember(&s);
                self.find(s)
            }
            Suggestion(s) => {
                self.db.browse.remember(&s);
                self.find(s)
            }
            ClearSearches => self.db.browse.recent.clear(),
            LocalSearch => {
                let q = &mut self.db.session.browse.query;
                *q = if q.is_some() {
                    None
                } else {
                    Some(String::new())
                };
                self.reset_collection();
            }
            ApplySearch => {
                self.db.session.browse.query = Some(self.input(0).trim().into());
                self.reset_collection()
            }
            Period(days) => {
                self.db.session.browse.days = days;
                self.reset_collection()
            }
            Pin(id) => self.db.browse.toggle_pin(id),
            CollectionMenu(_) | SortMenu | TrackOptions | SelectedMenu | QueueMenu => return,
            SelectTracks | ToggleTrack(_) | ToggleVisible | PlaySelected(_) | DownloadSelected
            | AddSelected(_) => self.selected_action(action),
            EditQueue if self.page == Page::Queue => {
                self.db.session.browse.actions.editing_queue ^= true
            }
            EditQueue => return,
            ConfirmQueueSave => self.confirm_queue(true),
            ConfirmQueueClear => self.confirm_queue(false),
            MoveNext(i, id) => {
                if self.page == Page::Queue && self.db.queue.promote(i, &id) {
                    self.reset_collection();
                    self.notice = "Трек будет следующим".into()
                }
            }
            ShareHosted(id) => self.hosted_share(id),
            Sort(order) => {
                let prefs = &mut self.db.browse;
                let state = &self.db.session.browse;
                match self.page {
                    Page::Lists => prefs.alphabetical = order == crate::browse::Order::Title,
                    Page::Likes
                        if order != crate::browse::Order::Original
                            && state.premium_until.max(state.family_until) <= now() =>
                    {
                        self.notice = "Для этой сортировки нужен Premium".into()
                    }
                    Page::Likes => prefs.likes_order = order,
                    Page::List(_) => prefs.playlist_order = order,
                    Page::Downloads => prefs.offline_order = order,
                    _ => return,
                }
                self.reset_collection()
            }
            ShuffleAll => self.shuffle_all(),
            ShuffleCollection => {
                let ids = crate::browse::unfiltered(
                    &self.db,
                    &self.page,
                    self.ids(),
                    self.connected,
                    now(),
                );
                self.play_collection(ids, true);
            }
            Rhythm(id) => self.seeded(id),
            DownloadAll => self.enqueue_downloads(self.db.session.browse.shown.clone()),
            ShareCollection => {
                let id = if let Page::List(id) = self.page.clone() {
                    Some(id)
                } else {
                    None
                };
                self.share_tracks(id.as_deref(), &self.db.session.browse.shown.clone())
            }
            ListAction(id, task) => {
                if self.connected {
                    self.db.session.browse.task = Some((id.clone(), task));
                    self.get(Job::LoadList(id));
                    self.notice = "Загружаем плейлист…".into()
                } else {
                    self.run_list_action(id, task)
                }
            }
            Duplicate(id) => {
                if self.connected && self.db.session.browse.copying.is_none() {
                    self.db.session.browse.copying = Some(crate::browse::CopyPlan {
                        source: id.clone(),
                        ..Default::default()
                    });
                    self.get(Job::CopySource(id));
                    self.notice = "Копируем плейлист…".into()
                } else {
                    self.notice = "Копирование сейчас недоступно".into()
                }
            }
            ConfirmDelete(id) => {
                if self.page == Page::Editor(Some(id.clone()), true)
                    && self.connected
                    && self.db.session.browse.editing.insert(id.clone())
                {
                    self.send(Job::DeleteList(id), json!({}))
                }
            }
            NewList => {
                let name = self.input(0);
                let name = name.trim();
                if !self.connected {
                    self.notice = "Для сохранения нужна сеть".into()
                } else if !(1..=80).contains(&name.chars().count()) {
                    self.notice = "Название должно содержать от 1 до 80 символов".into()
                } else if let Page::Editor(id, false) = &self.page {
                    if self
                        .db
                        .session
                        .browse
                        .editing
                        .insert(id.clone().unwrap_or_default())
                    {
                        self.send(
                            id.clone().map_or(Job::Create, Job::Rename),
                            json!({"name":name}),
                        )
                    }
                }
            }
            Change(_, id, _) if local(&id) => {
                self.notice = "Личный трек доступен только на устройстве".into()
            }
            Change(list, id, add) => {
                self.send(Job::Edit(list.clone()), json!({"track":id,"add":add}));
                if self.page != Page::List(list.clone()) {
                    if matches!(self.page, Page::Add(_)) {
                        self.act(Back)
                    }
                    self.act(Go(Page::List(list)))
                }
            }
            HomeFilterChoice(filter) => {
                if self.db.session.home_filter != filter {
                    self.db.session.home_filter = filter;
                    if let Some((Page::Home, _, scroll)) = &self.visible {
                        let bounds: NSRect = msg_send![*scroll, bounds];
                        let _: () =
                            msg_send![*scroll,setContentOffset:NSPoint::new(0.,bounds.size.height)];
                    }
                }
            }
            PlayShelf(mix, i) => {
                if i >= mix.ids.len() {
                    return;
                }
                self.report(true);
                self.db.queue.start_from(&mix.ids, i, false, &mix.name);
                self.start();
            }
            Play(i) => {
                if self.db.session.browse.shown.get(i).is_none() {
                    return;
                }
                self.report(true);
                if self.page == Page::Queue {
                    self.db.queue.select(i)
                } else {
                    let ids = &self.db.session.browse.shown;
                    let source = self.page.playback_source(&self.db).to_owned();
                    self.db
                        .queue
                        .start_from(ids, i, self.page == Page::Wave, &source)
                }
                self.start();
            }
            Toggle => self.toggle(),
            Next => self.next(false),
            Prev => {
                self.report(true);
                self.db.queue.previous();
                self.start()
            }
            SeekTo(t) => {
                self.seek(t - self.db.queue.position);
                if self.stack.last().is_some_and(|(p, _)| p == &Page::Karaoke) {
                    self.act(Back)
                }
            }
            Repeat => {
                let q = &mut self.db.queue;
                if q.remaining > 0 {
                    q.set_count(0)
                } else {
                    q.repeat = (q.repeat + 1) % 3
                }
            }
            Shuffle => self.db.queue.cycle_shuffle(),
            Insert(id, next) => {
                if self.db.queue.current().is_none() {
                    self.db.queue.start(&[id], 0, false)
                } else if !self.db.queue.insert(&id, next) {
                    self.notice = "Не удалось изменить очередь".into()
                }
                if self.notice.is_empty() {
                    self.notice = if next {
                        "Трек будет следующим"
                    } else {
                        "Добавлено в очередь"
                    }
                    .into()
                }
            }
            Remove(i, id) => {
                if self.page == Page::Queue
                    && self.db.session.browse.actions.editing_queue
                    && self.db.queue.ids.get(i) == Some(&id)
                {
                    self.db.queue.remove(i)
                }
            }
            Like(id) => {
                if self.connected && self.db.pending.contains_key(&id) {
                    self.notice = "Изменение ещё сохраняется".into();
                    return;
                }
                let want = !self.db.likes.contains(&id);
                self.db.favorite(id.clone(), want);
                if self.connected && !local(&id) {
                    self.get(Job::Like(id, want))
                }
            }
            PickFiles => self.pick_files(),
            RetryDownloads => self.enqueue_downloads(
                self.db
                    .session
                    .browse
                    .failed_downloads
                    .keys()
                    .cloned()
                    .collect(),
            ),
            RepairDownloads => self.enqueue_downloads(self.db.repairable()),
            ConfirmImportRemoval(id) => {
                if !local(&id) || self.page != Page::RemoveImport(id.clone()) {
                    return;
                }
                if let Err(e) = fs::remove_file(audio(&self.dir, &id)) {
                    if e.kind() != std::io::ErrorKind::NotFound {
                        self.notice = "Не удалось удалить копию".into();
                        return;
                    }
                }
                if self.db.queue.current() == Some(id.as_str()) {
                    self.stop_audio()
                }
                let _ = fs::remove_file(cover(&self.dir, &id));
                self.db.forget_audio(&id);
                self.wave.retain(|v| v != &id);
                self.artist_tracks.retain(|v| v != &id);
                self.results.retain(|v| v != &id);
                self.stack.retain(|(p,_)|!matches!(p,Page::Track(v)|Page::Sound(v)|Page::Lyrics(v)|Page::Moments(v) if v==&id));
                self.act(Back);
                if self.page.is_player() && self.db.queue.current().is_none() {
                    self.act(Back)
                }
                self.notice = "Копия удалена".into()
            }
            Download(id) => self.enqueue_downloads(vec![id]),
            Delete(id) if local(&id) => self.act(Go(Page::RemoveImport(id))),
            Delete(id) => {
                if fs::remove_file(audio(&self.dir, &id)).is_ok() {
                    self.db.forget_audio(&id)
                } else {
                    self.notice = "Не удалось удалить файл".into()
                }
            }
            Hide(id) => {
                if !self.db.profile.hidden.insert(id.clone()) {
                    self.db.profile.hidden.remove(&id);
                    self.notice = "Трек снова доступен для подборок".into();
                    return;
                }
                self.wave.retain(|v| *v != id);
                self.notice = "Трек скрыт из подборок".into()
            }
        }
        self.dirty |= !navigation;
    }
}
impl App {
    pub(super) fn reset_collection(&mut self) {
        self.offset = 0;
        self.visible = None;
        self.positions.retain(|(p, _), _| p != &self.page)
    }
    pub(super) unsafe fn enqueue_downloads(&mut self, ids: Vec<String>) {
        if !self.connected {
            self.notice = "Для загрузки нужна сеть".into();
            return;
        }
        let queue = &mut self.db.session.browse.downloads;
        let mut known: HashSet<_> = queue
            .iter()
            .chain(&self.downloading)
            .chain(&self.db.downloads)
            .cloned()
            .collect();
        queue.extend(
            ids.into_iter()
                .filter(|id| !local(id) && known.insert(id.clone())),
        );
        self.notice = if queue.is_empty() {
            "Нет новых загрузок".into()
        } else {
            format!("В очереди на скачивание · {}", queue.len())
        };
        self.pump_downloads()
    }
    pub(super) unsafe fn pump_downloads(&mut self) {
        while self.connected && self.downloading.len() < 4 {
            let Some(id) = self.db.session.browse.downloads.pop_front() else {
                break;
            };
            if !self.db.downloads.contains(&id) && self.downloading.insert(id.clone()) {
                self.get(Job::Download(id))
            }
        }
    }
    pub(super) unsafe fn copy_next(&mut self) {
        if let Some(plan) = &mut self.db.session.browse.copying {
            let dest = plan.dest.clone();
            if let Some(id) = plan.remaining.pop_front() {
                self.send(Job::CopyAdd(dest, id), json!({}))
            } else {
                self.get(Job::CopyVerify(dest))
            }
        }
    }
    fn similar(&self, seeds: &[String], extra: &[String]) -> Vec<String> {
        let db = &self.db;
        if !self.connected {
            return crate::wave::similar(db, seeds, db.downloads.iter());
        }
        crate::wave::similar(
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
                .chain(&self.wave)
                .chain(&db.queue.ids)
                .chain(extra),
        )
    }
    pub(super) unsafe fn share_tracks(&mut self, playlist: Option<&str>, ids: &[String]) {
        if let Some(text) = crate::batch::text_export(&self.db, playlist, ids) {
            self.share_item(&*ns(&text) as *const _ as Obj)
        } else {
            self.notice = "В списке нет треков".into()
        }
    }

    pub(super) unsafe fn run_list_action(&mut self, id: String, task: crate::browse::ListTask) {
        use crate::browse::ListTask;
        let ids = self.db.contents.get(&id).cloned().unwrap_or_default();
        if ids.is_empty() {
            self.notice = "Нет доступных треков".into();
            return;
        }
        self.notice.clear();
        match task {
            ListTask::Rhythm => self.seed_tracks(ids, false),
            ListTask::Download => self.enqueue_downloads(ids),
            ListTask::Share => self.share_tracks(Some(&id), &ids),
        }
    }
    unsafe fn seeded(&mut self, id: Option<String>) {
        let single = id.is_some();
        let seeds = id.map_or_else(|| self.db.session.browse.shown.clone(), |id| vec![id]);
        self.seed_tracks(seeds, single)
    }
    unsafe fn seed_tracks(&mut self, seeds: Vec<String>, single: bool) {
        if seeds.is_empty() {
            self.notice = "Нет треков для подбора".into();
            return;
        }
        self.autoplay_wave = false;
        let picked = self.similar(&seeds, &[]);
        if picked.len() < 25 && self.connected && !seeds.iter().any(|id| local(id)) {
            let artists = crate::wave::seed_artists(&self.db, &seeds).join(",");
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
    pub(super) unsafe fn complete_mix(&mut self, serial: u64, tracks: Vec<Track>) -> bool {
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
    unsafe fn play_mix(&mut self, seeds: Vec<String>, single: bool, mut ids: Vec<String>) {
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
        self.report(true);
        self.wave = ids;
        self.db.queue.start(&self.wave, 0, true);
        self.start();
        self.dirty = true
    }
}

use super::*;
use crate::offline::local;
pub(super) use crate::ui::Action;
use Action::*;
impl App {
    pub(super) fn ids(&self) -> &[String] {
        match &self.page {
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
            Page::Library => &self.db.likes,
            Page::Catalog => &self.db.catalog,
            Page::History => &self.db.history,
            Page::Artist(_) => &self.artist_tracks,
            Page::Likes => &self.db.likes,
            Page::Search if self.query.is_empty() => &self.db.catalog,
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
    unsafe fn find(&mut self, query: String) {
        self.visible = None;
        if query != self.query {
            self.lookup(query)
        }
    }
    pub(super) unsafe fn lookup(&mut self, query: String) {
        self.query = query;
        self.offset = 0;
        self.positions.retain(|(page, _), _| *page != Page::Search);
        self.generation += 1;
        self.fast.clear();
        self.delayed
            .retain(|(_, req, _)| !matches!(req.job, Job::Provider { .. }));
        self.plan = crate::search::Plan::new(&self.query);
        if self.query.is_empty() {
            self.results.clear();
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
    unsafe fn capture_support_draft(&mut self) {
        if self.db.session.support.writing { return; }
        match &self.page {
            Page::SupportCompose if self.inputs.len() >= 2 => {
                let subject = self.input(0);
                let body = self.input(1);
                self.db.session.support.subject = subject;
                self.db.session.support.body = body;
            }
            Page::SupportTicket(id) if !self.inputs.is_empty() => {
                let id = id.clone();
                let body = self.input(0);
                self.db.session.support.replies.insert(id, body);
            }
            _ => {}
        }
    }
    pub(super) unsafe fn refresh_premium(&mut self, checkout: bool) {
        if !self.connected || self.account.is_empty() || self.db.session.premium.busy { return; }
        let s = &mut self.db.session.premium;
        s.busy = true;
        s.failed = false;
        s.checkout_preflight = checkout;
        s.confirm_cancel = false;
        self.get(Job::PremiumStatus);
    }
    pub(super) unsafe fn open_premium_checkout(&mut self) {
        if self.page != Page::Premium || !self.connected { return; }
        if let Some(link) = self.db.session.premium.payment_url.as_deref().and_then(crate::premium::payment_url) {
            let url: Obj = msg_send![class!(NSURL),URLWithString:&*ns(&link)];
            if !url.is_null() {
                let application: Obj = msg_send![class!(UIApplication),sharedApplication];
                let options: Obj = msg_send![class!(NSDictionary),dictionary];
                let _: () = msg_send![application,openURL:url,options:options,completionHandler:null_mut::<AnyObject>()];
            }
        }
    }
    pub(super) unsafe fn act(&mut self, action: Action) {
        self.notice.clear();
        self.capture_support_draft();
        if self.page==Page::Transfer{self.capture_transfer();self.persist_transfer();}
        if self.page==Page::Together && !self.inputs.is_empty() {self.db.session.together.invite=self.input(0);}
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
        if matches!(action, Toggle | Play(_) | Prev | Next | PlayOne(_)) {
            self.autoplay_wave = false;
            self.db.session.browse.rhythm = None;
        }
        if self.db.session.together.joined() {
            match &action {
                Play(i) => {
                    let id=if self.page==Page::Queue {self.db.queue.ids.get(*i)}else{self.db.session.browse.shown.get(*i)}.cloned();
                    if let Some(id)=id{self.together_command(crate::together::Command::Track(id));}
                    return;
                }
                PlayOne(id)=>{self.together_command(crate::together::Command::Track(id.clone()));return;}
                Insert(id,_)=>{self.together_add(id.clone());return;}
                Prev=>{self.together_command(crate::together::Command::Previous);return;}
                StartWave|ShuffleAll|Rhythm(_)|Audition(_)|PlayMoment(..)|StartClip(_)|LoopClip|Repeat|Shuffle|SetCount(_)|Remove(_)=>{
                    self.notice="В комнате используется общая очередь. Выйди из комнаты для личного воспроизведения.".into();return;
                }
                _=>{}
            }
        }
        match action {
            TogetherCreate=>{
                let s=&mut self.db.session.together;
                if self.connected && self.page==Page::Together && !s.joined()&&!s.busy{
                    s.initial_track=self.db.queue.current().filter(|id|crate::together::track_ok(id)).map(str::to_owned);
                    s.busy=true;s.error.clear();self.send(Job::TogetherCreate,json!({}));
                }
            }
            TogetherJoin=>{
                let s=&mut self.db.session.together;
                if self.connected && self.page==Page::Together && !s.joined()&&!s.busy{
                    if let Some(code)=crate::together::invitation(&s.invite){
                        s.busy=true;s.error.clear();self.send(Job::TogetherJoin(code),json!({}));
                    }else{s.error="Вставь ссылку или код комнаты из 24 символов".into();}
                }
            }
            TogetherLeave=>{if self.db.session.together.joined(){self.leave_together();}}
            TogetherShare|TogetherCopy=>{
                if let Some(url)=self.db.session.together.code().and_then(crate::together::link){
                    if matches!(action,TogetherShare){self.share_item(&*ns(&url) as *const _ as Obj);}
                    else{let paste:Obj=msg_send![class!(UIPasteboard),generalPasteboard];let _:()=msg_send![paste,setString:&*ns(&url)];self.notice="Приглашение скопировано".into();}
                }
            }
            TransferMode(mode)=>{if !self.db.session.transfer.busy{self.db.session.transfer.mode=mode;self.persist_transfer();}},
            TransferNeural=>{let s=&mut self.db.session.transfer;if !s.busy{s.neural=if s.initialized{!s.neural}else{false};s.initialized=true;}self.persist_transfer();},
            TransferMethod(neural)=>{let s=&mut self.db.session.transfer;if !s.busy{s.neural=neural;s.initialized=true;}self.persist_transfer();},
            PickTransferFile=>self.pick_transfer_file(),
            TransferStart=>{let s=&mut self.db.session.transfer;if !s.initialized{s.neural=true;s.initialized=true;}self.offset=0;self.transfer_start();},
            TransferCancel=>{self.transfer_cancel();self.persist_transfer();},
            TransferSave=>self.transfer_commit(),
            TransferRetry=>self.transfer_retry(None),
            TransferManual(i)=>self.transfer_retry(Some(i)),
            TransferChoose(i,id)=>{self.transfer_choose(i,id);self.persist_transfer();},
            TransferSkip(i)=>{let s=&mut self.db.session.transfer;if !s.busy&&s.commit.is_none(){if let Some(r)=s.results.get_mut(i).filter(|r|r.found.is_none()){r.method="skipped";r.ambiguous=false;}}self.persist_transfer();},
            TransferReset=>{if !self.db.session.transfer.busy{let serial=self.db.session.transfer.serial.wrapping_add(1);let history=std::mem::take(&mut self.db.session.transfer.history);self.db.session.transfer=Default::default();self.db.session.transfer.history=history;self.db.session.transfer.serial=serial;self.offset=0;self.persist_transfer();}},
            TogetherRhythmMenu=>{if self.db.session.together.joined(){self.db.session.together.rhythm_open=!self.db.session.together.rhythm_open;}}
            TogetherTastePreview=>self.together_taste_preview(),
            TogetherTasteToggle(id)=>{
                let s=&mut self.db.session.together;
                if !s.busy&&s.batch.is_none()&&s.candidates.contains(&id){
                    if !s.selected.remove(&id)&&s.selected.len()<3{s.selected.insert(id);}
                }
            }
            TogetherTasteSend=>self.together_taste_send(),
            TogetherGenerateRhythm=>self.together_generate_rhythm(),
            TogetherCommand(cmd)=>self.together_command(cmd),
            TogetherAdd(id)=>self.together_add(id),
            TogetherSettings(enabled)=>{
                let s=&mut self.db.session.together;
                if self.connected&&!s.busy{
                    if let Some(code)=s.code().map(str::to_owned){s.busy=true;self.send(Job::TogetherSettings(code),json!({"allow_control":enabled}));}
                }
            }
            RefreshPremium => self.refresh_premium(false),
            PremiumFeatures => self.db.session.premium.features = !self.db.session.premium.features,
            PremiumTerms => self.db.session.premium.terms = !self.db.session.premium.terms,
            PremiumConsent => {
                if self.page == Page::Premium && !self.db.session.premium.busy {
                    self.db.session.premium.consent = !self.db.session.premium.consent;
                }
            }
            StartPremiumCheckout => {
                if self.page == Page::Premium && self.connected && self.db.session.premium.can_checkout(now()) {
                    self.refresh_premium(true);
                }
            }
            OpenPremiumCheckout => self.open_premium_checkout(),
            VerifyPremiumPayment => {
                if self.page == Page::Premium && self.connected && !self.db.session.premium.busy {
                    self.db.session.premium.busy = true;
                    self.send(Job::PremiumVerify, json!({}));
                }
            }
            AskCancelPremium => {
                if self.page == Page::Premium && self.connected && self.db.session.premium.can_cancel(now()) {
                    self.db.session.premium.confirm_cancel = true;
                }
            }
            DismissCancelPremium => self.db.session.premium.confirm_cancel = false,
            ConfirmCancelPremium => {
                let s = &mut self.db.session.premium;
                if self.page == Page::Premium && self.connected && s.confirm_cancel && s.can_cancel(now()) {
                    s.confirm_cancel = false;
                    s.busy = true;
                    self.send(Job::PremiumCancel, json!({}));
                }
            }
            SupportMode(admin) => {
                let s = &mut self.db.session.support;
                if self.connected && self.page == Page::Support && s.is_admin && s.admin_mode != admin && !s.loading && s.opening.is_none() && !s.writing && !s.attachment_busy {
                    s.admin_mode = admin;
                    s.tickets.clear();
                    s.details.clear();
                    s.replies.clear();
                    s.status_menu = false;
                    s.loading = true;
                    self.offset = 0;
                    self.get(Job::SupportList(admin));
                }
            }
            SupportStatusMenu => {
                let s = &mut self.db.session.support;
                if matches!(self.page, Page::SupportTicket(_)) && s.admin_mode && s.is_admin && !s.writing && !s.attachment_busy {
                    s.status_menu = !s.status_menu;
                }
            }
            SetSupportStatus(id, status) => {
                let s = &mut self.db.session.support;
                if self.connected && self.page == Page::SupportTicket(id.clone()) && s.is_admin && s.admin_mode && s.opening.is_none() && !s.writing && !s.attachment_busy && s.details.contains_key(&id) && crate::support::STATUSES.contains(&status.as_str()) {
                    s.writing = true;
                    s.status_menu = false;
                    self.send(Job::SupportStatus(id), json!({"status":status}));
                }
            }
            PickSupportFile(id) => self.pick_support_file(id),
            OpenSupportFile(id, attachment) => {
                let s = &mut self.db.session.support;
                if self.connected && self.page == Page::SupportTicket(id.clone()) && !s.writing && !s.attachment_busy && s.opening.is_none() {
                    if let Some(file) = s.details.get(&id).and_then(|t| t.attachments.as_ref()).and_then(|a| a.iter().find(|f| f.id == attachment)) {
                        if file.size <= crate::support::MAX_ATTACHMENT as u64 {
                            let name = crate::support::filename(&file.name);
                            s.attachment_busy = true;
                            self.get(Job::SupportDownload(id, attachment, name));
                        } else { self.notice = "Файл больше 10 МБ".into(); }
                    }
                }
            }
            RefreshSupport => {
                if self.connected && !self.db.session.support.writing {
                    match &self.page {
                        Page::Support => {
                            if !self.db.session.support.loading {
                                self.db.session.support.loading = true;
                                self.get(Job::SupportList(self.db.session.support.admin_mode));
                            }
                        }
                        Page::SupportTicket(id) => {
                            let id = id.clone();
                            self.db.session.support.opening = Some(id.clone());
                            self.get(Job::SupportDetail(self.db.session.support.admin_mode, id));
                        }
                        _ => {}
                    }
                }
            }
            SupportCategories => {
                if self.page == Page::SupportCompose && !self.db.session.support.writing {
                    self.db.session.support.choose_category = !self.db.session.support.choose_category;
                }
            }
            SupportCategory(i) => {
                if self.page == Page::SupportCompose && !self.db.session.support.writing && i < crate::support::CATEGORIES.len() {
                    self.db.session.support.category = i;
                    self.db.session.support.choose_category = false;
                }
            }
            SendSupport => {
                let s = &mut self.db.session.support;
                if self.page == Page::SupportCompose && self.connected && !s.writing && !s.admin_mode {
                    if let Some(body) = crate::support::create_body(&s.subject, &s.body, s.category) {
                        s.writing = true;
                        self.send(Job::SupportCreate, body);
                    } else { self.notice = "Укажи тему (4–200) и описание (5–10000 символов)".into(); }
                }
            }
            ReplySupport(id) => {
                let s = &mut self.db.session.support;
                if self.page == Page::SupportTicket(id.clone()) && self.connected && !s.writing && s.opening.is_none()
                    && !s.attachment_busy && (!s.admin_mode || s.is_admin) && s.details.get(&id).is_some_and(|t| t.status != "closed") {
                    if let Some(body) = s.replies.get(&id).and_then(|v| crate::support::reply_body(v)) {
                        s.writing = true;
                        let admin = s.admin_mode;
                        self.send(Job::SupportReply(admin, id), body);
                    } else { self.notice = "Введи сообщение до 10000 символов".into(); }
                }
            }
            FamilyTask(action) => {
                if self.connected && self.page == Page::Devices && !self.db.session.family_busy
                    && action.allowed(&self.db.session.family) {
                    if action.destructive() {
                        self.db.session.family_confirmation = Some(action);
                    } else {
                        let body = if action == crate::api::FamilyAction::Accept {
                            let Some(token) = crate::api::family_token(&self.input(0)) else {
                                self.notice = "Неверная ссылка или код приглашения".into();
                                return;
                            };
                            json!({"token":token})
                        } else { json!({}) };
                        self.db.session.family_confirmation = None;
                        self.db.session.family_busy = true;
                        self.send(Job::FamilyChange(action), body);
                    }
                }
            }
            ConfirmFamily(action) => {
                if self.connected && self.page == Page::Devices && !self.db.session.family_busy
                    && action.destructive() && action.allowed(&self.db.session.family)
                    && self.db.session.family_confirmation.as_ref() == Some(&action) {
                    self.db.session.family_confirmation = None;
                    self.db.session.family_busy = true;
                    self.send(Job::FamilyChange(action), json!({}));
                }
            }
            CancelFamily => self.db.session.family_confirmation = None,
            ShareFamilyInvite => {
                if self.page == Page::Devices && !self.db.session.family_busy {
                    if let Some(link) = self.db.session.family_invite.clone() {
                        self.share_item(&*ns(&link) as *const _ as Obj);
                    }
                }
            }
            RefreshDevices => {
                if self.connected && self.page == Page::Devices {
                    self.db.session.device_confirmation = None;
                    self.get(Job::Devices);
                    if !self.db.session.family_busy {
                        self.db.session.family_confirmation = None;
                        self.get(Job::Family);
                    }
                }
            }
            AskRemoveDevice(id) => {
                if self.connected && self.page == Page::Devices && id != self.device
                    && self.db.session.device_removing.is_none()
                    && self.db.session.devices["devices"].as_array().is_some_and(|rows| rows.iter().any(|d| crate::api::removable_device(d) == Some(id.as_str()))) {
                    self.db.session.device_confirmation = Some(id);
                }
            }
            CancelRemoveDevice => self.db.session.device_confirmation = None,
            ConfirmRemoveDevice(id) => {
                if self.connected && self.page == Page::Devices && id != self.device
                    && self.db.session.device_removing.is_none()
                    && self.db.session.device_confirmation.as_deref() == Some(id.as_str())
                    && self.db.session.devices["devices"].as_array().is_some_and(|rows| rows.iter().any(|d| crate::api::removable_device(d) == Some(id.as_str()))) {
                    self.db.session.device_confirmation = None;
                    self.db.session.device_removing = Some(id.clone());
                    self.send(Job::RemoveDevice(id), json!({}));
                }
            }
            IdentitySource(account) => {
                use crate::identity::Remote;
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
                } else if !(2..=32).contains(&name.chars().count()) {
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
                    Tabs => s.tabs_above = !s.tabs_above,
                    Cards => s.cards = !s.cards,
                    HomeLyrics => s.hide_home = !s.hide_home,
                    InlineLyrics => s.hide_inline = !s.hide_inline,
                    Kinetic => s.static_text = !s.static_text,
                    AutoDownload => s.auto_download = !s.auto_download,
                    CoverStyle => s.immersive = !s.immersive,
                    Buffer => {
                        s.buffer = match s.buffer {
                            0 => 4,
                            4 => 8,
                            8 => 12,
                            _ => 0,
                        }
                    }
                }
            }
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
                self.act(Back);
            }
            Share(id) => self.share(&id),
            ThemeChoice(choice) => self.db.theme = choice,
            Back => {
                if self.page == Page::Premium { self.db.session.premium.checkout_preflight = false; self.db.session.premium.confirm_cancel = false; }
                if matches!(self.page, Page::SupportCompose | Page::SupportTicket(_)) && (self.db.session.support.writing || self.db.session.support.attachment_busy) { return; }
                if matches!(self.page, Page::SupportTicket(_)) { self.db.session.support.status_menu = false; }
                if self.page == Page::Devices {
                    self.db.session.device_confirmation = None;
                    self.db.session.family_confirmation = None;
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
                self.db.queue.start(&[id], 0, false);
                self.start();
                self.claim_live_playback();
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
                    self.start();
                    self.claim_live_playback()
                } else {
                    self.notice = "Подключись к сети или скачай треки".into()
                }
            }
            Sleep(minutes) => {
                self.sleep_until =
                    (minutes > 0).then(|| Instant::now() + Duration::from_secs(minutes * 60))
            }
            SoundEnabled => {
                let s = &mut self.db.session.editor.profile;
                s.enabled = !s.enabled
            }
            SoundPreset(i) => self.db.session.editor.profile.preset(i),
            Acoustic(room) => {
                self.db.session.editor.profile.acoustic_mix = Some(if room { 45. } else { 0. })
            }
            Neutral => self.db.session.editor.profile.bands = [0.; 5],
            SaveSound | ResetSound => {
                let Page::Sound(id) = self.page.clone() else {
                    return;
                };
                if matches!(action, ResetSound) {
                    self.db.sound.remove(&id);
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
            Go(page) => {
                if matches!(&page, Page::Support | Page::SupportCompose | Page::SupportTicket(_)) && self.db.session.support.writing { return; }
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
                if matches!(page, Page::Home | Page::Search | Page::Library) {
                    self.stack.clear();
                } else if self.page != page {
                    if self.stack.len() >= 32 {
                        self.stack.remove(0);
                    }
                    self.stack.push((self.page.clone(), self.offset));
                }
                self.offset = 0;
                if self.connected {
                    match &page {
                        Page::Likes => {
                            self.get(Job::Premium);
                            self.get(Job::Access)
                        }
                        Page::Artists => self.sync_artists(),
                        Page::Artist(name) => self.get(Job::Artist(name.clone())),
                        Page::Daily => self.act(RefreshDaily),
                        Page::Account => self.get(Job::Profile),
                        Page::Premium => self.refresh_premium(false),
                        Page::Support => {
                            if !self.db.session.support.loading {
                                self.db.session.support.loading = true;
                                self.get(Job::SupportList(self.db.session.support.admin_mode));
                            }
                        }
                        Page::SupportTicket(id) => {
                            self.db.session.support.opening = Some(id.clone());
                            self.get(Job::SupportDetail(self.db.session.support.admin_mode, id.clone()));
                        }
                        Page::Devices => {
                            self.get(Job::Devices);
                            self.get(Job::Family)
                        }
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
            More(i) => self.offset = i,
            Refresh => {
                if !self.busy {
                    self.busy = true;
                    self.get(Job::Me)
                }
            }
            Login(register) => {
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
            CollectionMenu(_) | SortMenu => return,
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
            Play(i) => {
                if self.db.session.browse.shown.get(i).is_none() {
                    return;
                }
                self.report(true);
                if self.page == Page::Queue {
                    self.db.queue.select(i)
                } else {
                    let ids = &self.db.session.browse.shown;
                    self.db.queue.start(ids, i, self.page == Page::Wave)
                }
                self.start();
                self.claim_live_playback();
            }
            Toggle => {
                self.toggle();
                if self.player.playing { self.claim_live_playback(); }
            }
            Next => { self.next(false); self.claim_live_playback(); }
            Prev => {
                self.report(true);
                self.db.queue.previous();
                self.start();
                self.claim_live_playback()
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
            Remove(i) => self.db.queue.remove(i),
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
        self.dirty = true;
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
    unsafe fn share_tracks(&mut self, playlist: Option<&str>, ids: &[String]) {
        let title = if let Some(id) = playlist {
            self.db
                .lists
                .iter()
                .find(|p| p.id == id)
                .map_or("Плейлист", |p| &p.name)
        } else {
            "Избранное"
        };
        let mut lines = vec![format!("🎵 {title}"), "Nightwell Music".into(), String::new()];
        for (index, id) in ids.iter().take(300).enumerate() {
            let (title, artist) = crate::ui::track_names(&self.db, id);
            lines.push(format!("{}. {artist} — {title}", index + 1));
        }
        if ids.len() > 300 {
            lines.push(format!("И ещё {} треков", ids.len() - 300));
        }
        let fallback = if ids.is_empty() { String::new() } else { lines.join("\n") };
        // A hosted collection cannot contain personal imports or represent a filtered subset.
        let same = |all: &[String]| {
            all.len() == ids.len()
                && all.iter().collect::<std::collections::HashSet<_>>()
                    == ids.iter().collect::<std::collections::HashSet<_>>()
        };
        let full = match playlist {
            Some(id) => self.db.contents.get(id).is_some_and(|all| same(all)),
            None => same(&self.db.likes),
        };
        if self.connected && !self.account.is_empty() && full && !ids.iter().any(|id| crate::offline::local(id)) {
            self.send(Job::ShareCollection(fallback), json!({"kind":if playlist.is_some() {"playlist"} else {"likes"},"playlist_id":playlist.unwrap_or("")}));
        } else if !fallback.is_empty() {
            self.share_item(&*ns(&fallback) as *const _ as Obj);
        } else {
            self.notice = "В списке нет треков".into();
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
        self.claim_live_playback();
        self.dirty = true
    }
}

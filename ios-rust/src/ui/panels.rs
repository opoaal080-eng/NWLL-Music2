use super::*;

impl Draw<'_> {
    pub(super) fn caption(&mut self, text: &str) {
        self.text([22., self.y, self.w - 44., 38.], text, 13., 0.12, SOFT);
        self.y += 40.;
    }
    fn switch(&mut self, title: &str, on: bool, setting: Setting) {
        self.toggle_row(title, on, Preference(setting));
    }
    pub(super) fn toggle_row(&mut self, title: &str, on: bool, action: Action) {
        let w = self.w;
        let y = self.y;
        self.text([21., y, w - 104., 50.], title, 15., 0.16, WHITE);
        self.panel(
            [w - 70., y + 10., 50., 30.],
            15.,
            if on { 0x36bd73ff } else { 0xffffff32 },
            0,
        );
        self.panel(
            [w - if on { 48. } else { 68. }, y + 12., 26., 26.],
            13.,
            WHITE,
            0,
        );
        self.tap(
            [16., y, w - 32., 50.],
            action,
            format!("{title}, {}", if on { "вкл." } else { "выкл." }),
        );
        self.y += 52.;
    }
    pub(super) fn timer(&mut self) {
        let w = self.w;
        let y = self.y;
        let minutes = self.m.db.session.timer_minutes.unwrap_or(30);
        self.panel([20., y, w - 40., 106.], 20., GLASS, 0xffffff20);
        self.node([24., y + 12., w - 48., 52.], Item::SleepClock);
        self.center(
            [24., y + 67., w - 48., 25.],
            if self.m.minutes.is_some() {
                "До автоматической паузы"
            } else {
                "Музыка остановится через выбранное время"
            },
            12.,
            0.12,
            SOFT,
        );
        let slot = (w - 34.) / 4.;
        for (i, n) in [15, 30, 45, 60].into_iter().enumerate() {
            let f = [21. + i as f64 * slot, y + 120., slot - 8., 44.];
            self.panel(
                f,
                21.,
                if n == minutes { GLASS } else { PANEL },
                if n == minutes { SOFT } else { 0 },
            );
            self.center(f, format!("{n} мин"), 14., 0.2, WHITE);
            self.tap(f, Minutes(n), format!("{n} мин"));
        }
        self.text(
            [22., y + 178., w - 148., 44.],
            format!("Время · {minutes} мин"),
            16.,
            0.2,
            WHITE,
        );
        for (x, n, icon) in [
            (w - 116., (minutes - 1).max(1), "minus"),
            (w - 66., (minutes + 1).min(180), "plus"),
        ] {
            self.panel([x, y + 178., 44., 44.], 16., GLASS, 0);
            self.icon(
                [x, y + 178., 44., 44.],
                icon,
                17.,
                WHITE,
                Minutes(n),
                if icon == "plus" {
                    "Прибавить минуту"
                } else {
                    "Убавить минуту"
                },
            )
        }
        self.y = y + 236.;
        self.primary("Запустить таймер", Sleep(minutes));
        let f = [20., self.y, w - 40., 44.];
        self.center(f, "Выключить таймер", 16., 0.25, 0xff8585ff);
        self.tap(f, Sleep(0), "Выключить таймер");
        self.y += 48.;
    }
    pub(super) fn wave_options(&mut self) {
        let settings = &self.m.db.wave_settings;
        for (i, name) in ["Характер", "Настроение", "Язык"].into_iter().enumerate()
        {
            self.heading(name);
            let mut x = 18.;
            for (j, (_, label)) in crate::wave::CHOICES[i].iter().enumerate() {
                let width = label.chars().count() as f64 * 7.9 + 33.;
                if x + width > self.w - 16. {
                    x = 18.;
                    self.y += 51.
                }
                let f = [x, self.y, width, 44.];
                let selected = *label == settings.label(i);
                self.panel(f, 22., if selected { WHITE } else { GLASS }, 0);
                self.center(f, *label, 14., 0.22, if selected { INK } else { WHITE });
                self.tap(f, Filter(i, j), *label);
                x += width + 7.;
            }
            self.y += 56.;
        }
        self.y += 18.;
        self.primary(
            if self.m.wave_loading {
                "Подбираем…"
            } else {
                "Применить и слушать"
            },
            StartWave,
        );
    }
    pub(super) fn queue(&mut self) {
        let q = &self.m.db.queue;
        if q.current().is_some() {
            self.heading("Сейчас играет");
            self.track(q.index, false);
            if q.ids.len() > q.index + 1 {
                self.heading("Дальше");
                let start = self.m.offset.max(q.index + 1).min(q.ids.len() - 1);
                if start > q.index + 1 {
                    self.entry(
                        "chevron.up",
                        "Предыдущие треки",
                        "",
                        More(start.saturating_sub(40)),
                    )
                }
                for i in start..(start + 40).min(q.ids.len()) {
                    self.track(i, false)
                }
                if start + 40 < q.ids.len() {
                    self.entry("chevron.down", "Ещё треки", "", More(start + 40))
                }
            } else {
                self.caption("Следующих треков пока нет")
            }
        } else {
            self.caption("Выбери трек, чтобы создать очередь")
        }
        self.y += 10.;
        self.entry(
            "shuffle",
            "Перемешать",
            if q.smart_shuffle {
                "Умное"
            } else if q.shuffle {
                "Вкл."
            } else {
                "Выкл."
            },
            Shuffle,
        );
        let count = format!("Осталось ×{}", q.remaining);
        self.entry(
            "repeat",
            "Повтор",
            match q.repeat {
                _ if q.remaining > 0 => &count,
                1 => "Все",
                2 => "Один",
                _ => "Выкл.",
            },
            Repeat,
        );
        self.entry("moon.zzz", "Таймер сна", "", Go(Timer));
    }
    pub(super) fn settings(&mut self) {
        let w = self.w;
        let db = self.m.db;
        let s = &db.settings;
        match self.m.page {
            Menu => {
                self.symbol([20., self.y, 64., 74.], "gearshape", 35., WHITE);
                self.text(
                    [98., self.y + 4., w - 118., 28.],
                    "Твой Nightwell",
                    22.,
                    0.4,
                    WHITE,
                );
                self.text(
                    [98., self.y + 32., w - 118., 40.],
                    "Оформление, звук и воспроизведение",
                    15.,
                    0.,
                    SOFT,
                );
                self.y += 88.;
                self.text([20., self.y, w - 40., 34.], "Разделы", 17., 0.3, WHITE);
                self.y += 44.;
                for (icon, title, sub, page) in [
                    (
                        "paintpalette",
                        "Темы",
                        "Стандартная, Vice Nights, Winter Edition и Terminal",
                        Themes,
                    ),
                    (
                        "slider.horizontal.3",
                        "Кастомизация",
                        "Вкладки, обложки, жесты, очередь и текст",
                        Customize,
                    ),
                    (
                        "waveform",
                        "Воспроизведение",
                        "Звук, буфер, громкость и офлайн",
                        Playback,
                    ),
                    (
                        "info.circle",
                        "О приложении",
                        "Версия и сведения о сборке",
                        About,
                    ),
                ] {
                    let y = self.y;
                    self.symbol([20., y, 44., 68.], icon, 21., WHITE);
                    self.text([76., y + 6., w - 123., 23.], title, 16., 0.3, WHITE);
                    self.text([76., y + 29., w - 123., 34.], sub, 12., 0., SOFT);
                    self.symbol([w - 44., y, 22., 68.], "chevron.right", 12., SOFT);
                    self.tap([18., y, w - 36., 68.], Go(page), title);
                    self.y += 70.;
                }
                self.center(
                    [14., self.y + 18., w - 28., 22.],
                    "Nightwell Music 1.3.11 (126)",
                    12.,
                    0.12,
                    DIM,
                );
                self.y += 52.;
            }
            Customize => {
                self.heading("Навигация");
                self.entry(
                    "rectangle.bottomthird.inset.filled",
                    "Вкладки",
                    if s.tabs_above {
                        "Над плеером"
                    } else {
                        "Под плеером"
                    },
                    Preference(Setting::Tabs),
                );
                self.heading("Плеер и медиатека");
                let action = SwipeUp::OPTIONS
                    .iter()
                    .find(|(v, _, _)| *v == db.swipe_up)
                    .map_or("", |(_, _, label)| *label);
                self.entry("arrow.up", "Свайп вверх", action, Go(Swipes));
                self.entry(
                    "photo",
                    "Обложка",
                    if s.immersive {
                        "Крупная"
                    } else {
                        "Классическая"
                    },
                    Preference(Setting::CoverStyle),
                );
                self.switch("Карточки треков", s.cards, Setting::Cards);
                self.entry("list.bullet", "Очередь", "", Go(Queue));
                self.heading("Тексты песен");
                self.switch("Кинетический текст песен", !s.static_text, Setting::Kinetic);
                self.switch("Текст на главном экране", !s.hide_home, Setting::HomeLyrics);
                self.switch("Текст под обложкой", !s.hide_inline, Setting::InlineLyrics);
            }
            Playback => {
                self.heading("Звук");
                if let Some(id) = db.queue.current() {
                    self.entry("slider.vertical.3", "Звук трека", "", Go(Sound(id.into())))
                }
                self.entry("moon.zzz", "Таймер сна", "", Go(Timer));
                self.heading("Поток и офлайн");
                self.switch(
                    "Скачивать новые лайки",
                    s.auto_download,
                    Setting::AutoDownload,
                );
                self.entry(
                    "arrow.down.to.line",
                    "Офлайн",
                    &db.downloads.len().to_string(),
                    Go(Downloads),
                );
                self.heading("Воспроизведение");
                let buffer = if s.buffer == 0 {
                    "Авто".into()
                } else {
                    format!("{} с", s.buffer)
                };
                self.entry(
                    "waveform",
                    "Буфер потока",
                    &buffer,
                    Preference(Setting::Buffer),
                );
                self.caption("Применится со следующего трека");
                self.entry("arrow.clockwise", "Обновить медиатеку", "", Refresh);
            }
            _ => {
                self.heading("Nightwell Music");
                self.caption("Nightwell Music 1.3.11 (126) · Rust · iOS 17+");
            }
        }
    }
    fn glass_row(&mut self,icon:&'static str,title:&str,action:Action,height:f64){
        let y=self.y;let w=self.w;let f=[18.,y,w-36.,height];
        self.panel(f,18.,0xffffff26,0xffffff38);
        self.symbol([32.,y,32.,height],icon,20.,WHITE);
        self.text([70.,y+4.,w-120.,height-8.],title,15.,0.22,WHITE);
        if !matches!(action,Logout){self.symbol([w-48.,y,23.,height],"chevron.right",15.,SOFT);}
        self.tap(f,action,title);self.y+=height+10.;
    }
    pub(super) fn services(&mut self){
        let w=self.w;let y=self.y;
        self.symbol([18.,y,32.,36.],"wifi",20.,if self.m.connected{0x52ed88ff}else{DIM});
        self.text([52.,y,w-72.,36.],if self.m.connected{"API доступен. Подключено"}else{"Нет подключения к API"},14.,0.2,SOFT);
        self.y+=48.;
        self.glass_row("person.2.wave.2","Слушать вместе",Go(Together),48.);
        self.glass_row("square.and.arrow.down","Перенос плейлистов",Go(Transfer),48.);
        self.glass_row("envelope","Обращения и поддержка",Go(Support),48.);
    }
    pub(super) fn profile(&mut self) {
        let w = self.w;
        let y = self.y + 8.;
        self.panel([18., y, w - 36., 226.], 25., 0xffffff26, 0xffffff38);
        self.symbol([34., y + 12., 25., 26.], "person.crop.circle", 19., WHITE);
        self.text([68., y + 12., w - 110., 26.], "Профиль", 18., 0.3, WHITE);
        self.node([35., y + 50., 58., 58.], Item::Avatar);
        let f = [105., y + 56., (w - 140.).min(193.), 36.];
        self.panel(f, 15., GLASS, 0xffffff1c);
        self.symbol([110., y + 56., 31., 36.], "photo.badge.plus", 16., WHITE);
        self.text(
            [145., y + 56., f[2] - 46., 36.],
            "Изменить аватар",
            14.,
            0.2,
            WHITE,
        );
        self.tap(f, PickAvatar, "Изменить аватар");
        self.panel([35., y + 120., w - 70., 48.], 14., GLASS, 0xffffff17);
        self.node(
            [46., y + 120., w - 92., 48.],
            Item::Input(
                "Ник, от 2 до 32 символов",
                self.m.db.nickname.clone(),
                false,
            ),
        );
        let f = [35., y + 174., 152., 36.];
        self.panel(f, 15., GLASS, 0xffffff18);
        self.center(f, "Сохранить ник", 15., 0.3, WHITE);
        self.tap(f, SaveNickname, "Сохранить ник");
        self.y=y+236.;
        self.glass_row("person.2","Устройства и семья",Go(Devices),44.);
        self.glass_row("square.grid.2x2","Виджеты",Go(Widgets),44.);
        self.glass_row("chart.bar","Music Identity",Go(Identity),44.);
        let active=self.m.db.session.browse.premium_until.max(self.m.db.session.browse.family_until)>std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        self.glass_row("star.fill",if active{"Nightwell Premium ·\nПодписка активна"}else{"Nightwell Premium"},Go(Premium),62.);
        if !self.m.busy{self.glass_row("rectangle.portrait.and.arrow.right","Выйти из аккаунта",Logout,44.);}
    }
    pub(super) fn account_details(&mut self) {
        let db = self.m.db;
        if *self.m.page == Devices {
            let d = &db.session.devices;
            let f = &db.session.family;
            self.heading("Устройства");
            if let Some(devices) = d["devices"].as_array() {
                for device in devices {
                    let name = device["name"].as_str().unwrap_or("Устройство");
                    let text = if device["current"] == true {
                        format!("{name} · Это устройство")
                    } else if device["blocked"] == true {
                        format!("{name} · Заблокировано")
                    } else {
                        name.into()
                    };
                    self.caption(&text);
                    if let Some(id) = crate::api::removable_device(device) {
                        if self.m.connected && db.session.device_removing.is_none() {
                            self.entry("trash", "Отключить", "", AskRemoveDevice(id.into()));
                        } else if db.session.device_removing.as_deref() == Some(id) {
                            self.caption("Отключение устройства");
                        }
                    }
                    if crate::api::removable_device(device).is_some_and(|id| db.session.device_confirmation.as_deref() == Some(id)) {
                        self.caption(&format!("Отключить «{name}»? На нём потребуется снова войти."));
                        if let Some(id) = crate::api::removable_device(device) {
                            self.primary("Отключить", ConfirmRemoveDevice(id.into()));
                        }
                        self.entry("xmark", "Отмена", "", CancelRemoveDevice);
                    }
                }
                if let Some(limit) = d["limit"].as_u64() {
                    self.caption(&format!("Занято {} из {limit}", devices.len()))
                }
            } else {
                self.caption("Нет данных об устройствах")
            }
            if self.m.connected && db.session.device_removing.is_none() {
                self.entry("arrow.clockwise", "Обновить устройства", "", RefreshDevices);
            }
            use crate::api::FamilyAction as F;
            self.heading("Семейный Premium");
            if f.is_null() {
                self.caption("Нет данных о семье");
            } else {
                self.caption(if f["access"]["premium"] == true {
                    if f["access"]["source"] == "family" { "Premium через семью" } else { "Premium активен" }
                } else { "Семейный Premium не активен" });
                if let Some(members) = f["family"]["members"].as_array() {
                    self.caption(&format!("Участники · {} из 3", members.len()));
                    for member in members {
                        if let Some(id) = member["account_id"].as_str() {
                            self.caption(&format!("{} · {}", id, if member["role"] == "owner" { "Владелец" } else { "Участник" }));
                            let action = F::RemoveMember(id.into());
                            if self.m.connected && !db.session.family_busy && action.allowed(f) {
                                self.entry("person.crop.circle.badge.minus", action.title(), "", FamilyTask(action));
                            }
                        }
                    }
                    if f["family"]["role"] == "owner" {
                        self.caption(&format!("Свободных приглашений: {}", f["family"]["available_invites"].as_u64().unwrap_or(0)));
                        if let Some(invites) = f["family"]["pending_invites"].as_array() {
                            for invite in invites {
                                if let Some(id) = invite["id"].as_str() {
                                    let action = F::Revoke(id.into());
                                    if self.m.connected && !db.session.family_busy && action.allowed(f) {
                                        self.entry("envelope", action.title(), "", FamilyTask(action));
                                    }
                                }
                            }
                        }
                    }
                } else {
                    self.caption("Нет семейной группы");
                }
                if db.session.family_busy {
                    self.caption("Обновляем семейный доступ…");
                } else if self.m.connected {
                    if let Some(action) = db.session.family_confirmation.clone() {
                        if action.allowed(f) {
                            self.heading(action.title());
                            let note = match &action {
                                F::Dissolve => "Все приглашённые участники потеряют семейный Premium.",
                                F::Leave => "Ты потеряешь семейный Premium.",
                                F::RemoveMember(id) => {
                                    self.caption(id);
                                    "Участник потеряет семейный Premium."
                                }
                                _ => "По этому приглашению больше нельзя будет вступить в семью.",
                            };
                            self.caption(note);
                            self.primary("Подтвердить", ConfirmFamily(action));
                            self.entry("xmark", "Отмена", "", CancelFamily);
                        }
                    } else {
                        for (action, icon) in [
                            (F::CreateInvite, "person.badge.plus"),
                            (F::Leave, "rectangle.portrait.and.arrow.right"),
                            (F::Dissolve, "person.2.slash"),
                        ] {
                            if action.allowed(f) {
                                self.entry(icon, action.title(), "", FamilyTask(action));
                            }
                        }
                        if db.session.family_invite.is_some() {
                            self.entry("square.and.arrow.up", "Поделиться приглашением", "", ShareFamilyInvite);
                        }
                        if F::Accept.allowed(f) {
                            self.heading("Присоединиться по приглашению");
                            self.field("link", "Ссылка или код приглашения", "", false, None);
                            self.primary("Принять приглашение", FamilyTask(F::Accept));
                        }
                    }
                }
            }
        }
    }
    pub(super) fn daily(&mut self) {
        let db = self.m.db;
        let w = self.w;
        self.heading("Подборки дня");
        self.icon(
            [w - 62., self.y - 48., 44., 44.],
            "arrow.clockwise",
            18.,
            WHITE,
            RefreshDaily,
            "Обновить подборки",
        );
        if db.session.loading_daily {
            self.caption("Загружаем подборки…")
        } else if db.daily.playlists.is_empty() {
            self.caption("Пока нет доступных подборок")
        } else {
            self.caption(&db.daily.date)
        }
        for p in &db.daily.playlists {
            let y = self.y;
            self.panel([18., y, w - 36., 74.], 20., GLASS, 0xffffff29);
            self.symbol([30., y, 32., 74.], "waveform", 20., WHITE);
            self.text([73., y + 12., w - 176., 26.], &p.name, 15., 0.3, WHITE);
            self.text(
                [73., y + 39., w - 176., 21.],
                format!("Треков · {}", p.ids.len()),
                13.,
                0.,
                SOFT,
            );
            self.symbol([w - 98., y, 24., 74.], "chevron.right", 12., SOFT);
            self.tap([18., y, w - 90., 74.], Go(Selection(p.id.clone())), &p.name);
            self.icon(
                [w - 72., y, 54., 74.],
                if p.saved { "heart.fill" } else { "heart" },
                20.,
                if p.saved { PINK } else { SOFT },
                SaveSelection(p.id.clone()),
                if p.saved {
                    "Убрать сохранённую подборку"
                } else {
                    "Сохранить в плейлисты"
                },
            );
            self.y += 84.;
        }
    }
    pub(super) fn smart(&mut self) {
        for rule in &self.m.db.session.smart {
            self.entry("waveform.path", &rule.name, "", Go(Rule(rule.id.clone())))
        }
        if self.m.connected {
            self.heading("Новый плейлист");
            let label =
                ["Избранное", "Недавние", "Не слушал 14 дней"][self.m.db.session.smart_kind % 3];
            self.entry("list.bullet", "Состав", label, SmartKind);
            self.field("plus", "Название", "", false, Some(CreateRule));
        } else {
            self.caption("Для этого раздела нужна сеть")
        }
    }
    pub(super) fn cards(&mut self, first: usize, end: usize) {
        let width = (self.w - 50.) / 2.;
        for i in first..end {
            let x = 18. + (i - first).rem_euclid(2) as f64 * (width + 14.);
            let id = &self.m.ids[i];
            let (title, artist) = self.names(id);
            self.cover([x, self.y, width, width], id, 18.);
            self.tap([x, self.y, width, width], Play(i), &title);
            self.text(
                [x, self.y + width + 4., width - 44., 22.],
                title,
                14.,
                0.3,
                WHITE,
            );
            self.text(
                [x, self.y + width + 26., width - 44., 20.],
                artist,
                12.,
                0.,
                SOFT,
            );
            self.icon(
                [x + width - 44., self.y + width + 2., 44., 44.],
                "ellipsis",
                16.,
                WHITE,
                Go(Track(id.clone())),
                "Действия с треком",
            );
            if (i - first) % 2 == 1 || i + 1 == end {
                self.y += width + 58.
            }
        }
    }
}

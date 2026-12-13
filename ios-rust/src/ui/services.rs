use super::*;
use crate::preferences::Slider;
impl Draw<'_> {
    fn sheet_row(&mut self, icon: &'static str, name: &str, a: Action, h: f64) {
        let w = self.w;
        let y = self.y;
        let services = *self.m.page == Services;
        let inset = if services { 19. } else { 18. };
        let f = [inset, self.y, w - 2. * inset, h];
        self.panel(
            f,
            if h > 50. { 24. } else { 19. },
            if services { 0xffffff24 } else { 0xffffff22 },
            if services { 0xffffff4a } else { 0xffffff36 },
        );
        self.symbol(
            [if services { 34. } else { 30. }, y, 25., h],
            icon,
            if services { 18. } else { 16. },
            WHITE,
        );
        self.text(
            [
                if services { 73. } else { 68. },
                y,
                w - if services { 126. } else { 120. },
                h,
            ],
            name,
            15.,
            0.22,
            WHITE,
        );
        if !matches!(a, Logout) {
            self.symbol(
                [if services { w - 48. } else { w - 49. }, y, 20., h],
                "chevron.right",
                if services { 11. } else { 13. },
                if services { 0xffffff62 } else { WHITE },
            )
        }
        self.tap(f, a, name);
        self.y += h + if *self.m.page == Services { 8. } else { 10. };
    }
    pub(super) fn profile(&mut self) {
        let w = self.w;
        let y = self.y + 8.;
        self.panel([18., y, w - 36., 225.], 26., 0xffffff22, 0xffffff30);
        self.symbol(
            [35., y + 11., 22., 29.],
            "person.crop.circle.fill",
            19.,
            0xffffffce,
        );
        self.text([68., y + 11., w - 110., 29.], "Профиль", 18., 0.3, WHITE);
        self.node([35., y + 49., 58., 58.], Item::Avatar);
        let f = [105., y + 60., (w - 140.).min(171.), 36.];
        self.panel(f, 14., 0xffffff1c, 0xffffff44);
        self.symbol([114., f[1], 28., 36.], "photo.badge.plus", 14., WHITE);
        self.text(
            [145., f[1], f[2] - 49., 36.],
            "Изменить аватар",
            14.,
            0.2,
            WHITE,
        );
        self.tap(f, PickAvatar, "Изменить аватар");
        self.panel([35., y + 118., w - 70., 46.], 14., GLASS, 0xffffff3c);
        self.node(
            [47., y + 118., w - 94., 46.],
            Item::Input(
                "Ник, от 2 до 32 символов",
                self.m
                    .db
                    .session
                    .services
                    .nickname_draft
                    .clone()
                    .unwrap_or_else(|| self.m.db.nickname.clone()),
                false,
            ),
        );
        let f = [35., y + 175., 138., 36.];

        self.tap(f, SaveNickname, "Сохранить ник");
        self.y = y + 236.;
        self.sheet_row("person.2", "Устройства и семья", Go(Devices), 44.);
        self.sheet_row("square.grid.2x2", "Виджеты", Go(Widgets), 44.);
        self.sheet_row("chart.bar", "Music Identity", Go(Identity), 44.);
        let b = &self.m.db.session.browse;
        let active = b.premium_until.max(b.family_until) > self.m.db.session.services.now;
        self.sheet_row(
            "star.fill",
            if active {
                "Nightwell Premium ·\nПодписка активна"
            } else {
                "Nightwell Premium"
            },
            Go(Subscription),
            if active { 62. } else { 44. },
        );
        if !self.m.busy {
            self.sheet_row(
                "rectangle.portrait.and.arrow.right",
                "Выйти из аккаунта",
                Logout,
                44.,
            )
        }
    }
    fn widget_group(&mut self, title: &str, body: impl FnOnce(&mut Self)) {
        let i = self.n.len();
        let y = self.y;
        self.panel([20., y, self.w - 40., 0.], 20., 0xffffff0c, 0);
        self.y += 16.;
        self.text([37., self.y, self.w - 74., 24.], title, 17., 0.3, WHITE);
        self.y += 35.;
        self.w -= 34.;
        body(self);
        self.w += 34.;
        for (f, _) in &mut self.n[i + 2..] {
            f[0] += 17.
        }
        self.n[i].0[3] = self.y - y + 4.;
        self.y += 24.;
    }
    pub(super) fn services(&mut self) {
        let db = self.m.db;
        let w = self.w;
        let s = &db.session.services;
        match self.m.page {
            Services => {
                self.y += 2.;
                self.symbol(
                    [17., self.y, 26., 36.],
                    if self.m.connected {
                        "wifi"
                    } else {
                        "wifi.slash"
                    },
                    15.,
                    if self.m.connected { 0x49e880ff } else { DIM },
                );
                self.text(
                    [52., self.y, w - 72., 36.],
                    if self.m.connected {
                        "API доступен. Подключено"
                    } else {
                        "Нет подключения"
                    },
                    14.,
                    0.23,
                    0xffffffdd,
                );
                self.y += 46.;
                if db.settings.menu_navigation {
                    for (icon, title, page) in [
                        ("house", "Главная", Home),
                        ("magnifyingglass", "Поиск", Search),
                        ("square.stack", "Медиатека", Library),
                        ("star", "Nightwell Premium", Subscription),
                        ("gearshape", "Настройки", Menu),
                        ("person.2", "Устройства и семья", Devices),
                    ] {
                        self.sheet_row(icon, title, Go(page), 46.)
                    }
                }
                for (icon, title, page) in [
                    ("person.2.wave.2", "Слушать вместе", Together),
                    ("square.and.arrow.down", "Перенос плейлистов", TransferList),
                    ("envelope", "Обращения и поддержка", Support),
                ] {
                    self.sheet_row(icon, title, Go(page), 46.5)
                }
                if db.settings.menu_navigation {
                    self.sheet_row("person.crop.circle", "Профиль", Go(Account), 46.)
                }
            }
            Widgets => {
                self.y += 17.;
                self.symbol([20., self.y, 29., 35.], "square.grid.2x2", 23., WHITE);
                self.text(
                    [57., self.y, w - 77., 35.],
                    "Виджеты Nightwell Music",
                    if w < 375. { 20. } else { 25. },
                    0.4,
                    WHITE,
                );
                self.y += 52.;
                self.widget_group("Подключить виджет", |d| {
                    d.note("Добавь виджет «Сейчас играет» и нажми на него. Nightwell Music откроет это окно с уже вставленным кодом. Можно также ввести код вручную.",15.,4);
                    let width = d.w - 40.;
                    d.panel([20.,d.y,width,48.],14.,0xffffff12,0);
                    d.node([33.,d.y,width-26.,48.],Item::Input("XXXX-XXXX-XXXX-XXXX",s.widget_draft.clone(),false));
                    d.y+=62.;
                    d.tap([20.,d.y,width,52.],WidgetClaim,if s.widget_busy {"Подождите…"} else {"Подключить"});
                    d.y+=65.;
                    d.note("Код действует 15 минут. Сам ключ доступа остаётся внутри виджета и не отображается.",12.,2);
                });
                self.widget_group("Диагностика",|d|{
                    d.note(if s.widget_message.is_empty(){"В этой сборке нет расширения WidgetKit."}else{&s.widget_message},15.,1);
                    let f = [20.,d.y-6.,(d.w-40.).min(263.),44.];
                    d.panel([f[0],f[1]+4.,f[2],36.],18.,0xffffff3e,0);
                    d.symbol([29.,f[1],24.,44.],"arrow.clockwise",16.,WHITE);
                    d.text([58.,f[1],f[2]-47.,44.],"Обновить данные виджета",16.,0.,WHITE);
                    if !s.widget_busy { d.tap(f,WidgetRefresh,"Обновить данные виджета"); }
                    d.y=f[1]+51.;
                    d.note("iOS сама выбирает момент перерисовки виджета. Запрос обновления не гарантирует мгновенную смену трека.",12.,3)
                });
                self.widget_group("Управление доступом",|d|{
                    d.note("Виджет получает только название трека, исполнителя, состояние воспроизведения и обложку.",12.,3);
                    let f = [20., d.y, d.w-40.,44.];
                    d.symbol([20.,d.y,24.,44.],"xmark.shield",16.,0xff6767ff);
                    d.text([51.,d.y,d.w-71.,44.],"Отключить все привязанные виджеты",15.,0.,0xff6767ff);
                    if !s.widget_busy {d.tap(f,Go(RevokeWidgets),"Отключить все привязанные виджеты");}
                    d.y+=50.;
                });
            }
            RevokeWidgets => {
                self.note(
                    "Все подключённые виджеты потеряют доступ к данным аккаунта.",
                    15.,
                    2,
                );
                self.primary("Отозвать доступ", WidgetRevoke);
                self.entry("xmark", "Отмена", "", Back)
            }
            Subscription => {
                let active = db
                    .session
                    .browse
                    .premium_until
                    .max(db.session.browse.family_until)
                    > s.now;
                self.symbol(
                    [(w - 58.) / 2., self.y + 16., 58., 58.],
                    if active {
                        "checkmark.circle.fill"
                    } else {
                        "star.fill"
                    },
                    52.,
                    if active { 0x46df75ff } else { 0xffd26aff },
                );
                self.y += 84.;
                self.center(
                    [12., self.y, w - 24., 36.],
                    if active {
                        "Подписка активна"
                    } else {
                        "Nightwell Premium"
                    },
                    25.,
                    0.4,
                    WHITE,
                );
                self.y += 36.;
                self.center(
                    [12., self.y, w - 24., 26.],
                    if active && !s.expiry.is_empty() {
                        &s.expiry
                    } else if active {
                        "Premium активен"
                    } else {
                        "Нет активной подписки"
                    },
                    16.,
                    0.,
                    SOFT,
                );
                self.y += 38.;
                let features = [22., self.y, w - 44., 46.];
                self.panel(features, 23., 0xffffff29, 0xffffff36);
                self.symbol([36., self.y, 24., 46.], "square.grid.2x2", 15., WHITE);
                self.text(
                    [66., self.y, w - 108., 46.],
                    "Функции Premium",
                    16.,
                    0.1,
                    WHITE,
                );
                self.tap(features, Go(Features), "Функции Premium");
                self.y += 62.;
                self.panel([22., self.y, w - 44., 105.], 24., 0xffffff1f, 0xffffff30);
                self.center(
                    [46., self.y + 9., w - 92., 44.],
                    match s.renewal {
                        Some(true) => "Автопродление включено",
                        Some(false) => "Нет подтверждённой подписки с автопродлением",
                        None => "Статус автопродления не получен",
                    },
                    14.,
                    0.,
                    SOFT,
                );
                let width = (w - 72.).min(249.);
                let f = [(w - width) * 0.5, self.y + 59., width, 33.];
                self.panel(f, 16.5, 0xffffff26, 0);
                self.center(f, "Управление на сайте Nightwell", 14., 0.15, WHITE);
                self.tap(
                    [f[0], self.y + 54., width, 44.],
                    ManagePremium,
                    "Управление подпиской",
                );
                self.y += 99.;
                let f = [20., self.y, w - 40., 44.];
                self.center(f, "Обновить статус", 16., 0., 0x159dffff);
                self.tap(f, PremiumRefresh, "Обновить статус");
                self.y += 44.;
            }
            Features => {
                self.entry("chart.bar", "Music Identity", "", Go(Identity));
                self.entry("person.2", "Семейный Premium", "", Go(Devices));
                self.entry("waveform", "Умные плейлисты", "", Go(Smart));
            }
            Equalizer => {
                for (i, hz) in crate::personal::BANDS.iter().enumerate() {
                    self.adjust(Slider::Band(i), &format!("{hz} Гц"))
                }
                self.primary("Применить", GlobalSound);
            }
            TransferList => {
                use crate::transfer::{Command as C, Mode};
                let d = &db.transfer;
                let p = &s.import;
                if p.busy || p.saving {
                    self.heading(if p.saving {
                        "Сохраняем плейлист…"
                    } else {
                        "Перенести музыку"
                    });
                    self.note(&p.progress, 15., 3);
                    if !p.saving {
                        self.primary("Остановить", TransferCommand(C::Stop))
                    }
                    return;
                }
                if let Some(i) = p.manual {
                    self.heading("Найти вручную");
                    if let Some(row) = d.items.get(i) {
                        self.note(&row.original.display(), 16., 3);
                    }
                    self.field(
                        "magnifyingglass",
                        "Трек или исполнитель",
                        &p.query,
                        false,
                        Some(TransferCommand(C::Lookup(false))),
                    );
                    self.entry(
                        "music.note.list",
                        "В каталоге",
                        "",
                        TransferCommand(C::Lookup(false)),
                    );
                    self.entry(
                        "globe",
                        "В источниках",
                        "",
                        TransferCommand(C::Lookup(true)),
                    );
                    self.entry(
                        "forward.end",
                        "Пропустить этот трек",
                        "",
                        TransferCommand(C::Skip),
                    );
                    self.entry("xmark", "Закрыть", "", TransferCommand(C::Close));
                    self.note(&p.progress, 14., 2);
                    for (n, t) in p.choices.iter().enumerate() {
                        self.entry(
                            "plus.circle",
                            &t.title,
                            &t.artist,
                            TransferCommand(C::Choose(n)),
                        );
                    }
                    return;
                }
                self.heading("Перенести музыку");
                self.note("Сопоставление выполняется на iPhone. Поиск недостающих треков в источниках запускается отдельно.",15.,3);
                if d.editable() {
                    self.field(
                        "music.note.list",
                        "Название плейлиста",
                        &d.name,
                        false,
                        None,
                    );
                    self.caption("Способ переноса");
                    self.segments(
                        &["Обычный", "С нейросетью"],
                        usize::from(d.neural),
                        |i| TransferCommand(C::Neural(i)),
                    );
                    self.note(if d.neural{"Локальная модель учитывает опечатки, написание имён, версию и длительность."}else{"Быстрый локальный поиск совпадений. Меньше расходует заряд."},13.,3);
                    self.segments(
                        &["Точный", "Умный", "Максимальный"],
                        match d.mode {
                            Mode::Safe => 0,
                            Mode::Balanced => 1,
                            Mode::Wide => 2,
                        },
                        |i| TransferCommand(C::Mode(i)),
                    );
                    self.entry(
                        "doc.badge.plus",
                        if p.file.is_empty() {
                            "Выбрать JSON, CSV или TXT"
                        } else {
                            &p.file
                        },
                        "",
                        ImportList,
                    );
                    self.note("До 1 МБ и 1000 треков. Для TXT укажи по одному треку на строку в формате «Артист — Название».",13.,3);
                    if !p.rows.is_empty() {
                        self.primary("Найти треки", TransferCommand(C::Start))
                    }
                }
                if !p.progress.is_empty() {
                    self.note(&p.progress, 15., 3)
                }
                if !d.items.is_empty() {
                    let count = d.items.iter().filter(|i| i.hit.id.is_some()).count();
                    self.caption(&format!("Найдено {count} из {}", d.items.len()));
                    if let Some(id) = &d.playlist {
                        self.entry(
                            "music.note.list",
                            "Открыть плейлист",
                            &format!("Добавлено {}", d.saved.len()),
                            Go(Page::List(id.clone())),
                        );
                    } else {
                        if d.frozen.is_none() && d.items.iter().any(|i| i.retryable()) {
                            self.entry(
                                "globe",
                                "Повторить ненайденные",
                                "До 10 треков",
                                TransferCommand(C::Retry),
                            )
                        }
                        if count > 0 {
                            self.primary(
                                if d.frozen.is_some() {
                                    "Повторить сохранение"
                                } else {
                                    "Сохранить плейлист"
                                },
                                TransferCommand(C::Save),
                            )
                        }
                    }
                    if d.editable() {
                        for (i, item) in d
                            .items
                            .iter()
                            .enumerate()
                            .filter(|(_, r)| r.hit.id.is_none())
                        {
                            self.note(item.reason(), 13., 2);
                            self.entry(
                                "magnifyingglass",
                                &item.original.title,
                                &item.original.artist,
                                TransferCommand(C::Manual(i)),
                            );
                        }
                    }
                }
                if !self.m.ids.is_empty() {
                    self.tracks(0, self.m.ids.len(), false)
                }
                if !db.imports.is_empty() {
                    self.heading("История переносов");
                    for entry in &db.imports {
                        let count = format!("{} из {}", entry.matched, entry.total);
                        if let Some(id) = &entry.playlist {
                            self.entry(
                                "music.note.list",
                                &entry.name,
                                &count,
                                Go(Page::List(id.clone())),
                            )
                        } else {
                            self.caption(&format!("{} · {count}", entry.name))
                        }
                    }
                }
            }
            Together => {
                if s.room.is_empty() {
                    self.heading("Слушать вместе");
                    self.note("Создай комнату или введи код приглашения.", 15., 2);
                    self.primary("Создать комнату", Room(true));
                    self.field("person.2", "Ссылка или код комнаты", "", false, None);
                    self.primary("Присоединиться", Room(false))
                } else {
                    self.heading(&format!("Участники · {}", s.members));
                    self.caption(&s.room);
                    self.entry(
                        "square.and.arrow.up",
                        "Поделиться приглашением",
                        "",
                        InviteRoom,
                    );
                    if let Some(id) = db.queue.current() {
                        let (t, a) = self.names(id);
                        self.caption(&format!("{t} · {a}"));
                        self.entry("music.note", "Включить текущий трек", "", SendToRoom)
                    }
                    let width = (w - 40.) / 3.;
                    for (i, (key, icon)) in [
                        ("previous", "backward.end.fill"),
                        if s.playing {
                            ("pause", "pause.fill")
                        } else {
                            ("play", "play.fill")
                        },
                        ("next", "forward.end.fill"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        self.icon(
                            [20. + i as f64 * width, self.y, width, 50.],
                            icon,
                            22.,
                            WHITE,
                            RoomCommand(key),
                            key,
                        )
                    }
                    self.y += 68.;
                    self.entry(
                        "rectangle.portrait.and.arrow.right",
                        "Выйти из комнаты",
                        "",
                        LeaveRoom,
                    )
                }
            }
            _ => {}
        }
    }
}

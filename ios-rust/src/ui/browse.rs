use super::{screens::count, *};
impl Draw<'_> {
    fn mosaic(&mut self, frame: Frame, ids: &[String]) {
        let [x, y, s, _] = frame;
        if ids.len() >= 4 {
            let half = (s - 2.) / 2.;
            for (i, id) in ids.iter().take(4).enumerate() {
                self.cover(
                    [
                        x + (i % 2) as f64 * (half + 2.),
                        y + (i / 2) as f64 * (half + 2.),
                        half,
                        half,
                    ],
                    id,
                    s * 0.07,
                )
            }
        } else if let Some(id) = ids.first() {
            self.cover(frame, id, s * 0.16)
        } else {
            self.panel(frame, s * 0.2, PANEL, 0xffffff18);
            self.symbol(frame, "music.note.list", s * 0.4, SOFT)
        }
    }
    pub(super) fn playlists(&mut self) {
        let w = self.w;
        let db = self.m.db;
        let lists = db.browse.playlists(&db.lists);
        if *self.m.page == Lists {
            self.text([20., self.y, w - 40., 44.], "Плейлисты", 30., 0.4, WHITE);
            self.y += 46.;
            self.text(
                [20., self.y, w - 90., 44.],
                format!("Всего · {}", lists.len()),
                15.,
                0.,
                SOFT,
            );
            self.icon(
                [w - 60., self.y, 44., 44.],
                "arrow.up.arrow.down",
                17.,
                WHITE,
                SortMenu,
                "Сортировка плейлистов",
            );
            self.y += 50.;
        }
        if lists.is_empty() {
            self.caption("Плейлистов пока нет");
            if self.m.connected {
                self.primary("Создать плейлист", Go(Editor(None, false)))
            }
        }
        for p in lists {
            let ids = db.contents.get(&p.id);
            let f = [20., self.y + 8., 44., 44.];
            self.mosaic(f, ids.map_or(&[], Vec::as_slice));
            let pin = db.browse.pins.contains(&p.id);
            let x = if pin { 99. } else { 77. };
            if pin {
                self.symbol([73., self.y, 24., 60.], "pin.fill", 13., db.theme.accent())
            }
            self.text(
                [
                    x,
                    self.y + if ids.is_some() { 7. } else { 17. },
                    w - x - 66.,
                    26.,
                ],
                &p.name,
                16.,
                0.28,
                WHITE,
            );
            if let Some(ids) = ids {
                self.text(
                    [x, self.y + 32., w - x - 66., 20.],
                    count(ids.len()),
                    13.,
                    0.,
                    SOFT,
                )
            }
            if let Add(id) = self.m.page {
                self.symbol([w - 60., self.y, 44., 60.], "plus.circle", 19., WHITE);
                self.tap(
                    [16., self.y, w - 32., 60.],
                    Change(p.id.clone(), id.clone(), true),
                    &p.name,
                )
            } else {
                self.tap([16., self.y, w - 76., 60.], Go(List(p.id.clone())), &p.name);
                self.icon(
                    [w - 60., self.y, 44., 60.],
                    "ellipsis",
                    18.,
                    WHITE,
                    CollectionMenu(Some(p.id.clone())),
                    "Действия с плейлистом",
                )
            }
            self.y += 68.;
        }
    }
    pub(super) fn editor(&mut self, id: Option<&str>, delete: bool) {
        let name = self
            .m
            .db
            .lists
            .iter()
            .find(|p| Some(p.id.as_str()) == id)
            .map_or("", |p| p.name.as_str());
        self.y += 12.;
        if let Some(id) = id.filter(|_| delete) {
            self.heading(name);
            self.caption("Плейлист будет удалён из аккаунта на всех устройствах.");
            let f = [18., self.y, self.w - 36., 48.];
            self.panel(f, 24., 0xff315628, 0);
            self.center(f, "Удалить плейлист", 16., 0.32, PINK);
            self.tap(f, ConfirmDelete(id.into()), "Удалить плейлист");
            self.y += 62.;
        } else {
            self.field("music.note.list", "Название плейлиста", name, false, None);
            self.primary(
                if id.is_some() {
                    "Сохранить"
                } else {
                    "Создать"
                },
                NewList,
            );
        }
        self.entry("xmark", "Отмена", "", Back);
        self.y += 220.;
    }
    pub(super) fn collection(&mut self) {
        let db = self.m.db;
        let w = self.w;
        let state = &db.session.browse;
        let page = self.m.page;
        if *page == Downloads {
            self.offline_header()
        }
        let detailed = matches!(page, Likes | List(_));
        let y = self.y + if detailed && self.h >= 400. { 30. } else { 8. };
        let f = [20., y, if detailed { 94. } else { 96. }, 96.];
        let n = self.m.ids.len();
        if matches!(
            page,
            Likes | History | List(_) | Artist(_) | Selection(_) | Mix(_)
        ) {
            let (title, sub) = match page {
                History => {
                    self.panel(f, 26., PANEL, 0xffffff19);
                    self.symbol(f, "clock.arrow.circlepath", 46., db.theme.accent());
                    ("История", "Недавнее и на повторе".to_owned())
                }
                Likes => {
                    self.node([28., y + 7.5, 78., 81.], Item::FavoriteHeart);
                    ("Избранное", count(db.likes.len()))
                }
                List(id) => {
                    let ids = db.contents.get(id).map_or(&[][..], Vec::as_slice);
                    self.mosaic(f, ids);
                    (
                        db.lists
                            .iter()
                            .find(|p| p.id == *id)
                            .map_or("Плейлист", |p| p.name.as_str()),
                        count(ids.len()),
                    )
                }
                Mix(_) | Selection(_) => {
                    self.mosaic(f, self.m.ids);
                    (page.playback_source(db), count(n))
                }
                Artist(name) => {
                    self.node(f, Item::Portrait(name.clone()));
                    (name.as_str(), count(n))
                }
                _ => unreachable!(),
            };
            if detailed {
                self.text([130., y + 21., w - 150., 33.], title, 25., 0.4, WHITE);
                self.text([130., y + 56., w - 150., 21.], sub, 14., 0., 0xffffff99);
                self.y = y + 109.;
            } else {
                self.text([132., y + 4., w - 150., 59.], title, 25., 0.4, WHITE);
                self.text([132., y + 63., w - 150., 25.], sub, 14., 0., SOFT);
                self.y = y + 112.;
            }
        }
        if *page == History {
            let cell = (w - 40.) / 3.;
            for (i, (days, title)) in [(0, "Недавнее"), (7, "7 дней"), (30, "30 дней")]
                .into_iter()
                .enumerate()
            {
                let f = [20. + i as f64 * cell, self.y, cell, 44.];
                let selected = state.days == days;
                if selected {
                    self.panel(f, 22., (db.theme.accent() & 0xffffff00) | 38, 0)
                }
                self.center(
                    f,
                    title,
                    14.,
                    0.26,
                    if selected { db.theme.accent() } else { SOFT },
                );
                self.tap(f, Period(days), title)
            }
            self.y += 56.;
        }
        let y = self.y;
        for (i, (symbol, a, txt)) in [
            ("play.fill", Play(0), "Слушать"),
            ("shuffle", ShuffleAll, "Перемешать"),
            ("waveform.path", Rhythm(None), "Твой ритм"),
        ]
        .into_iter()
        .enumerate()
        {
            if i == 2 && *page == History {
                break;
            }
            let f = if detailed && i == 0 {
                [20., y, 54., 54.]
            } else if detailed {
                [30. + i as f64 * 54., y + 3., 44., 48.]
            } else {
                [20. + i as f64 * 54., y, 44., 44.]
            };
            if !detailed || i == 0 {
                self.panel(f, f[2] / 2., if i == 0 && n > 0 { WHITE } else { GLASS }, 0);
            }
            let color = if n == 0 {
                DIM
            } else if i == 0 {
                INK
            } else {
                WHITE
            };
            self.symbol(
                f,
                symbol,
                if !detailed {
                    18.
                } else if i == 0 {
                    22.
                } else {
                    21.
                },
                color,
            );
            if n > 0 {
                self.tap(f, a, txt)
            }
        }
        if matches!(page, Likes | List(_) | Downloads) {
            let more = *page != Downloads;
            self.icon(
                [
                    w - if more { 116. } else { 60. },
                    y + if detailed { 5. } else { 0. },
                    44.,
                    44.,
                ],
                "arrow.up.arrow.down",
                17.,
                WHITE,
                SortMenu,
                "Сортировка",
            );
            if more {
                let id = if let List(id) = page {
                    Some(id.clone())
                } else {
                    None
                };
                self.icon(
                    [w - 64., y + 5., 44., 44.],
                    "ellipsis",
                    17.,
                    WHITE,
                    CollectionMenu(id),
                    "Действия",
                )
            }
        }
        self.y += if detailed { 66. } else { 54. };
        self.text(
            [20., self.y, w - 132., 44.],
            if *page == History && state.days != 0 {
                "На повторе"
            } else {
                "Треки"
            },
            if detailed { 17. } else { 21. },
            if detailed { 0.3 } else { 0.38 },
            WHITE,
        );
        let open = state.query.is_some();
        if detailed {
            self.icon(
                [w - 64., self.y, 44., 44.],
                "ellipsis",
                17.,
                WHITE,
                TrackOptions,
                "Варианты воспроизведения",
            );
        }
        if !matches!(page, Likes | List(_)) && state.actions.selected.is_none() {
            self.icon(
                [w - 110., self.y, 44., 44.],
                "checkmark.circle",
                20.,
                WHITE,
                SelectTracks,
                "Выбрать треки",
            )
        }
        self.icon(
            [w - if detailed { 110. } else { 60. }, self.y, 44., 44.],
            if open {
                "xmark.circle.fill"
            } else {
                "magnifyingglass"
            },
            if detailed { 18. } else { 20. },
            WHITE,
            LocalSearch,
            if open {
                "Закрыть поиск"
            } else {
                "Поиск в коллекции"
            },
        );
        self.y += if detailed { 54. } else { 50. };
        if let Some(q) = &state.query {
            self.field(
                "magnifyingglass",
                "Трек, исполнитель или альбом",
                q,
                false,
                Some(ApplySearch),
            )
        }
        self.transfer_status();
        if state.actions.selected.is_some() {
            self.selection_controls()
        }
    }
    pub(super) fn search_screen(&mut self) {
        let w = self.w;
        let q = self.m.query;
        let db = self.m.db;
        self.text([20., self.y, w - 40., 42.], "Поиск", 34., 0.4, WHITE);
        self.y += 55.;
        self.panel([20., self.y, w - 40., 54.], 27., 0xffffff0c, 0xffffff30);
        self.symbol([30., self.y, 40., 54.], "magnifyingglass", 19., 0xffffffda);
        self.node(
            [74., self.y, w - 106., 54.],
            Item::Input("Трек или исполнитель", q.into(), false),
        );
        self.y += 65.;
        if crate::search::blank(q) {
            if !db.browse.recent.is_empty() {
                self.text([20., self.y, w - 140., 44.], "Недавние", 20., 0.35, WHITE);
                let f = [w - 116., self.y, 100., 44.];
                self.center(f, "Очистить", 14., 0.2, SOFT);
                self.tap(f, ClearSearches, "Очистить историю поиска");
                self.y += 46.;
                for s in &db.browse.recent {
                    self.suggestion("clock", s)
                }
            }
            if db.browse.recent.is_empty() {
                self.text(
                    [20., self.y, w - 40., 21.],
                    "Введи название трека или исполнителя",
                    12.,
                    0.,
                    0xffffff8c,
                );
                self.center(
                    [20., self.y + 52., w - 40., 40.],
                    "Здесь пока нет треков",
                    17.,
                    0.,
                    0xffffff8c,
                );
                self.y += 100.;
            }
        } else {
            let (hints, people) = crate::browse::suggestions(db, self.m.ids, q);
            for s in hints {
                self.suggestion("magnifyingglass", &s)
            }
            if !people.is_empty() {
                self.heading("Исполнители");
                let cell = ((w - 36.) / 3.).min(136.);
                let side = (cell - 16.).min(94.);
                for (i, a) in people.into_iter().enumerate() {
                    let x = 18. + cell * i as f64;
                    self.node(
                        [x + (cell - side) / 2., self.y, side, side],
                        Item::Portrait(a.clone()),
                    );
                    self.center(
                        [x + 2., self.y + side + 6., cell - 4., 22.],
                        &a,
                        13.,
                        0.26,
                        WHITE,
                    );
                    self.tap([x, self.y, cell, side + 30.], OpenArtist(a.clone()), a)
                }
                self.y += side + 40.;
            }
            if !self.m.ids.is_empty() {
                self.heading("Треки")
            }
        }
    }
    fn suggestion(&mut self, icon: &'static str, s: &str) {
        self.symbol([18., self.y, 34., 44.], icon, 14., DIM);
        self.text([54., self.y, self.w - 112., 44.], s, 15., 0.14, SOFT);
        self.symbol([self.w - 54., self.y, 34., 44.], "arrow.up.left", 14., DIM);
        self.tap([18., self.y, self.w - 36., 44.], Suggestion(s.into()), s);
        self.y += 44.;
    }
}
impl Draw<'_> {
    fn offline_header(&mut self) {
        let w = self.w;
        let db = self.m.db;
        let p = &db.session.imports;
        self.text([20., self.y, w - 148., 48.], "Офлайн", 31., 0.42, WHITE);
        let f = [w - 124., self.y + 2., 104., 44.];
        self.panel(f, 22., GLASS, 0xffffff22);
        self.symbol(
            [f[0] + 5., f[1], 34., 44.],
            if p.active() { "hourglass" } else { "folder" },
            17.,
            WHITE,
        );
        self.text(
            [f[0] + 40., f[1], 62., 44.],
            if p.active() {
                format!("{}/{}", p.done(), p.total)
            } else {
                "Файлы".into()
            },
            15.,
            0.24,
            WHITE,
        );
        if !p.active() {
            self.tap(f, PickFiles, "Добавить музыку из Файлов")
        }
        self.y += 52.;
        self.caption("Музыка на этом устройстве, доступная без интернета");
        self.y += 8.;
        if p.total > 0 {
            if p.active() {
                let f = [20., self.y, w - 40., 4.];
                self.panel(f, 2., PANEL, 0);
                let progress = f[2] * p.done() as f64 / p.total as f64;
                if progress > 0. {
                    self.panel([20., self.y, progress, 4.], 2., db.theme.accent(), 0)
                }
                self.y += 10.;
                self.caption(&format!(
                    "Импортируем аудио · {} из {}",
                    p.done() + 1,
                    p.total
                ))
            } else {
                let mut summary = format!("Добавлено · {}", p.added);
                if p.skipped > 0 {
                    summary.push_str(&format!("    Уже есть · {}", p.skipped))
                }
                if p.failed > 0 {
                    summary.push_str(&format!("    Ошибок · {}", p.failed))
                }
                self.caption(&summary);
                if p.failed > 0 {
                    self.caption("Проверь формат аудио и свободное место на устройстве.")
                }
            }
        }
        let failures = &db.session.browse.failed_downloads;
        if !failures.is_empty() {
            self.entry(
                "arrow.clockwise",
                "Повторить загрузки",
                &failures.len().to_string(),
                RetryDownloads,
            );
            for (id, why) in failures {
                let (title, _) = self.names(id);
                self.text([20., self.y, w - 92., 23.], title, 15., 0.24, WHITE);
                self.text([20., self.y + 24., w - 92., 36.], why, 12., 0., 0xffb697ff);
                if !self.m.downloading.contains(id) && !db.session.browse.downloads.contains(id) {
                    self.icon(
                        [w - 64., self.y + 6., 44., 44.],
                        "arrow.clockwise",
                        18.,
                        WHITE,
                        Download(id.clone()),
                        "Повторить загрузку",
                    )
                }
                self.y += 66.;
            }
        }
        if !db.damaged.is_empty() {
            let repair = db.repairable();
            self.text(
                [20., self.y, w - 40., 36.],
                format!("Недоступно файлов · {}", db.damaged.len()),
                16.,
                0.3,
                PINK,
            );
            self.y += 38.;
            if !repair.is_empty() {
                self.entry(
                    "arrow.clockwise",
                    "Скачать повторно",
                    &repair.len().to_string(),
                    RepairDownloads,
                )
            }
            if repair.len() < db.damaged.len() {
                self.caption("Добавь личные записи повторно через «Файлы».");
            }
            for id in &db.damaged {
                let (title, artist) = self.names(id);
                let private = crate::offline::local(id);
                let end = if private { w - 64. } else { w - 20. };
                self.text([20., self.y, end - 24., 25.], title, 15., 0.26, WHITE);
                self.text([20., self.y + 24., end - 24., 21.], artist, 13., 0., SOFT);
                if private {
                    self.icon(
                        [w - 64., self.y, 44., 46.],
                        "trash",
                        17.,
                        PINK,
                        Go(RemoveImport(id.clone())),
                        "Удалить запись",
                    )
                }
                self.y += 53.;
            }
            self.y += 10.;
        }
        let bytes: u64 = db
            .downloads
            .iter()
            .filter_map(|id| db.offline_size(id))
            .fold(0, u64::saturating_add);
        let mut detail = count(db.downloads.len());
        if bytes > 0 && db.downloads.iter().all(|id| db.offline_size(id).is_some()) {
            detail.push_str(&format!("   ·   {:.1} МБ", bytes as f64 / 1e6));
        }
        self.text([20., self.y, w - 40., 24.], detail, 14., 0.18, SOFT);
        self.y += 35.;
    }
    pub(super) fn remove_import(&mut self, id: &str) {
        let w = self.w;
        let (title, artist) = self.names(id);
        self.cover([20., self.y, 62., 62.], id, 12.);
        self.text([96., self.y + 5., w - 116., 25.], title, 17., 0.3, WHITE);
        self.text([96., self.y + 31., w - 116., 22.], artist, 14., 0., SOFT);
        self.y += 76.;
        self.caption("Копия исчезнет из Nightwell. Оригинал в «Файлах» останется.");
        self.y += 12.;
        let f = [18., self.y, w - 36., 48.];
        self.panel(f, 24., 0xff315628, 0);
        self.center(f, "Удалить из приложения", 16., 0.3, PINK);
        self.tap(f, ConfirmImportRemoval(id.into()), "Удалить из приложения");
        self.y += 60.;
        self.entry("xmark", "Отмена", "", Back)
    }
}

use super::*;
pub(crate) fn count(n: usize) -> String {
    let suffix = match (n % 100, n % 10) {
        (11..=14, _) => "треков",
        (_, 1) => "трек",
        (_, 2..=4) => "трека",
        _ => "треков",
    };
    format!("{n} {suffix}")
}
impl Draw<'_> {
    pub(super) fn primary(&mut self, label: &str, a: Action) {
        let f = [20., self.y, self.w - 40., 48.];
        self.panel(f, 24., WHITE, 0);
        self.center(f, label, 16., 0.3, INK);
        self.tap(f, a, label);
        self.y += 60.
    }
    pub(super) fn entry(&mut self, icon: &'static str, label: &str, detail: &str, a: Action) {
        let w = self.w;
        let f = [16., self.y, w - 32., 54.];
        self.panel(f, 16., PANEL, 0);
        self.symbol([22., self.y, 42., 54.], icon, 19., WHITE);
        let right = if detail.is_empty() {
            0.
        } else {
            (w * 0.36).min(146.)
        };
        self.text(
            [70., self.y, w - 125. - right, 54.],
            label,
            15.,
            0.16,
            WHITE,
        );
        if !detail.is_empty() {
            self.center([w - 51. - right, self.y, right, 54.], detail, 13., 0., SOFT)
        }
        self.symbol([w - 49., self.y, 28., 54.], "chevron.right", 12., DIM);
        self.tap(f, a, format!("{label} {detail}"));
        self.y += 60.;
    }
    pub(super) fn heading(&mut self, label: &str) {
        self.text([20., self.y, self.w - 40., 44.], label, 21., 0.38, WHITE);
        self.y += 48.;
    }
    pub(super) fn field(
        &mut self,
        icon: &'static str,
        label: &'static str,
        content: &str,
        secret: bool,
        action: Option<Action>,
    ) {
        let w = self.w;
        let search = *self.m.page == Search;
        let height = if search { 54. } else { 50. };
        let pill = [18., self.y, w - 36., height];
        if search && self.m.db.theme != Theme::Terminal {
            self.node(pill, Item::DockGlass(27.));
        } else {
            self.panel(pill, 18., GLASS, 0xffffff25);
        }
        self.symbol([22., self.y, 42., height], icon, if search { 20. } else { 18. }, SOFT);
        let inset = if action.is_some() { 64. } else { 30. };
        self.node(
            [64., self.y, w - 64. - inset, height],
            Item::Input(label, content.into(), secret),
        );
        if let Some(a) = action {
            self.icon(
                [w - 62., self.y + (height - 44.) / 2., 44., 44.],
                "arrow.right.circle.fill",
                24.,
                WHITE,
                a,
                "Отправить",
            )
        }
        self.y += height + 10.;
    }
    pub(super) fn track(&mut self, i: usize, preview: bool) {
        let id = &self.m.ids[i];
        let (name, artist) = self.names(id);
        let w = self.w;
        let y = self.y;
        let active = self.m.db.queue.current() == Some(id);
        let remove = match self.m.page {
            Queue if i > self.m.db.queue.index => Some(Remove(i)),

            _ => None,
        };
        let offline = self.m.db.downloads.contains(id);
        let pending =
            self.m.downloading.contains(id) || self.m.db.session.browse.downloads.contains(id);
        let end = w - 62. - if remove.is_some() { 44. } else { 0. };
        let h = if preview { 72. } else { 68. };
        let size = if preview { 56. } else { 46. };
        let x = 28. + size + 12.;
        let cy = y + h / 2.;
        let f = [16., y, w - 32., h];
        self.panel(
            f,
            18.,
            if active {
                0xffffff17
            } else if preview {
                0
            } else {
                0xffffff0a
            },
            if active { 0xffffff88 } else { 0 },
        );
        self.cover(
            [28., cy - size / 2., size, size],
            id,
            if preview { 9. } else { 12. },
        );
        let text_width = end - x - if offline || pending { 23. } else { 1. };
        self.text(
            [x, cy - 22., text_width, 22.],
            &name,
            if preview { 16. } else { 15. },
            0.25,
            WHITE,
        );
        self.text([x, cy + 2., text_width, 19.], &artist, 13., 0., SOFT);
        if offline || pending {
            self.symbol(
                [end - 21., cy - 12., 21., 24.],
                if crate::offline::local(id) {
                    "folder.fill"
                } else if offline {
                    "arrow.down.circle.fill"
                } else {
                    "clock.arrow.circlepath"
                },
                15.,
                SOFT,
            )
        }
        self.tap(
            [16., y, end - 16., h],
            if active { Toggle } else { Play(i) },
            format!("{name}, {artist}"),
        );
        self.icon(
            [end, y, 44., h],
            "ellipsis",
            18.,
            WHITE,
            Go(Track(id.clone())),
            "Действия с треком",
        );
        if let Some(a) = remove {
            self.icon(
                [end + 44., y, 44., h],
                "minus.circle",
                20.,
                0xff8080ff,
                a,
                "Убрать",
            )
        }
        self.y += h + if preview { 2. } else { 7. };
    }
    fn library(&mut self) {
        let w = self.w;
        let y = self.y;
        let n = self.m.ids.len();
        let compact = self.h < 650.;
        let s = if compact { 72. } else { 84. };
        let header = if compact { 96. } else { 112. };
        self.symbol([20., y + 6., s, s], "heart.fill", s * 0.7, 0xbc85ffff);
        self.text(
            [s + 36., y + 9., w - s - 82., 33.],
            "Избранное",
            22.,
            0.4,
            WHITE,
        );
        self.text(
            [s + 36., y + 43., w - s - 82., 24.],
            count(n),
            15.,
            0.,
            SOFT,
        );
        self.symbol([w - 48., y, 28., s], "chevron.right", 15., DIM);
        self.tap([16., y, w - 32., header], Go(Likes), "Избранное");
        self.y += header;
        for i in 0..n.min(3) {
            self.track(i, true)
        }
        self.y += 12.;
        self.heading("Ещё в медиатеке");
        let db = self.m.db;
        let items = [
            (
                "Плейлисты",
                "music.note.list",
                db.lists.len().to_string(),
                Lists,
            ),
            (
                "Офлайн",
                "arrow.down.to.line",
                count(db.downloads.len()),
                Downloads,
            ),
            ("Подборки дня", "sparkles", "Для тебя".into(), Daily),
            ("Умные плейлисты", "waveform.path", "Для тебя".into(), Smart),
            (
                "История",
                "clock.arrow.circlepath",
                "Недавнее".into(),
                History,
            ),
            (
                "Исполнители",
                "person.2",
                db.artists.names.len().to_string(),
                Artists,
            ),
        ];
        let spacing = 12.;
        let cell = (w - 40. - spacing) / 2.;
        let row_height = if compact { 64. } else { 72. };
        for (i, (label, icon, detail, page)) in items.into_iter().enumerate() {
            let x = 20. + (cell + spacing) * (i % 2) as f64;
            let width = if w < 354. { 36. } else if compact { 44. } else { 48. };
            let f = [x, self.y + (row_height - width) / 2., width, width];
            self.panel(f, 12., 0xffffff0b, 0);
            self.symbol(f, icon, 24., WHITE);
            self.text(
                [x + width + 8., self.y + row_height / 2. - 23., cell - width - 8., 26.],
                label,
                if label.chars().count() > 13 { 12. } else { 14. },
                0.27,
                WHITE,
            );
            self.text(
                [x + width + 8., self.y + row_height / 2. + 5., cell - width - 8., 20.],
                detail,
                12.,
                0.,
                SOFT,
            );
            self.tap([x, self.y, cell, row_height], Go(page), label);
            if i % 2 == 1 {
                self.y += row_height + if compact { 8. } else { 12. };
            }
        }
    }
    fn auth(&mut self) {
        if self.m.signed_in {
            return self.profile();
        }
        self.y += (self.h * 0.1).min(76.);
        self.logo(self.y);
        self.y += 84.;
        if self.m.busy {
            return;
        }
        if self.m.challenge {
            self.heading("Проверь почту");
            self.field("envelope", "Код из письма", "", false, None);
            self.primary("Подтвердить", Code(false));
            self.entry("arrow.clockwise", "Отправить код ещё раз", "", Code(true));
            self.entry("chevron.left", "Вернуться ко входу", "", Cancel);
        } else {
            self.heading("Вход в Nightwell");
            self.field("at", "Электронная почта", "", false, None);
            self.field("lock", "Пароль", "", true, None);
            self.y += 6.;
            self.primary("Войти", Login(false));
            let f = [18., self.y, self.w - 36., 46.];
            self.center(f, "Создать аккаунт", 16., 0.2, WHITE);
            self.tap(f, Login(true), "Создать аккаунт");
            self.y += 60.;
            if !self.m.notice.is_empty() {
                self.entry("arrow.clockwise", "Повторить подключение", "", Refresh)
            }
        }
        self.y += 280.;
    }
    fn lyrics(&mut self, id: &str) {
        let Some(l) = self.m.db.lyrics.get(id) else {
            self.center(
                [0., self.y + 45., self.w, 48.],
                "Текст пока недоступен",
                16.,
                0.,
                SOFT,
            );
            return;
        };
        self.field(
            "magnifyingglass",
            "Найти строку",
            self.m.query,
            false,
            Some(SearchLyrics),
        );
        let query = crate::library::normalized(self.m.query);
        if self.m.db.queue.current() == Some(id) && !l.timed().is_empty() && query.is_empty() {
            self.node([22., self.y, self.w - 44., 76.], Item::LiveLine);
            self.y += 90.
        }
        let lines: Vec<&str> = if let Some(lines) = l.lines.as_ref().filter(|l| !l.is_empty()) {
            lines.iter().map(|l| l.text.as_str()).collect()
        } else {
            l.plain.as_deref().unwrap_or("").lines().collect()
        };
        let start = self.y;
        for (i, line) in lines
            .into_iter()
            .enumerate()
            .filter(|(_, line)| {
                query.is_empty() || crate::library::normalized(line).contains(&query)
            })
            .take(500)
        {
            let rows = (line.chars().count() as f64 * 12. / (self.w - 48.))
                .ceil()
                .max(1.);
            let f = [23., self.y, self.w - 46., rows * 29. + 12.];
            self.text(f, line, 20., 0.35, SOFT);
            if self.m.db.queue.current() == Some(id) {
                if let Some(l) = l.lines.as_ref().and_then(|v| v.get(i)) {
                    self.tap(f, SeekTo(l.time), line)
                }
            }
            self.y += f[3];
        }
        if self.y == start {
            self.center(
                [20., self.y, self.w - 40., 54.],
                "Строки не найдены",
                16.,
                0.15,
                SOFT,
            );
            self.y += 54.;
        }
    }
    pub(super) fn body(&mut self) {
        match self.m.page {
            Account => return self.auth(),
            Home => return self.home(),
            Library => return self.library(),
            Full | Karaoke => return self.full(),
            RepeatCount(_) => {
                self.center(
                    [12., self.y, self.w - 24., 42.],
                    "Включая текущее прослушивание",
                    15.,
                    0.15,
                    SOFT,
                );
                self.y += 48.;
                for n in [2, 3, 4, 5, 10, 15, 20, 50, 99] {
                    self.entry("repeat", &format!("Воспроизвести ×{n}"), "", SetCount(n));
                }
                self.entry("xmark", "Выключить повтор", "", SetCount(0));
                return;
            }
            Track(id) => return self.options(id),
            Replacement(id) => return self.replacement(id),
            Sound(id) | Moments(id) => return self.personal(id),
            Lyrics(id) => return self.lyrics(id),
            Swipes => {
                for (choice, icon, title) in SwipeUp::OPTIONS {
                    self.entry(
                        icon,
                        title,
                        if choice == self.m.db.swipe_up {
                            "✓"
                        } else {
                            ""
                        },
                        SetSwipe(choice),
                    );
                }
                return;
            }
            Themes => {
                for theme in [Theme::Standard, Theme::Vice, Theme::Winter, Theme::Terminal] {
                    let f = [16., self.y, self.w - 32., 74.];
                    self.panel(
                        f,
                        18.,
                        PANEL,
                        if self.m.db.theme == theme {
                            theme.accent()
                        } else {
                            0
                        },
                    );
                    let art = [30., self.y + 13., 48., 48.];
                    self.panel(art, 13., (theme.accent() & 0xffffff00) | 35, 0);
                    self.symbol(
                        art,
                        match theme {
                            Theme::Standard => "moon.stars",
                            Theme::Vice => "sunset",
                            Theme::Winter => "snowflake",
                            Theme::Terminal => "terminal",
                        },
                        23.,
                        theme.accent(),
                    );
                    self.text(
                        [92., self.y, self.w - 155., 74.],
                        theme.name(),
                        17.,
                        0.27,
                        WHITE,
                    );
                    if self.m.db.theme == theme {
                        self.symbol(
                            [self.w - 62., self.y, 40., 74.],
                            "checkmark.circle.fill",
                            22.,
                            theme.accent(),
                        )
                    }
                    self.tap(f, ThemeChoice(theme), theme.name());
                    self.y += 84.;
                }
                return;
            }
            Menu | Customize | Playback | About => return self.settings(),
            Devices => return self.account_details(),
            Identity => return self.identity(),
            Stories(i) => return self.stories(*i),
            StoryPicker => return self.story_picker(),
            Daily => return self.daily(),
            Smart => return self.smart(),
            Timer => return self.timer(),
            RemoveImport(id) => return self.remove_import(id),
            Lists | Add(_) => return self.playlists(),
            Editor(id, delete) => return self.editor(id.as_deref(), *delete),
            Artists => {
                let artists = &self.m.db.artists.names;
                if artists.is_empty() {
                    self.center(
                        [12., self.y + 42., self.w - 24., 32.],
                        "Нет избранных исполнителей",
                        18.,
                        0.3,
                        WHITE,
                    );
                    self.center(
                        [14., self.y + 78., self.w - 28., 28.],
                        "Нажми ♡ на странице исполнителя",
                        14.,
                        0.15,
                        SOFT,
                    );
                    self.y += 126.;
                }
                if self.m.offset > 0 {
                    self.entry(
                        "chevron.up",
                        "Назад",
                        "",
                        More(self.m.offset.saturating_sub(40)),
                    )
                }
                let side = (self.w - 56.) / 2.;
                for (i, a) in artists.iter().skip(self.m.offset).take(40).enumerate() {
                    let x = 20. + (i % 2) as f64 * (side + 16.);
                    self.node([x, self.y, side, side], Item::Portrait(a.clone()));
                    self.text([x, self.y + side + 8., side, 24.], a, 16., 0.3, WHITE);
                    self.tap([x, self.y, side, side + 34.], OpenArtist(a.clone()), a);
                    if i % 2 == 1 || i + self.m.offset + 1 == artists.len() {
                        self.y += side + 54.;
                    }
                }
                if artists.len() > self.m.offset + 40 {
                    self.primary("Ещё", More(self.m.offset + 40))
                }
                return;
            }
            page if page.collection() => self.collection(),
            Wave => return self.wave_options(),
            Search => self.search_screen(),
            Queue => return self.queue(),
            _ => {}
        }
        let count_ids = self.m.ids.len();
        if count_ids == 0 {
            self.center(
                [12., self.y + 22., self.w - 24., 46.],
                if *self.m.page == Search
                    || self
                        .m
                        .db
                        .session
                        .browse
                        .query
                        .as_ref()
                        .is_some_and(|q| !q.is_empty())
                {
                    "Ничего не найдено"
                } else if *self.m.page == Downloads {
                    "Добавь музыку через «Файлы»"
                } else {
                    "Пока нет треков"
                },
                16.,
                0.,
                SOFT,
            );
            self.y += 85.;
            return;
        }
        let first = self.m.offset.min(count_ids.saturating_sub(1) / 40 * 40);
        if first > 0 {
            self.entry("chevron.up", "Предыдущие треки", "", More(first - 40))
        }
        if *self.m.page == Catalog {
            self.text(
                [20., self.y, self.w - 176., 50.],
                count(count_ids),
                15.,
                0.16,
                SOFT,
            );
            let f = [self.w - 146., self.y + 3., 128., 44.];
            self.panel(f, 22., WHITE, 0);
            self.symbol([f[0] + 11., f[1], 28., 44.], "play.fill", 14., INK);
            self.text([f[0] + 42., f[1], 84., 44.], "Слушать", 15., 0.3, INK);
            self.tap(f, Play(0), "Слушать");
            self.y += 63.;
        }
        if self.m.db.settings.cards
            && matches!(
                self.m.page,
                Likes | List(_) | Downloads | Artist(_) | Selection(_) | Rule(_) | History
            )
        {
            self.cards(first, count_ids.min(first + 40))
        } else {
            for i in first..count_ids.min(first + 40) {
                self.track(i, false)
            }
        }
        if count_ids > first + 40 {
            self.entry("chevron.down", "Ещё треки", "", More(first + 40))
        }
        self.y += 10.;
    }
}

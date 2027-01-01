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
        self.panel(
            [18., self.y, w - 36., 50.],
            if *self.m.page == Search { 25. } else { 18. },
            GLASS,
            0xffffff25,
        );
        self.symbol([22., self.y, 42., 50.], icon, 18., SOFT);
        let inset = if action.is_some() { 64. } else { 30. };
        self.node(
            [64., self.y, w - 64. - inset, 50.],
            Item::Input(label, content.into(), secret),
        );
        if let Some(a) = action {
            self.icon(
                [w - 62., self.y + 3., 44., 44.],
                "arrow.right.circle.fill",
                24.,
                WHITE,
                a,
                "Отправить",
            )
        }
        self.y += 60.;
    }
    pub(super) fn track(&mut self, i: usize, preview: bool) {
        let id = &self.m.ids[i];
        let (name, artist) = self.names(id);
        let w = self.w;
        let y = self.y;
        if self.m.page.collection() {
            if let Some(selected) = &self.m.db.session.browse.actions.selected {
                self.selectable_track(id, i, selected.contains(id));
                return;
            }
        }
        let state = self.m.track_state(id, i);
        let active = state.is_some();
        let remove = match self.m.page {
            Queue
                if i > self.m.db.queue.index && self.m.db.session.browse.actions.editing_queue =>
            {
                Some(Remove(i, id.clone()))
            }
            Queue if i > self.m.db.queue.index + 1 => Some(MoveNext(i, id.clone())),

            _ => None,
        };
        let offline = self.m.db.downloads.contains(id);
        let pending =
            self.m.downloading.contains(id) || self.m.db.session.browse.downloads.contains(id);
        let quiet = !preview && self.m.page.compact_rows();
        let end =
            w - if quiet {
                70.
            } else if preview {
                77.
            } else {
                62.
            } - if remove.is_some() { 44. } else { 0. };
        let h = if quiet {
            60.
        } else if preview {
            72.
        } else {
            68.
        };
        let size = if preview { 56. } else { 46. };
        let x = 28. + size + 12.;
        let cy = y + h / 2.;
        let inset = if quiet { 20. } else { 16. };
        let f = [inset, y, w - inset * 2., h];
        self.panel(
            f,
            18.,
            if quiet {
                if active {
                    (self.m.db.theme.accent() & 0xffffff00) | 19
                } else {
                    0
                }
            } else if active {
                if self.m.db.theme == Theme::Vice {
                    0xff30a821
                } else {
                    0xffffff11
                }
            } else if preview {
                0
            } else {
                0xffffff0a
            },
            0,
        );
        self.cover(
            [28., cy - size / 2., size, size],
            id,
            if quiet {
                8.
            } else if preview {
                9.
            } else {
                12.
            },
        );
        let text_width = end - x - if offline || pending { 23. } else { 1. };
        self.text(
            [x, cy - if quiet { 20. } else { 22. }, text_width, 22.],
            &name,
            if preview { 17. } else { 15. },
            if quiet { 0.23 } else { 0.25 },
            WHITE,
        );
        self.text(
            [x, cy + 2., text_width, if quiet { 17. } else { 21. }],
            &artist,
            if quiet {
                12.
            } else if preview {
                15.
            } else {
                13.
            },
            0.,
            if quiet { 0xffffff90 } else { SOFT },
        );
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
                if quiet {
                    14.
                } else if preview {
                    18.
                } else {
                    15.
                },
                SOFT,
            )
        }
        let label = self.outline(f, state, format!("{name}, {artist}"));
        self.tap(
            [inset, y, end - inset, h],
            if active { Toggle } else { Play(i) },
            label,
        );
        self.icon(
            [end, y, 44., h],
            "ellipsis",
            if quiet { 16. } else { 18. },
            WHITE,
            Go(Track(id.clone())),
            "Действия с треком",
        );
        if let Some(a) = remove {
            let (icon, tint, label) = if matches!(a, Remove(..)) {
                ("minus.circle.fill", 0xff8080ff, "Убрать из очереди")
            } else {
                (
                    "text.line.first.and.arrowtriangle.forward",
                    WHITE,
                    "Играть следующим",
                )
            };
            self.icon([end + 44., y, 44., h], icon, 19., tint, a, label)
        }
        if quiet {
            self.y += rows::COMPACT_STRIDE;
            return;
        }
        self.y += h + if preview {
            if self.h < 650. {
                8.
            } else {
                12.
            }
        } else {
            7.
        };
    }
    fn library(&mut self) {
        let w = self.w;
        let y = self.y;
        let n = self.m.ids.len();
        let compact = self.h < 650.;
        let (sw, sh, card, gap) = if compact {
            (70., 72., 94., 9.)
        } else {
            (80., 84., 112., 12.)
        };
        let cy = y + 4. + card / 2.;
        self.node([20., cy - sh / 2., sw, sh], Item::FavoriteHeart);
        self.text(
            [sw + 36., cy - 26., w - sw - 80., 28.],
            "Избранное",
            22.,
            0.4,
            WHITE,
        );
        self.text(
            [sw + 36., cy + 6., w - sw - 80., 21.],
            count(n),
            15.,
            0.,
            0xffffff8c,
        );
        self.symbol([w - 34., cy - 16., 18., 32.], "chevron.right", 14., DIM);
        self.tap([20., y + 4., w - 40., card], Go(Likes), "Избранное");
        self.y += 4. + card + gap;
        for i in 0..n.min(3) {
            self.track(i, true)
        }
        self.y += if compact { 10. } else { 20. };
        self.text(
            [20., self.y, w - 40., 26.],
            "Ещё в медиатеке",
            20.,
            0.4,
            WHITE,
        );
        self.y += if compact { 32. } else { 38. };
        let db = self.m.db;
        let items = [
            (
                "Плейлисты",
                "music.note.list",
                count(db.lists.len()).replace("трек", "плейлист"),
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
                "Недавнее и на повторе".into(),
                History,
            ),
            (
                "Исполнители",
                "person.2",
                db.artists.names.len().to_string(),
                Artists,
            ),
        ];
        let cell = (w - 52.) / 2.;
        for (i, (label, icon, detail, page)) in items.into_iter().enumerate() {
            let x = 20. + (cell + 12.) * (i % 2) as f64;
            let size = if w < 360. {
                34.
            } else if compact {
                44.
            } else {
                48.
            };
            let height = if compact { 64. } else { 68. };
            let f = [x, self.y + (height - size) / 2., size, size];
            self.panel(f, 12., 0xffffff0c, 0);
            let points = if w < 360. { 20. } else { 24. };
            self.node(f, Item::SectionIcon(page.clone(), icon, points));
            let tx = x + size + 8.;
            let tw = cell - size - 8.;
            let th = if i == 3 || (i == 2 && w < 375.) {
                38.
            } else {
                20.
            };
            let dh = if i == 4 { 32. } else { 16. };
            let ty = self.y + (height - th - dh - 4.) / 2.;
            self.text(
                [tx, ty, tw, th],
                label,
                if w < 370. { 13. } else { 15. },
                0.3,
                WHITE,
            );
            self.text([tx, ty + th + 4., tw, dh], detail, 12., 0., 0xffffff80);
            self.tap([x, self.y, cell, height], Go(page), label);
            if i % 2 == 1 {
                self.y += height + gap
            }
        }
        self.y += 14.;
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
            Themes => return self.themes(),
            Services | Widgets | RevokeWidgets | Subscription | Features | Together
            | TransferList | Equalizer => return self.services(),
            Menu | Customize | Playback | Updates | About => return self.settings(),
            Support | Compose | Ticket(_) => return self.support(),
            Devices => return self.account_details(),
            ConfirmAccess(change) => return self.confirm_access(change),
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
                let side = (self.w - 56.) / 2.;
                for (i, a) in artists.iter().enumerate() {
                    let x = 20. + (i % 2) as f64 * (side + 16.);
                    self.node([x, self.y, side, side], Item::Portrait(a.clone()));
                    self.text([x, self.y + side + 8., side, 24.], a, 16., 0.3, WHITE);
                    self.tap([x, self.y, side, side + 34.], OpenArtist(a.clone()), a);
                    if i % 2 == 1 || i + 1 == artists.len() {
                        self.y += side + 54.;
                    }
                }
                return;
            }
            page if page.collection() => self.collection(),
            Wave => return self.wave_options(),
            Search => {
                self.search_screen();
                if crate::search::blank(self.m.query) {
                    return;
                }
            }
            Queue => return self.queue(),
            SaveQueue | ClearQueue => return self.queue_prompt(),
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
        let cards = self.m.db.settings.cards
            && self.m.db.session.browse.actions.selected.is_none()
            && self.m.page.collection();
        self.tracks(0, count_ids, cards);
        self.y += 10.;
    }
}

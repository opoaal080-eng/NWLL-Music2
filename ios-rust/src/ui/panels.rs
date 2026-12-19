use super::*;

impl Draw<'_> {
    pub(super) fn caption(&mut self, text: &str) {
        self.text([22., self.y, self.w - 44., 38.], text, 13., 0.12, SOFT);
        self.y += 40.;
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
        self.transfer_status();
        let q = &self.m.db.queue;
        if q.current().is_some() && q.wave {
            let played = q.wave_history();
            if !played.is_empty() {
                self.heading("Играло ранее");
                let rows = Rows {
                    first: 0,
                    end: played.len(),
                    columns: 1,
                    stride: 75.,
                };
                if played.len() > 8 {
                    self.node(
                        [0., self.y, self.w, rows.height()],
                        Item::PlayedRows(rows, played),
                    );
                    self.y += rows.height();
                } else {
                    for i in played {
                        self.track(i, false);
                    }
                }
                // Keep the last two songs in sight. The whole history is
                // available by scrolling up, even after a long session.
                let context = (self.h - 170.).clamp(0., 2. * rows.stride);
                let offset = self.y - context;
                self.queue_focus = Some(if offset <= 48. { 0. } else { offset });
            } else {
                self.queue_focus = Some(0.);
            }
        }
        if self.m.db.session.browse.actions.editing_queue {
            let f = [self.w - 108., self.y, 90., 44.];
            self.center(f, "Готово", 15., 0.3, WHITE);
            self.tap(f, EditQueue, "Готово");
            self.y += 44.;
        }
        if q.current().is_some() {
            self.heading("Сейчас играет");
            self.track(q.index, false);
            if q.ids.len() > q.index + 1 {
                self.heading("Дальше");
                if self.m.db.settings.depth
                    && !self.m.db.session.browse.actions.editing_queue
                    && q.ids.len() > q.index + 2
                {
                    self.node([20., self.y, self.w - 40., 145.], Item::Deck);
                    self.y += 155.;
                }
                self.tracks(q.index + 1, q.ids.len(), false);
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
            let frame = [x, self.y, width, width];
            self.cover(frame, id, 18.);
            let label = self.outline(frame, self.m.track_state(id, i), title.clone());
            self.tap(frame, Play(i), label);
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

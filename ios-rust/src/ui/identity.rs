use super::*;
use crate::identity::{hours, minutes, Remote};
impl Draw<'_> {
    pub(super) fn segments(
        &mut self,
        labels: &[&str],
        selected: usize,
        action: impl Fn(usize) -> Action,
    ) {
        let w = self.w - 40.;
        self.panel([20., self.y, w, 48.], 24., 0xffffff0e, 0);
        let width = (w - 4.) / labels.len() as f64;
        for (i, &title) in labels.iter().enumerate() {
            let x = 22. + width * i as f64;
            self.panel(
                [x + 2., self.y + 4., width - 4., 40.],
                20.,
                if i == selected {
                    0xffffff26
                } else {
                    0xffffff0b
                },
                if i == selected { 0xffffff87 } else { 0 },
            );
            let f = [x, self.y + 1., width, 44.];
            self.center(
                f,
                title,
                14.,
                if i == selected { 0.29 } else { 0.15 },
                if i == selected { WHITE } else { SOFT },
            );
            self.tap(f, action(i), title)
        }
        self.y += if *self.m.page == Identity { 64. } else { 60. };
    }
    fn stat(&mut self, name: &str, value: String) {
        let w = self.w;
        self.text([22., self.y, w - 145., 38.], name, 15., 0.17, WHITE);
        self.center([w - 121., self.y, 104., 38.], value, 15., 0.24, SOFT);
        self.y += 39.;
    }
    fn section(&mut self, title: &str) {
        self.y += 10.;
        self.text(
            [20., self.y, self.w - 40., 38.],
            title,
            if self.w < 360. { 16. } else { 18. },
            0.38,
            WHITE,
        );
        self.y += 43.;
    }
    pub(super) fn identity(&mut self) {
        let db = self.m.db;
        let s = &db.session.identity;
        let w = self.w;
        self.y += 15.;
        self.segments(
            &["На устройстве", "Аккаунт"],
            s.account as usize,
            |i| IdentitySource(i == 1),
        );
        if s.account {
            let rights = &db.session.browse;
            match &s.remote{
                Remote::Ready(data) if rights.family_until.max(rights.premium_until)>s.clock.now=>{
                    self.section("Последние 90 дней · аккаунт");
                    if db.browse.reports_pending() {
                        self.caption("Есть прослушивания, которые ещё не учтены на сервере.")
                    }
                    self.stat("Время",hours(data.seconds));
                    self.stat("Сессии",data.sessions.to_string());
                    for (title,rows) in [("По месяцам",&data.months),("Любимые исполнители",&data.artists),("Любимые треки",&data.tracks)]{
                        self.section(title);
                        for row in rows.iter().take(30){self.stat(&row.name,minutes(row.seconds))}
                        if rows.is_empty(){self.caption("Пока нет данных")}
                    }
                    self.caption("Месяцы в истории аккаунта считаются по UTC.")
                }
                Remote::Checking(_)|Remote::Loading=>{self.caption("Загружаем историю аккаунта…");return}
                Remote::Failed=>self.caption("Не удалось загрузить историю. Проверь подключение."),
                _=>self.caption("История аккаунта доступна с Premium. Статистика устройства доступна бесплатно.")
            }
            self.y += 12.;
            self.primary("Обновить", IdentitySource(true));
            return;
        }
        self.segments(&["Всё время", "Месяц", "Год"], s.window, IdentityPeriod);
        let stats = db.ui_summary(match s.window {
            1 => s.clock.month,
            2 => s.clock.year,
            _ => 0,
        });
        let f = [20., self.y, w - 40., 82.];
        self.panel(f, 18., 0xffffff0e, 0);
        self.symbol(
            [25., self.y, 48., 82.],
            "sparkles.rectangle.stack",
            24.,
            db.theme.accent(),
        );
        self.text(
            [74., self.y + 20., w - 126., 24.],
            "Music Identity Stories",
            if w < 360. { 14. } else { 17. },
            0.32,
            WHITE,
        );
        self.text(
            [74., self.y + 44., w - 126., 20.],
            "Твои музыкальные итоги",
            13.,
            0.1,
            SOFT,
        );
        self.symbol([w - 56., self.y, 30., 82.], "chevron.right", 14., SOFT);
        self.tap(f, Go(Stories(0)), "Music Identity Stories");
        self.y += 76.;
        self.section("Твоя музыка");
        self.panel([20., self.y, w - 40., 116.], 18., 0xffffff0e, 0);
        for (i, (title, value)) in [
            ("Время", hours(stats.seconds)),
            ("Прослушивания", stats.plays.to_string()),
            ("Разные треки", stats.tracks.len().to_string()),
        ]
        .into_iter()
        .enumerate()
        {
            let y = self.y + 8. + i as f64 * 32.;
            self.text([34., y, w - 140., 32.], title, 17., 0., WHITE);
            self.node([w - 110., y, 76., 32.], Item::Value(value, 17., WHITE))
        }
        self.y += 107.;
        self.section(if w < 360. {
            "Активность за 7 дней"
        } else {
            "Активность за последние 7 дней"
        });
        self.panel([20., self.y, w - 40., 243.], 18., 0xffffff0e, 0);
        self.y += 8.;
        for (i, &seconds) in stats.week.iter().enumerate() {
            let day = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"][(s.clock.first_weekday + i) % 7];
            self.text([35., self.y, 30., 30.], day, 16., 0., WHITE);
            let minutes = minutes(seconds);
            let value_width = (minutes.chars().count() as f64 * 7.).max(35.);
            let f = [84., self.y + 14., w - 126. - value_width, 4.];
            self.panel(f, 2., 0xffffff27, 0);
            let width =
                f[2] * (seconds / stats.week.iter().copied().fold(1., f64::max)).clamp(0., 1.);
            if width > 0. {
                self.panel([f[0], f[1], width.max(4.), 4.], 2., db.theme.accent(), 0)
            }
            self.node(
                [w - 34. - value_width, self.y, value_width, 30.],
                Item::Value(minutes, 12., WHITE),
            );
            self.y += 32.;
        }
        self.y += 18.;
        self.section("Любимые исполнители");
        if stats.artists.is_empty() {
            self.caption("Пока нет данных")
        }
        for (artist, secs) in stats.artists.iter().take(10) {
            self.stat(artist, minutes(*secs))
        }
        self.section("Любимые треки");
        if stats.tracks.is_empty() {
            self.caption("Пока нет данных")
        }
        for (id, secs) in stats.tracks.iter().take(10) {
            let (title, artist) = self.names(id);
            self.cover([20., self.y + 5., 46., 46.], id, 11.);
            self.text([78., self.y + 5., w - 100., 23.], &title, 16., 0.27, WHITE);
            self.text(
                [78., self.y + 29., w - 100., 21.],
                format!("{artist} · {}", minutes(*secs)),
                13.,
                0.13,
                SOFT,
            );
            if db.downloads.contains(id) || self.m.connected && !crate::offline::local(id) {
                self.tap([20., self.y, w - 40., 56.], PlayOne(id.clone()), title)
            }
            self.y += 60.;
        }
        self.section("Достижения");
        for (title, achieved) in [
            ("Первый час", stats.seconds >= 3600.),
            ("100 треков", stats.tracks.len() >= 100),
        ] {
            self.symbol(
                [20., self.y, 38., 44.],
                if achieved {
                    "checkmark.seal.fill"
                } else {
                    "lock"
                },
                19.,
                if achieved { db.theme.accent() } else { DIM },
            );
            self.text([65., self.y, w - 90., 44.], title, 16., 0.2, WHITE);
            self.y += 44.;
        }
        self.caption(
            "История этого устройства, включая офлайн. Данные аккаунта считаются отдельно.",
        );
        self.entry("clock.arrow.circlepath", "История", "", Go(History));
    }
    pub(super) fn stories(&mut self, index: usize) {
        let db = self.m.db;
        let w = self.w;
        let i = index.min(3);
        self.segments(
            &["Неделя", "Месяц", "Год"],
            db.session.identity.story_period,
            StoryPeriod,
        );
        let piece = (w - 55.) / 4.;
        for n in 0..4 {
            self.panel(
                [20. + n as f64 * (piece + 5.), self.y, piece, 4.],
                2.,
                if n <= i { db.theme.accent() } else { GLASS },
                0,
            )
        }
        self.y += 18.;
        let height = (self.h - self.y - 112.).clamp(206., 600.);
        let width = (w - 40.).min(height * 0.99).max(248.);
        self.node(
            [(w - width) / 2., self.y, width, height],
            Item::Story(db.stories()[i].clone()),
        );
        self.y += height + 12.;
        if i > 0 {
            self.icon(
                [18., self.y, 44., 44.],
                "chevron.left",
                19.,
                WHITE,
                StoryPage(i - 1),
                "Предыдущая карточка",
            )
        }
        if i < 3 {
            self.icon(
                [w - 62., self.y, 44., 44.],
                "chevron.right",
                19.,
                WHITE,
                StoryPage(i + 1),
                "Следующая карточка",
            )
        }
        let f = [w / 2. - 85., self.y, 170., 44.];
        self.panel(f, 22., GLASS, 0);
        self.symbol(
            [f[0] + 7., self.y, 38., 44.],
            "square.and.arrow.up",
            17.,
            WHITE,
        );
        self.text(
            [f[0] + 46., self.y, 121., 44.],
            "Поделиться",
            16.,
            0.3,
            WHITE,
        );
        self.tap(f, Go(StoryPicker), "Поделиться карточками");
        self.y += 50.;
        self.center(
            [20., self.y, w - 40., 40.],
            "По истории этого устройства",
            13.,
            0.,
            SOFT,
        );
        self.y += 42.;
    }
    pub(super) fn story_picker(&mut self) {
        let db = self.m.db;
        let w = self.w;
        let selected = db.session.identity.selected;
        self.entry(
            "checkmark.circle",
            if selected == 15 {
                "Снять выбор"
            } else {
                "Выбрать все"
            },
            "",
            SelectCards(if selected == 15 { 0 } else { 15 }),
        );
        for (i, card) in db.stories().into_iter().enumerate() {
            let active = selected & (1 << i) != 0;
            let f = [20., self.y, w - 40., 72.];
            self.panel(
                f,
                16.,
                (card.tint & 0xffffff00) | 43,
                if active { card.tint } else { 0 },
            );
            self.symbol([25., self.y, 42., 72.], card.icon, 20., WHITE);
            self.text(
                [70., self.y + 13., w - 140., 23.],
                card.title,
                if w < 360. { 13. } else { 15. },
                0.27,
                WHITE,
            );
            self.text(
                [70., self.y + 37., w - 140., 21.],
                card.value,
                13.,
                0.12,
                SOFT,
            );
            self.symbol(
                [w - 65., self.y, 44., 72.],
                if active {
                    "checkmark.circle.fill"
                } else {
                    "circle"
                },
                22.,
                if active { WHITE } else { DIM },
            );
            self.tap(f, SelectCards(selected ^ (1 << i)), card.title);
            self.y += 79.;
        }
        self.y += 8.;
        if selected != 0 {
            let verb = if cfg!(target_os = "android") {
                "Сохранить PNG"
            } else {
                "Поделиться"
            };
            self.primary(&format!("{verb} · {}", selected.count_ones()), ExportCards)
        }
    }
}

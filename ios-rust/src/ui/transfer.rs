use super::*;
use crate::transfer::{Command as C, Mode};

impl Draw<'_> {
    fn transfer_input(&mut self, hint: &'static str, text: &str) {
        self.panel([20., self.y, self.w - 40., 50.], 18., GLASS, 0xffffff36);
        self.node(
            [34., self.y, self.w - 68., 50.],
            Item::Input(hint, text.into(), false),
        );
        self.y += 68.;
    }
    fn transfer_action(&mut self, title: &str, cmd: C, enabled: bool) {
        let f = [
            20.,
            self.y,
            (title.chars().count() as f64 * 9. + 36.).min(self.w - 40.),
            44.,
        ];
        self.panel(f, 22., if enabled { 0x3d3d3dff } else { 0x3d3d3d66 }, 0);
        self.center(f, title, 16., 0.22, if enabled { WHITE } else { DIM });
        if enabled {
            self.tap(f, TransferCommand(cmd), title)
        }
        self.y += 62.;
    }
    fn transfer_progress(&mut self, label: &str, checked: usize, total: usize, matched: usize) {
        let w = self.w;
        let y = self.y;
        let fraction = checked.min(total) as f64 / total.max(1) as f64;
        self.panel([20., y, w - 40., 165.], 24., GLASS, 0xffffff30);
        self.text([38., y + 14., w - 76., 28.], label, 17., 0.3, WHITE);
        let bar = [38., y + 55., w - 76., 5.];
        self.panel(bar, 2.5, 0xffffff24, 0);
        if checked > 0 {
            self.panel([bar[0], bar[1], bar[2] * fraction, bar[3]], 2.5, WHITE, 0)
        }
        self.text(
            [38., y + 72., w - 154., 26.],
            format!("{checked} / {total}"),
            20.,
            0.4,
            WHITE,
        );
        self.node(
            [w - 110., y + 72., 72., 26.],
            Item::Value(matched.to_string(), 20., 0xff913aff),
        );
        self.text([38., y + 100., w - 154., 18.], "Проверено", 12., 0., SOFT);
        self.node(
            [w - 110., y + 100., 72., 18.],
            Item::Value("Найдено".into(), 12., SOFT),
        );
        let percent = if total > 0 {
            format!("Обработано {}% списка", (100. * fraction) as usize)
        } else {
            "Подготовка поиска".into()
        };
        self.text([38., y + 129., w - 76., 20.], percent, 12., 0., SOFT);
        self.y += 179.;
    }
    fn transfer_manual(&mut self, index: usize) {
        let db = self.m.db;
        let p = &db.session.services.import;
        let w = self.w;
        self.text([20., self.y, w - 40., 18.], "Исходный трек", 12., 0.3, SOFT);
        self.y += 31.;
        if let Some(item) = db.transfer.items.get(index) {
            let t = &item.original;
            self.text([20., self.y, w - 40., 30.], &t.title, 22., 0.4, WHITE);
            self.text([20., self.y + 33., w - 40., 24.], &t.artist, 17., 0., SOFT);
            self.y += 62.;
            if let Some(sec) = t.duration.filter(|s| *s > 0. && *s < 86400.) {
                self.text(
                    [20., self.y, w - 40., 18.],
                    crate::playback::clock(sec),
                    12.,
                    0.,
                    SOFT,
                );
                self.y += 20.;
            }
            self.y += 12.;
        }
        self.transfer_input("Название или исполнитель", &p.query);
        let half = (w - 48.) / 2.;
        for (i, (icon, label)) in [("magnifyingglass", "В каталоге"), ("globe", "В источниках")]
            .into_iter()
            .enumerate()
        {
            let x = 20. + (half + 8.) * i as f64;
            let f = [x, self.y, half, 44.];
            self.panel(f, 16., GLASS, 0xffffff33);
            self.symbol([x + 5., self.y, 26., 44.], icon, 15., WHITE);
            self.center(
                [x + 31., self.y, half - 36., 44.],
                label,
                if w < 360. { 12. } else { 15. },
                0.16,
                WHITE,
            );
            self.tap(f, TransferCommand(C::Lookup(i == 1)), label);
        }
        self.y += 59.;
        if !p.progress.is_empty() {
            self.note(&p.progress, 12., 1)
        }
        for (n, t) in p.choices.iter().enumerate() {
            let f = [20., self.y, w - 40., 80.];
            self.panel(f, 16., GLASS, 0xffffff24);
            self.text([32., self.y + 6., w - 116., 25.], &t.title, 15., 0.3, WHITE);
            self.text([32., self.y + 32., w - 116., 19.], &t.artist, 12., 0., SOFT);
            if let Some(sec) = t.duration.filter(|s| *s > 0. && *s < 86400.) {
                self.text(
                    [32., self.y + 52., w - 116., 18.],
                    crate::playback::clock(sec),
                    11.,
                    0.,
                    SOFT,
                );
            }
            self.symbol([w - 68., self.y, 42., 80.], "plus.circle", 21., WHITE);
            self.tap(f, TransferCommand(C::Choose(n)), t.display());
            self.y += 95.;
        }
        let f = [20., self.y, w - 40., 44.];
        self.center(f, "Пропустить этот трек", 15., 0., SOFT);
        self.tap(f, TransferCommand(C::Skip), "Пропустить этот трек");
        self.y += 50.;
    }
    pub(super) fn transfer(&mut self) {
        let db = self.m.db;
        let p = &db.session.services.import;
        let d = &db.transfer;
        let w = self.w;
        self.y += 16.;
        if p.busy || p.saving {
            if let Some((checked, total, matched)) = p.counts.filter(|_| p.busy) {
                self.transfer_progress(&p.progress, checked, total, matched)
            } else {
                self.node([20., self.y, 44., 44.], Item::Spinner);
                self.text(
                    [72., self.y, w - 92., 44.],
                    if p.saving {
                        "Добавляем…"
                    } else {
                        &p.progress
                    },
                    17.,
                    0.28,
                    WHITE,
                );
                self.y += 58.;
            }
            if !p.saving {
                self.transfer_action("Остановить", C::Stop, true)
            }
            return;
        }
        if let Some(i) = p.manual {
            return self.transfer_manual(i);
        }
        self.text(
            [20., self.y, w - 40., 44.],
            "Перенести музыку",
            if w < 370. { 27. } else { 34. },
            0.4,
            WHITE,
        );
        self.y += 58.;
        self.note("Каталог и сопоставление работают на устройстве. Сервер получает только готовый плейлист. Дополнительный поиск в источниках запускается отдельно для ненайденных.",17.,4);
        self.y += 4.;
        if d.editable() {
            self.transfer_input("Название плейлиста", &d.name);
            self.text(
                [20., self.y, w - 40., 21.],
                "Способ переноса",
                15.,
                0.3,
                WHITE,
            );
            self.y += 30.;
            self.segments(
                &["Обычный", "С нейросетью"],
                usize::from(d.neural),
                |i| TransferCommand(C::Neural(i)),
            );
            if d.neural {
                self.symbol([20., self.y, 24., 22.], "sparkles", 14., SOFT);
                let text="Находит записи с опечатками, разным написанием имён и лишними приписками. Проверяет исполнителя, версию и длительность трека.";
                let h = (text.chars().count() as f64 * 7.5 / (w - 72.)).ceil() * 17.;
                self.text([50., self.y, w - 70., h], text, 13., 0., SOFT);
                self.y += h + 18.;
            } else {
                self.note(
                    "Быстрый локальный поиск совпадений. Меньше расходует заряд.",
                    13.,
                    2,
                );
                self.y += 4.;
            }
            self.segments(
                &["Точный", "Умный", "Максимальный"],
                match d.mode {
                    Mode::Safe => 0,
                    Mode::Balanced => 1,
                    Mode::Wide => 2,
                },
                |i| TransferCommand(C::Mode(i)),
            );
            self.y += 6.;
            self.note(match d.mode{
                Mode::Safe=>"Точный: оригинальная запись, строгое совпадение названия, исполнителя и длительности.",
                Mode::Balanced=>"Умный: разные варианты написания и поиск исполнителя в названии или поле артиста. Сомнительные записи отсекаются.",
                Mode::Wide=>"Максимальный: больше поисковых запросов и вариантов названий. Неподтверждённые совпадения требуют проверки.",
            },13.,2);
            self.y += 4.;
            let f = [20., self.y, w - 40., 54.];
            let title = if p.file.is_empty() {
                "Выбрать JSON, CSV или TXT"
            } else {
                &p.file
            };
            self.panel(f, 20., GLASS, 0xffffff36);
            let span = (title.chars().count() as f64 * 8.6 + 36.).min(w - 56.);
            let x = (w - span) / 2.;
            self.symbol([x, self.y, 28., 54.], "doc.badge.plus", 17., WHITE);
            self.center(
                [x + 30., self.y, span - 30., 54.],
                title,
                if w < 360. { 14. } else { 16. },
                0.16,
                WHITE,
            );
            self.tap(f, ImportList, title);
            self.y += 72.;
            self.transfer_action("Найти треки", C::Start, !p.rows.is_empty());
        }
        if !p.progress.is_empty() {
            self.note(&p.progress, 14., 1)
        }
        let total = d.items.len();
        if total > 0 {
            let count = d.items.iter().filter(|i| i.hit.id.is_some()).count();
            self.transfer_progress(
                if d.playlist.is_some() {
                    "Добавлено"
                } else {
                    "Поиск завершён"
                },
                total,
                total,
                count,
            );
            if total > count {
                let label = format!("Не найдено: {}", total - count);
                let f = [20., self.y, w - 40., 44.];
                self.text(f, &label, 16., 0.25, WHITE);
                self.symbol(
                    [w - 52., self.y, 32., 44.],
                    if p.missing_open {
                        "chevron.up"
                    } else {
                        "chevron.down"
                    },
                    13.,
                    SOFT,
                );
                self.tap(f, TransferCommand(C::Missing), label);
                self.y += 52.;
                if p.missing_open {
                    for (i, row) in d
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| r.hit.id.is_none())
                    {
                        let f = [20., self.y, w - 40., 76.];
                        self.panel(f, 16., PANEL, 0);
                        self.text(
                            [32., self.y + 6., w - 110., 22.],
                            &row.original.title,
                            15.,
                            0.3,
                            WHITE,
                        );
                        self.text(
                            [32., self.y + 29., w - 110., 18.],
                            &row.original.artist,
                            12.,
                            0.,
                            SOFT,
                        );
                        self.text(
                            [32., self.y + 48., w - 110., 20.],
                            row.reason(),
                            11.,
                            0.,
                            SOFT,
                        );
                        if d.editable() {
                            self.symbol([w - 70., self.y, 44., 76.], "magnifyingglass", 17., WHITE);
                            self.tap(
                                f,
                                TransferCommand(C::Manual(i)),
                                format!("Найти вручную · {}", row.original.display()),
                            );
                        }
                        self.y += 84.;
                    }
                    if d.frozen.is_none() && d.items.iter().any(|i| i.retryable()) {
                        self.entry(
                            "arrow.clockwise",
                            "Поиск в источниках (до 10 треков)",
                            "",
                            TransferCommand(C::Retry),
                        );
                    }
                    self.entry(
                        "square.and.arrow.up",
                        "Поделиться списком ненайденных",
                        "",
                        TransferCommand(C::ShareMissing),
                    );
                }
            }
            if let Some(id) = &d.playlist {
                self.entry(
                    "music.note.list",
                    "Открыть плейлист",
                    &format!("Добавлено {}", d.saved.len()),
                    Go(Page::List(id.clone())),
                );
            } else if count > 0 {
                self.transfer_action(
                    if d.frozen.is_some() {
                        "Повторить сохранение"
                    } else {
                        "Добавить"
                    },
                    C::Save,
                    true,
                );
            }
        }
        let f = [20., self.y, w - 40., 44.];
        self.text(
            [20., self.y, w - 112., 44.],
            "История переносов",
            17.,
            0.3,
            WHITE,
        );
        self.node(
            [w - 94., self.y, 38., 44.],
            Item::Value(db.imports.len().to_string(), 12., SOFT),
        );
        self.symbol(
            [w - 50., self.y, 30., 44.],
            if p.history_open {
                "chevron.up"
            } else {
                "chevron.down"
            },
            13.,
            SOFT,
        );
        self.tap(f, TransferCommand(C::History), "История переносов");
        self.y += 54.;
        if p.history_open {
            if db.imports.is_empty() {
                self.note("История пуста", 12., 1)
            }
            for entry in &db.imports {
                let f = [20., self.y, w - 40., 84.];
                self.panel(f, 18., GLASS, 0xffffff27);
                self.text(
                    [32., self.y + 10., w - 151., 23.],
                    &entry.name,
                    15.,
                    0.3,
                    WHITE,
                );
                self.node(
                    [w - 118., self.y + 10., 86., 23.],
                    Item::Value(
                        if entry.playlist.is_some() {
                            "Добавлено"
                        } else {
                            "Проверено"
                        }
                        .into(),
                        12.,
                        SOFT,
                    ),
                );
                self.panel([32., self.y + 40., w - 64., 4.], 2., WHITE, 0);
                self.text(
                    [32., self.y + 52., w - 64., 20.],
                    format!(
                        "Проверено {0}/{0} · Найдено {1}",
                        entry.total, entry.matched
                    ),
                    12.,
                    0.,
                    SOFT,
                );
                if let Some(id) = &entry.playlist {
                    self.tap(f, Go(Page::List(id.clone())), &entry.name);
                }
                self.y += 94.;
            }
        }
        if !self.m.ids.is_empty() {
            self.tracks(0, self.m.ids.len(), false)
        }
    }
}

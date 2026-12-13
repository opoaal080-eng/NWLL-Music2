use super::*;
use crate::support::{Command as C, CATEGORIES};

impl Draw<'_> {
    fn help_title(&mut self, title: &str) {
        let s = &self.m.db.session.support;
        let w = self.w;
        let inbox = *self.m.page == Support;
        let h = if inbox { 44. } else { 24. };
        self.text(
            [20., self.y, w - if inbox { 135. } else { 40. }, h],
            title,
            17.,
            0.3,
            WHITE,
        );
        if inbox {
            self.node(
                [w - 111., self.y, 39., h],
                Item::Value(s.tickets.len().to_string(), 12., SOFT),
            );
            let f = [w - 64., self.y, 44., 44.];
            if s.busy() {
                self.symbol(f, "arrow.clockwise", 17., DIM)
            } else {
                self.icon(
                    f,
                    "arrow.clockwise",
                    17.,
                    WHITE,
                    Help(C::Refresh),
                    "Обновить обращения",
                )
            }
        }
        self.y += h + 16.;
    }
    fn help_caption(&mut self, title: &str) {
        self.text([20., self.y, self.w - 40., 16.], title, 12., 0.2, SOFT);
        self.y += 30.;
    }
    fn help_menu(&mut self, title: &str, icon: &'static str, cmd: C) {
        let f = [20., self.y, self.w - 40., 50.];
        self.panel(f, 14., 0xffffff0e, 0);
        self.symbol([30., self.y, 31., 50.], icon, 17., self.m.db.theme.accent());
        self.text([68., self.y, self.w - 134., 50.], title, 15., 0.2, WHITE);
        self.symbol([self.w - 58., self.y, 30., 50.], "chevron.down", 13., SOFT);
        self.tap(f, Help(cmd), title);
        self.y += 64.;
    }
    fn help_editor(&mut self, text: &str, h: f64) {
        self.panel([20., self.y, self.w - 40., h], 14., 0xffffff0e, 0);
        self.node(
            [29., self.y + 6., self.w - 58., h - 12.],
            Item::TextArea(text.into(), true),
        );
        self.y += h + if *self.m.page == Compose { 14. } else { 8. };
    }
    pub(super) fn support(&mut self) {
        let s = &self.m.db.session.support;
        let w = self.w;
        let accent = self.m.db.theme.accent();
        self.y += 8.;
        if !self.m.connected {
            self.caption("Для связи с поддержкой нужен интернет.");
            self.entry("arrow.clockwise", "Обновить подключение", "", Refresh);
            return;
        }
        if !s.notice.is_empty() {
            self.caption(&s.notice)
        }
        if s.writing() {
            self.caption("Отправляем…")
        }
        match self.m.page {
            Support => {
                self.symbol(
                    [20., self.y, 64., 70.],
                    "bubble.left.and.bubble.right",
                    35.,
                    accent,
                );
                self.text(
                    [98., self.y + 2., w - 118., 28.],
                    "Мы на связи",
                    22.,
                    0.4,
                    WHITE,
                );
                self.text(
                    [98., self.y + 32., w - 118., 38.],
                    "Вопросы, ошибки и предложения",
                    15.,
                    0.,
                    SOFT,
                );
                self.y += 86.;
                if s.authorized {
                    let half = (w - 53.) / 2.;
                    self.panel([20., self.y, w - 40., 48.], 22., 0xffffff0e, 0);
                    for (i, label) in ["Мои", "Администрирование"].into_iter().enumerate()
                    {
                        let f = [24. + (half + 5.) * i as f64, self.y + 4., half, 40.];
                        let on = s.admin == (i == 1);
                        self.panel(
                            f,
                            18.,
                            if on {
                                (accent & 0xffffff00) | 33
                            } else {
                                0xffffff0e
                            },
                            if on { (accent & 0xffffff00) | 148 } else { 0 },
                        );
                        self.center(
                            f,
                            label,
                            if w < 330. { 11. } else { 14. },
                            if on { 0.3 } else { 0.2 },
                            if on { accent } else { 0xffffffbf },
                        );
                        self.tap(f, Help(C::Switch(i == 1)), label);
                    }
                    self.y += 64.;
                }
                if !s.admin {
                    let f = [20., self.y, w - 40., 44.];
                    self.panel(f, 22., accent, 0);
                    self.symbol([w / 2. - 90., self.y, 24., 44.], "plus", 15., INK);
                    self.center(
                        [46., self.y, w - 66., 44.],
                        "Создать обращение",
                        15.,
                        0.3,
                        INK,
                    );
                    self.tap(f, Go(Compose), "Создать обращение");
                    self.y += 60.;
                }
                self.help_title(if s.admin {
                    "Все обращения"
                } else {
                    "Мои обращения"
                });
                if s.tickets.is_empty() {
                    if s.busy() {
                        self.node([w / 2. - 20., self.y + 20., 40., 40.], Item::Spinner);
                        self.y += 80.;
                    } else {
                        self.symbol([20., self.y + 30., w - 40., 34.], "tray", 28., SOFT);
                        self.center(
                            [20., self.y + 73., w - 40., 20.],
                            "Нет обращений",
                            15.,
                            0.3,
                            WHITE,
                        );
                        self.center(
                            [20., self.y + 102., w - 40., 18.],
                            if s.admin {
                                "Новые обращения появятся здесь"
                            } else {
                                "Твои обращения появятся здесь"
                            },
                            12.,
                            0.,
                            SOFT,
                        );
                        self.y += 150.;
                    }
                }
                for t in &s.tickets {
                    let (label, icon) = t.status_label();
                    let color = match t.status.as_str() {
                        "resolved" => 0x52d696ff,
                        "closed" => SOFT,
                        _ => accent,
                    };
                    let h = if t.subject.chars().count() as f64 * 8. > w - 118. {
                        79.
                    } else {
                        60.
                    };
                    let f = [20., self.y, w - 40., h];
                    self.symbol([20., self.y, 44., h], icon, 21., color);
                    self.text(
                        [76., self.y + 8., w - 118., h - 37.],
                        &t.subject,
                        15.,
                        0.3,
                        WHITE,
                    );
                    self.text(
                        [76., self.y + h - 25., w - 118., 17.],
                        label,
                        12.,
                        0.,
                        color,
                    );
                    self.symbol([w - 42., self.y, 18., h], "chevron.right", 12., SOFT);
                    if !s.busy() {
                        self.tap(f, Go(Ticket(t.id.clone())), &t.subject);
                    }
                    self.y += h + 2.;
                }
            }
            Compose => {
                self.text(
                    [20., self.y, w - 40., 30.],
                    "Расскажи, чем помочь",
                    22.,
                    0.4,
                    WHITE,
                );
                self.y += 44.;
                self.note(
                    "После создания обращения можно прикрепить изображения и документы до 10 МБ.",
                    15.,
                    2,
                );
                self.help_caption("Тема");
                self.panel([20., self.y, w - 40., 48.], 14., 0xffffff0e, 0);
                self.node(
                    [34., self.y, w - 68., 48.],
                    Item::Input("Кратко опиши вопрос", s.subject.clone(), false),
                );
                self.y += 62.;
                self.help_caption("Категория");
                let (_, label, icon) = CATEGORIES.get(s.category).unwrap_or(&CATEGORIES[0]);
                self.help_menu(label, icon, C::CategoryMenu);
                self.help_caption("Описание");
                self.help_editor(&s.body, 108.);
                self.tap(
                    [20., self.y, w - 40., 44.],
                    Help(C::Create),
                    "Отправить обращение",
                );
                self.y += 44. + 240.;
            }
            Ticket(id) => {
                let Some(t) = s.selected.as_ref().filter(|t| t.id == *id) else {
                    if !s.busy() {
                        self.entry(
                            "arrow.clockwise",
                            "Загрузить обращение",
                            "",
                            Help(C::Refresh),
                        )
                    }
                    return;
                };
                let (label, icon) = t.status_label();
                let title_h = (t.subject.chars().count() as f64 * 12. / (w - 40.))
                    .ceil()
                    .max(1.)
                    * 28.;
                self.text([20., self.y, w - 40., title_h], &t.subject, 22., 0.4, WHITE);
                self.y += title_h + 8.;
                let tint = match t.status.as_str() {
                    "resolved" => 0x52d696ff,
                    "closed" => SOFT,
                    _ => accent,
                };
                self.symbol([20., self.y, 18., 20.], icon, 12., tint);
                self.text([44., self.y, w - 64., 20.], label, 12., 0.2, tint);
                self.y += 38.;
                if s.admin && !s.busy() {
                    self.help_menu(
                        "Изменить статус",
                        "slider.horizontal.3",
                        C::StatusMenu(id.clone()),
                    )
                }
                self.help_title("Переписка");
                let entries = t.messages.as_deref().unwrap_or_default();
                if entries.is_empty() {
                    self.caption("Сообщений пока нет")
                }
                for msg in entries {
                    let staff = msg.author_role == "admin";
                    let own = staff == s.admin;
                    let widest = msg
                        .body
                        .lines()
                        .map(|l| l.chars().count())
                        .max()
                        .unwrap_or(0);
                    let width = (widest as f64 * 9. + 32.).clamp(124., w - 64.);
                    let x = if own { w - 20. - width } else { 20. };
                    let lines: usize = msg
                        .body
                        .split('\n')
                        .map(|l| {
                            l.chars()
                                .count()
                                .max(1)
                                .div_ceil(((width - 30.) / 9.).max(1.) as usize)
                        })
                        .sum();
                    let h = lines.min(12) as f64 * 20. + 56.;
                    self.panel(
                        [x, self.y, width, h],
                        16.,
                        if own {
                            (accent & 0xffffff00) | 31
                        } else {
                            0xffffff0e
                        },
                        0,
                    );
                    self.text(
                        [x + 12., self.y + 8., width - 24., 22.],
                        if staff {
                            "Поддержка"
                        } else if own {
                            "Ты"
                        } else {
                            "Пользователь"
                        },
                        13.,
                        0.3,
                        if own { accent } else { SOFT },
                    );
                    self.node(
                        [x + 7., self.y + 25., width - 14., h - 30.],
                        Item::TextArea(msg.body.clone(), false),
                    );
                    self.y += h + 16.;
                }
                let files = t.attachments.as_deref().unwrap_or_default();
                if !files.is_empty() {
                    self.help_title("Вложения")
                }
                for file in files {
                    let f = [20., self.y, w - 40., 64.];
                    self.symbol([20., self.y, 36., 64.], "doc", 22., accent);
                    self.text([68., self.y, w - 122., 40.], &file.name, 15., 0., WHITE);
                    self.text(
                        [68., self.y + 42., w - 122., 18.],
                        format!("{} КБ", file.size.div_ceil(1024)),
                        12.,
                        0.,
                        SOFT,
                    );
                    self.symbol([w - 44., self.y, 24., 64.], "arrow.down.to.line", 15., SOFT);
                    self.tap(
                        f,
                        Help(C::Download(id.clone(), file.id.clone())),
                        &file.name,
                    );
                    self.y += 80.;
                }
                if t.status == "closed" {
                    self.symbol([20., self.y, 22., 26.], "lock", 12., SOFT);
                    self.text(
                        [50., self.y, w - 70., 26.],
                        "Обращение закрыто",
                        12.,
                        0.,
                        SOFT,
                    );
                    self.y += 32.;
                } else if !s.busy() {
                    self.help_editor(&s.reply, 68.);
                    if let Some(file) = &s.upload {
                        self.caption(&format!(
                            "{} · {} КБ",
                            file.name,
                            file.bytes.len().div_ceil(1024)
                        ));
                        self.primary("Отправить вложение", Help(C::SendFile(id.clone())));
                        self.entry("xmark", "Убрать вложение", "", Help(C::DiscardFile))
                    } else {
                        self.icon(
                            [20., self.y, 44., 44.],
                            "paperclip",
                            21.,
                            WHITE,
                            Help(C::AttachMenu(id.clone())),
                            "Прикрепить файл",
                        );
                        self.text([66., self.y, w - 155., 44.], "До 10 МБ", 13., 0., SOFT);
                        let f = [w - 64., self.y, 44., 44.];
                        self.tap(f, Help(C::Reply(id.clone())), "Отправить сообщение");
                        self.y += 54.;
                    }
                    self.y += 245.;
                }
            }
            _ => {}
        }
    }
}

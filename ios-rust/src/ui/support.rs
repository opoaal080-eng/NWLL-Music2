use super::*;
use crate::support::{Command as C, CATEGORIES};

impl Draw<'_> {
    fn help_title(&mut self, title: &str) {
        self.text([20., self.y, self.w - 90., 44.], title, 19., 0.35, WHITE);
        if !self.m.db.session.support.busy() {
            self.icon(
                [self.w - 62., self.y, 44., 44.],
                "arrow.clockwise",
                18.,
                WHITE,
                Help(C::Refresh),
                "Обновить",
            )
        }
        self.y += 50.;
    }
    fn help_menu(&mut self, title: &str, icon: &'static str, cmd: C) {
        let f = [20., self.y, self.w - 40., 50.];
        self.panel(f, 15., PANEL, 0xffffff22);
        self.symbol([30., self.y, 31., 50.], icon, 17., self.m.db.theme.accent());
        self.text([68., self.y, self.w - 134., 50.], title, 15., 0.2, WHITE);
        self.symbol([self.w - 58., self.y, 30., 50.], "chevron.down", 13., SOFT);
        self.tap(f, Help(cmd), title);
        self.y += 59.;
    }
    fn help_editor(&mut self, text: &str, h: f64) {
        self.panel([20., self.y, self.w - 40., h], 16., GLASS, 0xffffff18);
        self.node(
            [30., self.y + 4., self.w - 60., h - 8.],
            Item::TextArea(text.into(), true),
        );
        self.y += h + 12.;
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
        if s.busy() {
            self.caption(if s.writing() {
                "Отправляем…"
            } else {
                "Загружаем…"
            })
        }
        match self.m.page {
            Support => {
                self.symbol(
                    [20., self.y, 60., 75.],
                    "bubble.left.and.bubble.right",
                    32.,
                    accent,
                );
                self.text(
                    [90., self.y + 3., w - 110., 30.],
                    "Мы на связи",
                    22.,
                    0.4,
                    WHITE,
                );
                self.text(
                    [90., self.y + 32., w - 110., 38.],
                    "Вопросы, ошибки и предложения",
                    14.,
                    0.,
                    SOFT,
                );
                self.y += 86.;
                if s.authorized {
                    let half = (w - 40.) / 2.;
                    for (i, label) in ["Мои", "Администрирование"].into_iter().enumerate()
                    {
                        let f = [20. + half * i as f64, self.y, half, 44.];
                        if s.admin == (i == 1) {
                            self.panel(f, 18., GLASS, 0xffffff20)
                        }
                        self.center(f, label, if w < 365. { 12. } else { 14. }, 0.25, WHITE);
                        self.tap(f, Help(C::Switch(i == 1)), label)
                    }
                    self.y += 56.;
                }
                if !s.admin {
                    self.primary("Создать обращение", Go(Compose))
                }
                self.help_title(&format!(
                    "{} · {}",
                    if s.admin {
                        "Все обращения"
                    } else {
                        "Мои обращения"
                    },
                    s.tickets.len()
                ));
                if s.tickets.is_empty() && !s.busy() && s.notice.is_empty() {
                    self.symbol([20., self.y + 24., w - 40., 46.], "tray", 28., SOFT);
                    self.center(
                        [20., self.y + 74., w - 40., 28.],
                        "Нет обращений",
                        16.,
                        0.3,
                        WHITE,
                    );
                    self.center(
                        [20., self.y + 103., w - 40., 28.],
                        "Новые обращения появятся здесь",
                        13.,
                        0.,
                        SOFT,
                    );
                    self.y += 150.
                }
                for t in &s.tickets {
                    let (label, icon) = t.status_label();
                    let color = match t.status.as_str() {
                        "resolved" => 0x52d696ff,
                        "closed" => SOFT,
                        _ => accent,
                    };
                    let f = [18., self.y, w - 36., 70.];
                    self.symbol([22., self.y, 43., 70.], icon, 20., color);
                    self.text(
                        [74., self.y + 4., w - 132., 39.],
                        &t.subject,
                        15.,
                        0.23,
                        WHITE,
                    );
                    self.text([74., self.y + 44., w - 132., 22.], label, 13., 0., color);
                    self.symbol([w - 49., self.y, 27., 70.], "chevron.right", 12., DIM);
                    self.tap(f, Go(Ticket(t.id.clone())), &t.subject);
                    self.y += 72.;
                }
            }
            Compose => {
                self.heading("Расскажи, чем помочь");
                self.caption(
                    "Фото и документы до 10 МБ можно прикрепить после создания обращения.",
                );
                if !s.busy() {
                    self.caption("Тема");
                    self.field(
                        "text.alignleft",
                        "Кратко опиши вопрос",
                        &s.subject,
                        false,
                        None,
                    );
                    self.caption("Категория");
                    let (_, label, icon) = CATEGORIES.get(s.category).unwrap_or(&CATEGORIES[0]);
                    self.help_menu(label, icon, C::CategoryMenu);
                    self.caption("Описание");
                    self.help_editor(&s.body, 122.);
                    self.primary("Отправить обращение", Help(C::Create));
                    self.y += 255.;
                }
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
                self.text([20., self.y, w - 40., 58.], &t.subject, 21., 0.36, WHITE);
                self.y += 60.;
                self.symbol([20., self.y, 26., 28.], icon, 15., accent);
                self.text([52., self.y, w - 76., 28.], label, 14., 0.2, accent);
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
                    let x = if own { 46. } else { 20. };
                    let lines: usize = msg
                        .body
                        .split('\n')
                        .map(|l| {
                            l.chars()
                                .count()
                                .max(1)
                                .div_ceil(((w - 100.) / 9.).max(1.) as usize)
                        })
                        .sum();
                    let h = lines.min(12) as f64 * 20. + 56.;
                    self.panel(
                        [x, self.y, w - 66., h],
                        16.,
                        if own {
                            (accent & 0xffffff00) | 38
                        } else {
                            PANEL
                        },
                        0,
                    );
                    self.text(
                        [x + 14., self.y + 6., w - 94., 23.],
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
                        [x + 9., self.y + 26., w - 84., h - 30.],
                        Item::TextArea(msg.body.clone(), false),
                    );
                    self.y += h + 12.;
                }
                let files = t.attachments.as_deref().unwrap_or_default();
                if !files.is_empty() {
                    self.heading("Вложения")
                }
                for file in files {
                    self.entry(
                        "doc",
                        &file.name,
                        &format!("{} КБ", file.size.div_ceil(1024)),
                        Help(C::Download(id.clone(), file.id.clone())),
                    )
                }
                if t.status == "closed" {
                    self.caption("Обращение закрыто")
                } else if !s.busy() {
                    self.caption(if s.admin {
                        "Ответ пользователю"
                    } else {
                        "Дополнить обращение"
                    });
                    self.help_editor(&s.reply, 87.);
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
                        self.panel(f, 22., WHITE, 0);
                        self.icon(
                            f,
                            "arrow.up",
                            19.,
                            INK,
                            Help(C::Reply(id.clone())),
                            "Отправить сообщение",
                        );
                        self.y += 54.;
                    }
                    self.y += 245.;
                }
            }
            _ => {}
        }
    }
}

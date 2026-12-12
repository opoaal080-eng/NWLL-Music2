use super::*;
use crate::support::{status_name, CATEGORIES};

impl Draw<'_> {
    fn support_input(&mut self, hint: &'static str, text: &str, height: f64) {
        let y = self.y;
        self.panel([18., y, self.w - 36., height], 16., GLASS, 0xffffff25);
        if text.is_empty() {
            self.text([30., y - 25., self.w - 60., 23.], hint, 12., 0.1, SOFT);
        }
        self.node([26., y + 6., self.w - 52., height - 12.], Item::Input(hint, text.to_owned(), false));
        self.y += height + 12.;
    }
    // Allocate enough vertical space for messages, including explicit line breaks.
    fn support_message(&mut self, body: &str, author: &str) {
        let w = self.w;
        let width = w - 76.;
        let columns = (width / 9.).floor().max(12.) as usize;
        let lines: usize = body.split('\n').map(|line| line.chars().count().max(1).div_ceil(columns)).sum();
        let height = 50. + lines as f64 * 24.;
        self.panel([18., self.y, w - 36., height], 16., PANEL, 0);
        self.text([30., self.y + 8., w - 60., 22.], author, 12., 0.3, SOFT);
        self.text([30., self.y + 33., w - 60., height - 41.], body, 15., 0., WHITE);
        self.y += height + 10.;
    }
    pub(super) fn support(&mut self) {
        let s = &self.m.db.session.support;
        let connected = self.m.connected;
        match self.m.page {
            Support => {
                self.heading("Мы на связи");
                self.caption("Вопросы, ошибки и предложения");
                if connected && !s.writing {
                    self.primary("Создать обращение", Go(SupportCompose));
                    self.entry("arrow.clockwise", "Обновить обращения", "", RefreshSupport);
                }
                self.heading("Мои обращения");
                if s.loading { self.caption("Загружаем обращения…"); }
                if !connected { self.caption("Нет подключения к серверу"); }
                if s.tickets.is_empty() && !s.loading { self.caption("Нет обращений"); }
                for ticket in s.tickets.iter().skip(self.m.offset).take(40) {
                    let y = self.y;
                    let w = self.w;
                    self.symbol([22., y, 42., 66.], "bubble.left", 20., WHITE);
                    self.text([70., y + 5., w - 118., 32.], &ticket.subject, 15., 0.27, WHITE);
                    self.text([70., y + 37., w - 118., 22.], status_name(&ticket.status), 12., 0., SOFT);
                    self.symbol([w - 48., y, 28., 66.], "chevron.right", 12., DIM);
                    self.tap([18., y, w - 36., 66.], Go(SupportTicket(ticket.id.clone())), &ticket.subject);
                    self.y += 70.;
                }
                if self.m.offset > 0 { self.primary("Предыдущие", More(self.m.offset.saturating_sub(40))); }
                if self.m.offset + 40 < s.tickets.len() { self.primary("Следующие", More(self.m.offset + 40)); }
            }
            SupportCompose => {
                self.heading("Расскажи, чем помочь");
                if s.writing {
                    self.caption("Отправляем обращение…");
                    return;
                }
                self.field("textformat", "Тема обращения", &s.subject, false, None);
                let category = s.category.min(CATEGORIES.len()-1);
                self.entry(CATEGORIES[category].2, "Категория", CATEGORIES[category].0, SupportCategories);
                if s.choose_category {
                    for (i, (name, _, icon)) in CATEGORIES.iter().enumerate() {
                        self.entry(if i==category {"checkmark"} else {*icon}, name, "", SupportCategory(i));
                    }
                }
                self.heading("Описание");
                self.support_input("Что произошло?", &s.body, 132.);
                if connected { self.primary("Отправить обращение", SendSupport); }
                else { self.caption("Для отправки нужна сеть"); }
            }
            SupportTicket(id) => {
                if connected && !s.writing {
                    self.entry("arrow.clockwise", "Обновить обращение", "", RefreshSupport);
                }
                if s.opening.as_deref() == Some(id.as_str()) { self.caption("Загружаем обращение…"); }
                let Some(ticket) = s.details.get(id) else { return; };
                self.support_message(&ticket.subject, status_name(&ticket.status));
                self.heading("Переписка");
                if let Some(messages) = &ticket.messages {
                    for message in messages {
                        self.support_message(&message.body, if message.author_role=="admin" {"Поддержка"} else {"Ты"});
                    }
                    if messages.is_empty() { self.caption("Сообщений пока нет"); }
                } else { self.caption("Сообщений пока нет"); }
                if let Some(attachments) = &ticket.attachments {
                    if !attachments.is_empty() {
                        self.heading("Вложения");
                        for file in attachments {
                            self.support_message(&file.name, &format!("Документ · {} КБ", file.size.div_ceil(1024)));
                        }
                        self.caption("Открытие и загрузка вложений пока не перенесены");
                    }
                }
                if ticket.status == "closed" { self.caption("Обращение закрыто"); }
                else if s.writing { self.caption("Отправляем сообщение…"); }
                else if connected && s.opening.is_none() {
                    self.heading("Дополнить обращение");
                    self.support_input("Сообщение", s.replies.get(id).map_or("", String::as_str), 108.);
                    self.primary("Отправить сообщение", ReplySupport(id.clone()));
                }
            }
            _ => {}
        }
    }
}

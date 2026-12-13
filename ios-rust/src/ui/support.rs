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
                let y=self.y;let w=self.w;
                self.panel([20.,y,64.,64.],22.,GLASS,0);
                self.symbol([20.,y,64.,64.],"bubble.left.and.bubble.right",28.,WHITE);
                self.text([98.,y+3.,w-118.,32.],"Мы на связи",24.,0.4,WHITE);
                self.text([98.,y+35.,w-118.,30.],"Вопросы, ошибки и предложения",13.,0.,SOFT);
                self.y+=82.;
                if connected && s.is_admin && !s.loading && s.opening.is_none() && !s.writing && !s.attachment_busy {
                    self.feature_segments(&[("Мои",!s.admin_mode,SupportMode(false)),("Администрирование",s.admin_mode,SupportMode(true))]);
                }
                if connected && !s.writing {
                    if !s.admin_mode { self.primary("Создать обращение", Go(SupportCompose)); }
                }
                let y=self.y;let w=self.w;
                self.text([20.,y,w-126.,44.],if s.admin_mode {"Все обращения"} else {"Мои обращения"},17.,0.34,WHITE);
                self.center([w-110.,y,40.,44.],s.tickets.len().to_string(),13.,0.,SOFT);
                if connected&&!s.loading&&!s.writing{self.icon([w-64.,y,44.,44.],"arrow.clockwise",17.,WHITE,RefreshSupport,"Обновить обращения");}
                self.y+=50.;
                if s.loading { self.caption("Загружаем обращения…"); }
                if !connected { self.caption("Нет подключения к серверу"); }
                if s.tickets.is_empty() && !s.loading {
                    let y=self.y;let w=self.w;self.symbol([20.,y+10.,w-40.,44.],"tray",28.,SOFT);
                    self.center([20.,y+56.,w-40.,28.],"Нет обращений",15.,0.32,WHITE);
                    self.center([20.,y+86.,w-40.,30.],if s.admin_mode{"Новые обращения появятся здесь"}else{"Твои обращения появятся здесь"},13.,0.,SOFT);self.y+=132.;
                }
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
                self.caption("После создания обращения можно прикрепить изображения и документы до 10 МБ.");
                self.text([20.,self.y,self.w-40.,24.],"Тема",13.,0.2,SOFT);self.y+=28.;
                self.field("textformat", "Тема обращения", &s.subject, false, None);
                let category = s.category.min(CATEGORIES.len()-1);
                self.text([20.,self.y,self.w-40.,24.],"Категория",13.,0.2,SOFT);self.y+=28.;
                self.entry(CATEGORIES[category].2, CATEGORIES[category].0, "", SupportCategories);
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
                if s.is_admin && s.admin_mode && connected && !s.writing && s.opening.is_none() && !s.attachment_busy {
                    self.entry("slider.horizontal.3", "Изменить статус", status_name(&ticket.status), SupportStatusMenu);
                    if s.status_menu {
                        for status in crate::support::STATUSES {
                            self.entry(if ticket.status == status {"checkmark"} else {"circle"}, status_name(status), "", SetSupportStatus(id.clone(),status.into()));
                        }
                    }
                }
                self.heading("Переписка");
                if let Some(messages) = &ticket.messages {
                    for message in messages {
                        self.support_message(&message.body, if message.author_role=="admin" {"Поддержка"} else if s.admin_mode {"Пользователь"} else {"Ты"});
                    }
                    if messages.is_empty() { self.caption("Сообщений пока нет"); }
                } else { self.caption("Сообщений пока нет"); }
                if let Some(attachments) = &ticket.attachments {
                    if !attachments.is_empty() {
                        self.heading("Вложения");
                        for file in attachments {
                            self.support_message(&file.name, &format!("Документ · {} КБ", file.size.div_ceil(1024)));
                            if connected && !s.writing && !s.attachment_busy && s.opening.is_none() {
                                self.entry("arrow.down.to.line", "Открыть файл", "", OpenSupportFile(id.clone(),file.id.clone()));
                            }
                        }
                    }
                }
                if s.attachment_busy { self.caption("Работа с вложением…"); }
                if ticket.status == "closed" { self.caption("Обращение закрыто"); }
                else if s.writing { self.caption("Отправляем сообщение…"); }
                else if connected && s.opening.is_none() {
                    if !s.attachment_busy { self.entry("paperclip", "Прикрепить файл", "До 10 МБ", PickSupportFile(id.clone())); }
                    self.heading(if s.admin_mode {"Ответ пользователю"} else {"Дополнить обращение"});
                    self.support_input("Сообщение", s.replies.get(id).map_or("", String::as_str), 108.);
                    if !s.attachment_busy { self.primary("Отправить сообщение", ReplySupport(id.clone())); }
                }
            }
            _ => {}
        }
    }
}

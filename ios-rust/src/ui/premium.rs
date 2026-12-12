use super::*;

impl Draw<'_> {
    fn premium_text(&mut self, text: &str) {
        let width = self.w - 44.;
        let columns = (width / 8.5).floor().max(12.) as usize;
        let lines: usize = text.split('\n').map(|l| l.chars().count().max(1).div_ceil(columns)).sum();
        let height = (lines as f64 * 24. + 12.).max(40.);
        self.text([22., self.y, width, height], text, 14., 0., SOFT);
        self.y += height + 8.;
    }
    pub(super) fn premium(&mut self) {
        let s = &self.m.db.session.premium;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        let active = s.active(now);
        self.symbol([20., self.y + 8., 64., 64.], if active {"checkmark.seal.fill"} else {"star"}, 39., WHITE);
        self.text([98., self.y + 4., self.w - 120., 70.], if active {
            if s.family(now) {"Семейный Premium активен"} else {"Подписка активна"}
        } else if s.busy {"Проверяем подписку"} else if s.failed || s.status.is_none() || s.access.is_none() {"Не удалось проверить подписку"} else {"Nightwell Premium"}, 21., 0.4, WHITE);
        self.y += 88.;
        if active {
            self.premium_text("Статус подписки подтверждён сервером.");
            if let Some(t) = s.expiry(now) {
                let days = ((t - now as f64) / 86400.).max(0.).ceil() as u64;
                self.caption(&format!("Осталось дней: {days}"));
            }
            if s.family(now) {
                self.premium_text("Premium предоставляет владелец семьи. Оплата и автопродление управляются из его аккаунта.");
            } else if let Some(r) = &s.renewal {
                self.caption(if r.auto_renewal == "disabled" {"Автопродление отключено"} else if r.has_lava_subscription {"Автопродление доступно для управления"} else {"Нет подтверждённой подписки с автопродлением"});
                if self.m.connected && s.can_cancel(now) {
                    if s.confirm_cancel {
                        self.premium_text("Отключить будущие списания? Premium останется доступен до конца оплаченного периода.");
                        self.primary("Отключить автопродление", ConfirmCancelPremium);
                        self.entry("xmark", "Оставить включённым", "", DismissCancelPremium);
                    } else { self.entry("creditcard", "Отключить автопродление", "", AskCancelPremium); }
                }
            } else { self.caption("Статус автопродления недоступен"); }
        } else if !s.busy && !s.failed && s.status.is_some() && s.access.is_some() {
            if s.status.as_ref().is_some_and(|v| v.test_premium) { self.premium_text("Тестовый платёж не активирует платную подписку."); }
            self.premium_text("Музыку можно слушать бесплатно. Стоимость и срок подписки проверяются на странице оплаты Lava.top.");
            self.entry("doc.text", "Условия Premium", if s.terms {"Свернуть"} else {""}, PremiumTerms);
            if s.terms {
                for part in crate::premium::TERMS.split("\n\n") { self.premium_text(part); }
            }
            if self.m.connected {
                if s.payment_url.is_some() {
                    self.premium_text("Ожидаем подтверждения оплаты. Не создавай повторный счёт, пока проверяешь предыдущий.");
                    self.entry("arrow.up.right", "Открыть страницу оплаты", "", OpenPremiumCheckout);
                } else {
                    self.toggle_row("Согласие с условиями Premium", s.consent, PremiumConsent);
                    if s.can_checkout(now) { self.primary("Перейти к оплате", StartPremiumCheckout); }
                }
            }
        }
        self.entry("square.grid.2x2", "Функции Premium", if s.features {"Свернуть"} else {""}, PremiumFeatures);
        if s.features {
            for (name, hint) in [
                ("Скачивания", "Меню трека → Скачать"),
                ("Эквалайзер", "Меню полного плеера → Звук трека"),
                ("Оформление", "Настройки → Кастомизация"),
                ("Умные плейлисты", "Медиатека → Плейлисты"),
                ("Music Identity", "Профиль → История аккаунта"),
            ] { self.heading(name); self.premium_text(hint); }
        }
        if s.busy { self.caption("Выполняется запрос…"); }
        else if self.m.connected {
            self.entry("arrow.clockwise", "Обновить статус", "", RefreshPremium);
            self.entry("checkmark.circle", "Проверить оплату", "", VerifyPremiumPayment);
        } else { self.caption("Нет подключения к серверу"); }
    }
}

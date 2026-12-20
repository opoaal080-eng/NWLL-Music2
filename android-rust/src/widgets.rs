use super::*;

// Remote widgets are opt-in per account. Android launcher widgets stay local.
#[derive(Default)]
pub(super) struct Sync {
    last: Option<(String, String, String, bool, ui::Theme)>,
    retry_at: u64,
    automatic: bool,
}
impl App {
    pub(super) fn widget_action(&mut self, action: Action) {
        use Action::*;
        let revoke = matches!(action, WidgetRevoke);
        if self.page
            != if revoke {
                Page::RevokeWidgets
            } else {
                Page::Widgets
            }
        {
            return;
        }
        if self.db.session.services.widget_busy {
            return;
        }
        if !self.online || !self.signed() || self.preview {
            self.notice = "Для этого нужно подключение к Nightwell".into();
            return;
        }
        match action {
            WidgetRefresh => {
                self.publish_widget(false);
                return;
            }
            WidgetClaim => {
                let Some(code) = music::preferences::widget_code(&self.input(0)) else {
                    self.db.session.services.widget_message =
                        "Проверь код. В нём должно быть 16 символов.".into();
                    return;
                };
                self.send(Job::Widget(false), json!({"code":code}));
            }
            WidgetRevoke => {
                self.act(Back);
                self.send(Job::Widget(true), json!({}));
            }
            _ => return,
        }
        self.db.session.services.widget_busy = true;
        self.db.session.services.widget_message = "Ждём ответа сервера…".into();
    }

    pub(super) fn sync_widgets(&mut self, time: u64) {
        if self.db.widget_sync
            && self.online
            && self.signed()
            && !self.preview
            && !self.db.session.services.widget_busy
            && time >= self.widgets.retry_at
        {
            self.publish_widget(true);
        }
    }

    fn publish_widget(&mut self, automatic: bool) {
        let t = self
            .db
            .queue
            .current()
            .and_then(|id| self.db.tracks.get(id));
        let (id, title, artist) = match t {
            Some(t) if !music::offline::local(&t.id) => {
                (t.id.as_str(), t.title.as_str(), t.artist.as_str())
            }
            _ if automatic => ("", "", ""),
            _ => {
                self.db.session.services.widget_message =
                    "Выбери трек из каталога. Личные записи остаются на устройстве.".into();
                return;
            }
        };
        let playing = !id.is_empty() && self.playing;
        let theme = self.db.theme;
        if automatic
            && self.widgets.last.as_ref().is_some_and(|(i, t, a, p, v)| {
                i == id && t == title && a == artist && *p == playing && *v == theme
            })
        {
            return;
        }
        self.widgets.last = Some((id.into(), title.into(), artist.into(), playing, theme));
        self.widgets.automatic = automatic;
        self.db.session.services.widget_busy = true;
        if !automatic {
            self.db.session.services.widget_message = "Обновляем данные…".into();
        }
        let body = json!({"track_id":id.chars().take(100).collect::<String>(),
            "title":title.chars().take(180).collect::<String>(), "artist":artist.chars().take(180).collect::<String>(),
            "playing":playing, "theme":if theme==ui::Theme::Vice {"vice"} else {"standard"}});
        self.send(Job::WidgetState, body);
    }

    pub(super) fn widget_reply(&mut self, job: Job, status: isize, v: &Value) {
        let ok = (200..300).contains(&status) && v["ok"] == true;
        let s = &mut self.db.session.services;
        s.widget_busy = false;
        s.widget_message = match job {
            Job::Widget(revoke) if ok => {
                self.widgets = Sync::default();
                self.db.widget_sync = !revoke;
                self.save = true;
                s.widget_draft.clear();
                if self.page == Page::Widgets {
                    self.fields.clear();
                }
                if revoke {
                    "Доступ отозван. Виджеты на этом телефоне продолжат работать."
                } else {
                    "Виджет подключён. Данные обновляются автоматически."
                }
            }
            // An expired pairing code returns 401 even with a valid user session.
            Job::Widget(false) if status == 401 => {
                "Код истёк или уже использован. Запроси новый код."
            }
            Job::Widget(false) if status == 409 => "Этот виджет уже подключён.",
            Job::Widget(true) => "Не удалось отозвать доступ. Попробуй ещё раз.",
            Job::WidgetState if !ok => {
                self.widgets.last = None;
                self.widgets.retry_at = now() + 60;
                "Не удалось обновить данные виджета."
            }
            Job::WidgetState if self.widgets.automatic => return,
            Job::WidgetState => "Данные отправлены.",
            _ => "Не удалось подключить виджет. Проверь код и сеть.",
        }
        .into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    #[test]
    fn local_recordings_clear_remote_metadata_and_back_off_on_error() {
        let mut a = App::new(std::env::temp_dir(), true);
        a.preview = false;
        a.db.widget_sync = true;
        let mut track = a.db.tracks[a.db.queue.current().unwrap()].clone();
        track.id = "local_1".into();
        a.db.queue.ids[0] = track.id.clone();
        a.db.tracks.insert(track.id.clone(), track);
        a.sync_widgets(now());
        let Some(Effect::Http(r)) = a.pending.pop() else {
            panic!()
        };
        for key in ["track_id", "title", "artist"] {
            assert_eq!(r.body[key], "");
        }
        assert_eq!(r.body["playing"], false);
        a.receive(r.job, 503, json!({}));
        a.sync_widgets(now());
        assert!(a.pending.is_empty());
        a.sync_widgets(now() + 65);
        assert_eq!(a.pending.len(), 1);
    }
    #[test]
    fn pairing_is_explicit_scoped_and_revocable() {
        let mut a = App::new(std::env::temp_dir(), true);
        a.preview = false;
        a.act(Go(Page::Widgets));
        a.act(WidgetRevoke);
        a.act(WidgetClaim);
        a.sync_widgets(now());
        assert!(a.pending.is_empty());
        a.fields.push("abcd-1234-abcd-1234".into());
        a.act(WidgetClaim);
        let Some(Effect::Http(r)) = a.pending.pop() else {
            panic!()
        };
        assert_eq!(r.body["code"], "ABCD1234ABCD1234");
        a.receive(r.job, 401, json!({}));
        assert!(a.signed() && !a.db.widget_sync);
        a.act(WidgetClaim);
        a.pending.clear();
        a.receive(Job::Widget(false), 200, json!({"ok":true}));
        assert!(a.fields.is_empty() && a.db.widget_sync);
        a.sync_widgets(now());
        a.sync_widgets(now());
        assert_eq!(a.pending.len(), 1);
        let Some(Effect::Http(r)) = a.pending.pop() else {
            panic!()
        };
        assert_eq!(r.body["track_id"], a.db.queue.current().unwrap());
        a.receive(r.job, 200, json!({"ok":true}));
        a.sync_widgets(now());
        assert!(a.pending.is_empty());
        a.act(Go(Page::RevokeWidgets));
        a.act(WidgetRevoke);
        assert!(a.page == Page::Widgets);
        a.receive(Job::Widget(true), 200, json!({"ok":true}));
        assert!(!a.db.widget_sync);
    }
}

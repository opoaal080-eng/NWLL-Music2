use super::*;
use crate::{
    preferences::{room_code, room_position, widget_code},
    ui::Action,
};

impl App {
    pub(super) unsafe fn service_action(&mut self, action: Action) {
        use Action::*;
        if !self.connected || self.account.is_empty() {
            self.notice = "Для этого нужна сеть".into();
            return;
        }
        let input = self.input(0);
        let s = &mut self.db.session.services;
        match action {
            PremiumRefresh => {
                self.get(Job::Premium);
                self.get(Job::Access);
                self.get(Job::Renewal);
            }
            ManagePremium => {
                let url: Obj = msg_send![class!(NSURL),URLWithString:&*ns(ORIGIN)];
                let app: Obj = msg_send![class!(UIApplication), sharedApplication];
                let options: Obj = msg_send![class!(NSDictionary), dictionary];
                let _: () = msg_send![app,openURL:url,options:options,completionHandler:null_mut::<AnyObject>()];
            }
            WidgetClaim | WidgetRevoke if !s.widget_busy => {
                let revoke = matches!(action, WidgetRevoke);
                if (revoke && self.page != Page::RevokeWidgets)
                    || (!revoke && self.page != Page::Widgets)
                {
                    return;
                }
                let body = if revoke {
                    json!({})
                } else if let Some(code) = widget_code(&input) {
                    json!({"code":code})
                } else {
                    self.notice = "Введи 16 символов кода виджета".into();
                    return;
                };
                s.widget_busy = true;
                s.widget_message = "Ожидаем подтверждения сервера…".into();
                if revoke {
                    self.act(Back)
                }
                self.send(Job::Widget(revoke), body)
            }
            WidgetRefresh if !s.widget_busy && self.page == Page::Widgets => {
                let Some(t) = self
                    .db
                    .queue
                    .current()
                    .and_then(|id| self.db.tracks.get(id))
                else {
                    s.widget_message = "Выбери трек для обновления виджета.".into();
                    return;
                };
                if crate::offline::local(&t.id) {
                    s.widget_message = "Личные записи остаются на устройстве.".into();
                    return;
                }
                let theme = if self.db.theme == crate::ui::Theme::Vice {
                    "vice"
                } else {
                    "standard"
                };
                let body = json!({"track_id":t.id.chars().take(100).collect::<String>(),"artist":t.artist.chars().take(180).collect::<String>(),"title":t.title.chars().take(180).collect::<String>(),"playing":self.player.playing,"theme":theme});
                s.widget_busy = true;
                s.widget_message = "Обновляем данные…".into();
                self.send(Job::WidgetState, body)
            }
            Room(create) if self.page == Page::Together && s.room.is_empty() && !s.room_busy => {
                let code = if create {
                    String::new()
                } else if let Some(code) = room_code(&input) {
                    code
                } else {
                    self.notice = "Введи код комнаты из 24 символов или ссылку Nightwell".into();
                    return;
                };
                s.room_busy = true;
                self.send(
                    Job::Together(code, if create { "create" } else { "join" }),
                    json!({}),
                )
            }
            InviteRoom if !s.room.is_empty() => {
                let link = ns(&format!("{ORIGIN}/?together={}", s.room));
                self.share_item(Retained::as_ptr(&link) as Obj)
            }
            SendToRoom | RoomCommand(_) | LeaveRoom if !s.room.is_empty() && !s.room_busy => {
                let (task, body) = match action {
                    LeaveRoom => ("leave", json!({})),
                    RoomCommand(cmd) => ("command", json!({"action":cmd})),
                    _ => {
                        let Some(id) = self
                            .db
                            .queue
                            .current()
                            .filter(|id| !crate::offline::local(id))
                        else {
                            self.notice = "Выбери трек из каталога".into();
                            return;
                        };
                        ("command", json!({"action":"track","track_id":id}))
                    }
                };
                let code = s.room.clone();
                s.room_busy = true;
                self.send(Job::Together(code, task), body)
            }
            SaveListImport if self.page == Page::TransferList => {
                let name = input.trim();
                if !(1..=80).contains(&name.chars().count()) {
                    self.notice = "Введи название плейлиста от 1 до 80 символов".into();
                    return;
                }
                s.import_name = name.into();
                let ids = s.imported.clone();
                self.begin_transfer(crate::batch::Step::Create(name.into()), ids)
            }
            _ => {}
        }
    }
    pub(super) unsafe fn poll_room(&mut self) {
        let s = &mut self.db.session.services;
        if !self.connected
            || s.room.is_empty()
            || s.room_busy
            || s.last_poll
                .is_some_and(|t| t.elapsed() < Duration::from_millis(1500))
        {
            return;
        }
        s.last_poll = Some(Instant::now());
        s.room_busy = true;
        let code = s.room.clone();
        self.get(Job::Together(code, "read"))
    }
    pub(super) unsafe fn room_reply(
        &mut self,
        code: String,
        task: &str,
        status: isize,
        v: Value,
    ) -> bool {
        let here = self.page == Page::Together;
        let s = &mut self.db.session.services;
        s.room_busy = false;
        if task != "join" && s.room != code {
            return false;
        }
        if !(200..300).contains(&status) || v["ok"] == false {
            if here {
                self.notice = "Не удалось обновить комнату".into()
            }
            if matches!(status, 403 | 404) && task == "read" {
                s.room.clear()
            }
            return here;
        }
        if task == "leave" {
            s.room.clear();
            s.last_poll = None;
            return here;
        }
        if task == "command" {
            s.last_poll = None;
            return false;
        }
        let room = &v["room"];
        let Some(next) = room["code"]
            .as_str()
            .and_then(room_code)
            .filter(|id| task == "create" || *id == code)
        else {
            if here {
                self.notice = "Не удалось прочитать ответ комнаты".into()
            }
            return here;
        };
        s.room = next;
        s.members = room["members"].as_array().map_or(0, Vec::len);
        let playing = room["playing"] == true;
        s.playing = playing;
        if task == "create"
            && self
                .db
                .queue
                .current()
                .is_some_and(|id| !crate::offline::local(id))
        {
            self.service_action(Action::SendToRoom);
            return true;
        }
        let Ok(track) = serde_json::from_value::<Track>(room["track"].clone()) else {
            return here;
        };
        if track.id.is_empty() || crate::offline::local(&track.id) {
            return here;
        }
        let expected = room_position(room);
        if self.db.queue.current() != Some(&track.id) {
            let mut list =
                serde_json::from_value::<Vec<Track>>(room["queue"].clone()).unwrap_or_default();
            if !list.iter().any(|t| t.id == track.id) {
                list.insert(0, track.clone())
            }
            let ids = self.db.merge(list);
            let Some(index) = ids.iter().position(|id| *id == track.id) else {
                return here;
            };
            self.report(true);
            self.db.queue.start(&ids, index, false);
            self.db.queue.position = expected;
            self.start_at(None, playing);
            return true;
        }
        if (expected - self.db.queue.position).abs() > 1.5 {
            self.seek(expected - self.db.queue.position)
        }
        if self.player.playing != playing {
            self.toggle();
            return true;
        }
        here
    }
    pub(super) unsafe fn read_list(&mut self, path: &Path) {
        if self.page != Page::TransferList {
            return;
        }
        let Ok(raw) = path.symlink_metadata().and_then(|m| {
            if !m.is_file() || m.len() > 2 * 1024 * 1024 {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
            fs::read_to_string(path)
        }) else {
            self.notice = "Нужен файл UTF-8 размером до 2 МБ".into();
            self.draw();
            return;
        };
        let (ids, miss) = crate::preferences::match_list(&self.db, &raw);
        let s = &mut self.db.session.services;
        s.imported = ids;
        s.unmatched = miss;
        s.file_name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if s.import_name.is_empty() {
            s.import_name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .chars()
                .take(80)
                .collect()
        }
        self.draw()
    }
}

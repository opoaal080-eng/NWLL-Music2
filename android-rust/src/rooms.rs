use super::*;
use music::library::Track;
use music::{
    preferences::{room_code, room_position},
    ui::Action,
};
use std::time::{Duration, Instant};

impl App {
    pub(super) fn service_action(&mut self, action: Action) {
        use Action::*;
        if self.preview || !self.online || self.session.account.is_empty() {
            self.notice = "Для этого нужна сеть".into();
            return;
        }
        let input = self.input(0);
        let s = &mut self.db.session.services;
        match action {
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
                let link = format!("{ORIGIN}/?together={}", s.room);
                self.pending.push(Effect::Share(link))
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
                            .filter(|id| !music::offline::local(id))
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
            _ => {}
        }
    }
    pub(super) fn poll_room(&mut self) {
        let s = &mut self.db.session.services;
        if self.preview
            || !self.online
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
    pub(super) fn room_reply(&mut self, code: String, task: &str, status: isize, v: Value) -> bool {
        let here = self.page == Page::Together;
        let s = &mut self.db.session.services;
        if task != "join" && s.room != code {
            return false;
        }
        s.room_busy = false;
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
                .is_some_and(|id| !music::offline::local(id))
        {
            self.service_action(Action::SendToRoom);
            return true;
        }
        let Ok(track) = serde_json::from_value::<Track>(room["track"].clone()) else {
            return here;
        };
        if track.id.is_empty() || music::offline::local(&track.id) {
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

            self.db.queue.start(&ids, index, false);
            self.db.queue.position = expected;
            self.start_as(playing);
            return true;
        }
        if (expected - self.db.queue.position).abs() > 1.5 {
            self.act(Action::SeekTo(expected))
        }
        if self.loading {
            self.autoplay = playing;
            return here;
        }
        if self.playing != playing {
            self.act(Action::Toggle);
            return true;
        }
        here
    }
}

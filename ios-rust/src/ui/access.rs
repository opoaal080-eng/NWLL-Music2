use super::*;
use crate::access::Change;
impl Draw<'_> {
    fn access_group(&mut self, icon: &'static str, title: &str, draw: impl FnOnce(&mut Self)) {
        let y = self.y;
        let index = self.n.len();
        self.panel([18., y, self.w - 36., 0.], 26., 0xffffff22, 0xffffff30);
        self.symbol([31., y + 10., 32., 38.], icon, 19., WHITE);
        self.text([75., y + 10., self.w - 110., 38.], title, 18., 0.32, WHITE);
        self.y += 46.;
        draw(self);
        self.n[index].0[3] = self.y - y + 2.;
        self.y += 20.;
    }
    fn access_text(&mut self, label: impl Into<String>) {
        self.text([35., self.y, self.w - 70., 40.], label, 13., 0.1, SOFT);
        self.y += 42.;
    }
    fn access_button(
        &mut self,
        icon: &'static str,
        title: &str,
        action: Action,
        destructive: bool,
    ) {
        let color = if destructive { 0xff9292ff } else { WHITE };
        let f = [35., self.y, self.w - 70., 46.];
        self.panel(f, 17., GLASS, 0xffffff38);
        self.symbol([46., self.y, 29., 46.], icon, 17., color);
        self.text([84., self.y, self.w - 130., 46.], title, 15., 0.22, color);
        self.tap(f, action, title);
        self.y += 58.;
    }
    fn access_row(
        &mut self,
        icon: &'static str,
        name: &str,
        detail: &str,
        change: Option<Change>,
        warning: bool,
        playing_id: Option<&str>,
    ) {
        let y = self.y;
        let w = self.w;
        let height = if playing_id.is_some() { 124. } else { 64. };
        self.panel([35., y, w - 70., height], 18., 0xffffff0d, 0);
        self.symbol([45., y, 34., 64.], icon, 19., WHITE);
        self.text([89., y + 10., w - 177., 25.], name, 15., 0.23, WHITE);
        self.text(
            [89., y + 32., w - 177., 22.],
            detail,
            12.,
            0.,
            if warning { 0xffb05bff } else { SOFT },
        );
        let f = [w - 89., y + 10., 44., 44.];
        if let Some(task) = change {
            if self.m.db.session.access.allows(&task) && !self.m.busy {
                let icon = if matches!(task, Change::Unlink(_)) {
                    "trash"
                } else {
                    "xmark"
                };
                self.panel([f[0] + 2., f[1] + 2., 40., 40.], 14., GLASS, 0xffffff28);
                let label = task.confirmation().map_or("", |p| p.0);
                self.icon(
                    f,
                    icon,
                    16.,
                    WHITE,
                    Go(ConfirmAccess(task)),
                    &format!("{label} · {name}"),
                );
            }
        } else if detail == "Это устройство" {
            self.symbol(f, "checkmark.circle.fill", 17., SOFT);
        }
        if let Some(id) = playing_id {
            self.panel([49., y + 63., w - 98., 1.], 0., 0xffffff15, 0);
            self.cover([49., y + 72., 40., 40.], id, 9.);
            let (title, artist) = if self.m.db.tracks.contains_key(id) {
                let (name, artist) = track_names(self.m.db, id);
                (format!("Играет {name}"), artist)
            } else {
                ("Сейчас играет".into(), "Загружаем трек…".into())
            };
            self.text([100., y + 70., w - 147., 21.], title, 14., 0.28, WHITE);
            self.text([100., y + 92., w - 147., 19.], artist, 13., 0., SOFT);
        }
        self.y += height + 15.;
    }
    pub(super) fn account_details(&mut self) {
        let a = &self.m.db.session.access;
        self.y += 16.;
        if !self.m.signed_in || (!self.m.connected && !a.limited) {
            self.caption("Для управления устройствами и семьёй нужна сеть.");
            if !self.m.busy {
                self.entry("arrow.clockwise", "Проверить подключение", "", Refresh)
            }
            return;
        }
        if !a.message.is_empty() {
            self.caption(&a.message)
        }
        if let Some(id) = &a.rebind {
            self.caption("Ключ этого телефона утерян. Обнови привязку для доступа к музыке.");
            self.access_group("iphone.and.arrow.forward", "Этот телефон", |d| {
                let task = Change::Unlink(id.clone());
                if a.busy() {
                    d.access_text("Проверяем привязку…");
                } else if a.allows(&task) {
                    d.access_text("Медиатека и скачанные треки сохранятся.");
                    d.access_button("arrow.clockwise", "Обновить привязку", AccessChange(task), false);
                } else if !d.m.busy {
                    d.access_text("Не удалось подтвердить прежнюю привязку.");
                    d.access_button("arrow.clockwise", "Проверить ещё раз", Refresh, false);
                }
            });
            return;
        }
        if a.limited {
            self.caption("Достигнут лимит. Удали другое устройство, чтобы подключить это.")
        }
        if a.busy() {
            self.caption(if a.refreshing() {
                "Обновляем список…"
            } else {
                "Сохраняем изменения…"
            })
        }
        self.access_group(
            "iphone.and.arrow.forward",
            "Мои устройства",
            |d| {
                if let Some(reg) = &a.devices {
                    d.access_text(format!("Подключено: {} из {}", reg.count, reg.limit));
                    if reg.devices.is_empty() {
                        d.access_text("Пока нет привязанных устройств")
                    }
                    for device in &reg.devices {
                        let (icon, os) = match device.platform.as_str() {
                            "ios" => ("iphone", "iOS"),
                            "android" => ("apps.iphone", "Android"),
                            "windows" => ("desktopcomputer", "Windows"),
                            "web" => ("globe", "Web"),
                            _ => ("globe", "Другое устройство"),
                        };
                        let detail = if device.blocked {
                            "Заблокировано лимитом"
                        } else if device.current {
                            "Это устройство"
                        } else {
                            os
                        };
                        d.access_row(
                            icon,
                            &device.name,
                            detail,
                            (!device.current).then(|| Change::Unlink(device.id.clone())),
                            device.blocked,
                            d.m.device_track(device),
                        )
                    }
                } else if !a.busy() {
                    d.access_text("Список устройств пока недоступен")
                }
                if a.limited && !a.busy() && !d.m.busy {
                    d.access_button("arrow.clockwise", "Повторить подключение", Refresh, false)
                }
            },
        );
        if a.limited {
            return;
        }
        self.access_group("person.2", "Семейный Premium", |d| {
            let Some(state) = &a.family else {
                if !a.busy() {
                    d.access_text("Данные семейной подписки пока недоступны")
                }
                return;
            };
            let status = if !state.access.premium {
                "Premium не активен"
            } else if state.access.source == "family" {
                "Premium через семью"
            } else {
                "Premium активен"
            };
            d.symbol(
                [33., d.y, 29., 34.],
                if state.access.premium {
                    "checkmark.seal.fill"
                } else {
                    "star"
                },
                18.,
                WHITE,
            );
            d.text([69., d.y, d.w - 105., 34.], status, 16., 0.28, WHITE);
            d.y += 38.;
            d.access_text("У каждого аккаунта своя музыка, плейлисты и лимит устройств.");
            if let Some(group) = &state.family {
                d.access_text(format!("Участники · {} из 3", group.members.len()));
                for member in &group.members {
                    let owner = member.role == "owner";
                    let task = Change::Remove(member.account_id.clone());
                    let can_remove = !member.me && !owner && a.allows(&task) && !d.m.busy;
                    let h = if can_remove { 62. } else { 42. };
                    let y = d.y;
                    d.panel([35., y, d.w - 70., h], 17., 0xffffff0d, 0);
                    d.symbol(
                        [43., y, 33., h],
                        if owner { "crown" } else { "person.crop.circle" },
                        17.,
                        WHITE,
                    );
                    let id = &member.account_id;
                    let name = if member.me {
                        "Вы".to_string()
                    } else if id.chars().count() > 23 {
                        let head: String = id.chars().take(10).collect();
                        let tail: String = id.chars().skip(id.chars().count() - 10).collect();
                        format!("{head}…{tail}")
                    } else {
                        id.clone()
                    };
                    d.text(
                        [84., y, d.w - if can_remove { 180. } else { 132. }, h],
                        &name,
                        14.,
                        0.12,
                        WHITE,
                    );
                    if can_remove {
                        let f = [d.w - 89., y + 9., 44., 44.];
                        d.panel([f[0] + 2., f[1] + 2., 40., 40.], 14., GLASS, 0xffffff28);
                        d.icon(
                            f,
                            "person.crop.circle.badge.minus",
                            16.,
                            WHITE,
                            Go(ConfirmAccess(task)),
                            &format!("Исключить из семьи · {name}"),
                        );
                    }
                    d.y += h + 10.;
                }
                if group.role == "owner" {
                    d.access_text(format!(
                        "Свободных приглашений: {}",
                        group.available_invites.unwrap_or_default()
                    ));
                }
            }
            if a.busy() || d.m.busy {
                return;
            }
            if a.allows(&Change::Invite) {
                d.access_button(
                    "person.badge.plus",
                    "Создать приглашение",
                    AccessChange(Change::Invite),
                    false,
                )
            }
            if a.invitation().is_some() {
                d.access_button(
                    "square.and.arrow.up",
                    "Поделиться приглашением",
                    ShareInvitation,
                    false,
                )
            }
            if let Some(group) = &state.family {
                if group.role == "owner" {
                    for invite in group.pending_invites.iter().flatten() {
                        d.access_row(
                            "envelope",
                            "Приглашение",
                            &format!("До {}", invite.date),
                            Some(Change::Revoke(invite.id.clone())),
                            false,
                            None,
                        )
                    }
                }
                for (task, icon) in [
                    (Change::Dissolve, "person.2.slash"),
                    (Change::Leave, "rectangle.portrait.and.arrow.right"),
                ] {
                    if a.allows(&task) {
                        let (title, _) = task.confirmation().unwrap();
                        d.access_button(icon, title, Go(ConfirmAccess(task)), true)
                    }
                }
            } else if a.allows(&Change::Join) {
                d.access_text("Присоединиться по приглашению");
                d.panel([32., d.y, d.w - 64., 51.], 17., GLASS, 0xffffff22);
                d.node(
                    [46., d.y, d.w - 92., 51.],
                    Item::Input("Ссылка или код приглашения", String::new(), false),
                );
                d.y += 62.;
                d.access_button(
                    "checkmark.circle",
                    "Принять приглашение",
                    AccessChange(Change::Join),
                    false,
                )
            }
        });
        if a.allows(&Change::Join) {
            self.y += 230.;
        }
    }
    pub(super) fn confirm_access(&mut self, task: &Change) {
        let a = &self.m.db.session.access;
        let Some((mut title, mut warning)) = task.confirmation() else {
            return;
        };
        if matches!(task, Change::Unlink(id) if a.rebind.as_ref() == Some(id)) {
            title = "Обновить привязку";
            warning = "Старая привязка будет удалена. Её сеансы завершатся.";
        }
        self.y += 12.;
        self.access_group("exclamationmark.circle", title, |d| {
            match task {
                Change::Unlink(id) => {
                    if let Some(row) = a
                        .devices
                        .iter()
                        .flat_map(|r| &r.devices)
                        .find(|r| r.id == *id)
                    {
                        d.access_text(&row.name)
                    }
                }
                Change::Remove(id) => d.access_text(id),
                Change::Revoke(id) => {
                    if let Some(invite) = a
                        .family
                        .as_ref()
                        .and_then(|f| f.family.as_ref())
                        .and_then(|g| g.pending_invites.as_ref())
                        .and_then(|list| list.iter().find(|i| i.id == *id))
                    {
                        d.access_text(format!("Действует до {}", invite.date))
                    }
                }
                _ => {}
            }
            d.access_text(warning);
            if a.allows(task) {
                d.access_button(
                    "exclamationmark.triangle",
                    title,
                    AccessChange(task.clone()),
                    true,
                )
            }
            d.access_button("xmark", "Отмена", Back, false)
        });
    }
}

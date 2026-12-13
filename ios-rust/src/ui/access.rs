use super::*;
use crate::access::Change;
impl Draw<'_> {
    fn access_group(&mut self, icon: &'static str, title: &str, draw: impl FnOnce(&mut Self)) {
        let y = self.y;
        let index = self.n.len();
        self.panel([18., y, self.w - 36., 0.], 26., 0xffffff22, 0xffffff30);
        self.symbol([31., y + 10., 32., 38.], icon, 19., WHITE);
        self.text([70., y + 10., self.w - 104., 38.], title, 18., 0.32, WHITE);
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
        let f = [32., self.y, self.w - 64., 48.];
        self.panel(f, 17., GLASS, 0xffffff18);
        self.symbol([41., self.y, 29., 48.], icon, 17., color);
        self.text([77., self.y, self.w - 119., 48.], title, 15., 0.22, color);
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
    ) {
        let y = self.y;
        let w = self.w;
        self.panel([35., y, w - 70., 64.], 18., 0xffffff0d, 0);
        self.symbol([40., y, 34., 62.], icon, 19., WHITE);
        self.text([81., y + 5., w - 165., 27.], name, 15., 0.23, WHITE);
        self.text(
            [81., y + 31., w - 165., 24.],
            detail,
            12.,
            0.,
            if warning { 0xffb05bff } else { SOFT },
        );
        let f = [w - 80., y + 9., 44., 44.];
        if let Some(task) = change {
            if self.m.db.session.access.allows(&task) && !self.m.busy {
                let icon = match &task {
                    Change::Unlink(_) => "trash",
                    Change::Remove(_) => "person.crop.circle.badge.minus",
                    _ => "xmark",
                };
                self.panel(f, 14., GLASS, 0xffffff14);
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
        self.y += 79.;
    }
    pub(super) fn account_details(&mut self) {
        let a = &self.m.db.session.access;
        self.y += 15.;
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
            d.access_text("У каждого своя музыка, плейлисты и лимит устройств.");
            if let Some(group) = &state.family {
                d.access_text(format!("Участники · {} из 3", group.members.len()));
                for member in &group.members {
                    let owner = member.role == "owner";
                    d.access_row(
                        if owner { "crown" } else { "person.crop.circle" },
                        if member.me {
                            "Вы"
                        } else {
                            &member.account_id
                        },
                        if owner {
                            "Владелец"
                        } else {
                            "Участник"
                        },
                        Some(Change::Remove(member.account_id.clone())),
                        false,
                    )
                }
                if group.role == "owner" {
                    d.access_text(format!(
                        "Свободных приглашений · {}",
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
        let Some((title, warning)) = task.confirmation() else {
            return;
        };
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

//! Account access is scoped to the current session. Invitations and device
//! data must never be serialized into the offline library.
use crate::api::{encode, ORIGIN};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
pub struct Registry {
    pub count: usize,
    pub limit: usize,
    pub devices: Vec<Device>,
}
#[derive(Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub current: bool,
    pub blocked: bool,
}
#[derive(Deserialize)]
pub struct FamilyState {
    pub access: Benefits,
    pub family: Option<Group>,
}
#[derive(Deserialize)]
pub struct Benefits {
    pub premium: bool,
    pub source: String,
    pub billing_owner: bool,
    pub expires_at: Option<f64>,
}
#[derive(Deserialize)]
pub struct Group {
    pub role: String,
    pub members: Vec<Member>,
    pub available_invites: Option<usize>,
    pub pending_invites: Option<Vec<Invitation>>,
}
#[derive(Deserialize)]
pub struct Member {
    pub account_id: String,
    pub role: String,
    #[serde(skip)]
    pub me: bool,
}
#[derive(Deserialize)]
pub struct Invitation {
    pub id: String,
    pub expires_at: f64,
    #[serde(skip)]
    pub date: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Change {
    Unlink(String),
    Invite,
    Join,
    Revoke(String),
    Remove(String),
    Leave,
    Dissolve,
}
impl Change {
    pub fn endpoint(&self) -> (&'static str, String) {
        match self {
            Self::Unlink(id) => ("DELETE", format!("devices/{}", encode(id))),
            Self::Invite => ("POST", "family/invitations".into()),
            Self::Join => ("POST", "family/invitations/accept".into()),
            Self::Revoke(id) => ("DELETE", format!("family/invitations/{}", encode(id))),
            Self::Remove(id) => ("DELETE", format!("family/members/{}", encode(id))),
            Self::Leave => ("POST", "family/leave".into()),
            Self::Dissolve => ("DELETE", "family".into()),
        }
    }
    pub fn confirmation(&self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            Self::Unlink(_) => (
                "Удалить устройство",
                "На этом устройстве потребуется снова войти в аккаунт.",
            ),
            Self::Remove(_) => (
                "Исключить из семьи",
                "Участник потеряет доступ к семейному Premium.",
            ),
            Self::Revoke(_) => (
                "Отозвать приглашение",
                "По этой ссылке больше нельзя будет вступить в семью.",
            ),
            Self::Leave => ("Выйти из семьи", "Ты потеряешь доступ к семейному Premium."),
            Self::Dissolve => (
                "Распустить семью",
                "Все приглашённые участники потеряют семейный Premium.",
            ),
            _ => return None,
        })
    }
}
/// Only the 43-character opaque token goes in the POST body.
pub fn token(input: &str) -> Option<&str> {
    let raw = input.trim();
    let value = if let Some((base, value)) = raw.split_once("#invite=") {
        if !(base == ORIGIN || base.starts_with(&format!("{ORIGIN}/")))
            || base.contains(['#', '\\'])
            || base.chars().any(|c| c.is_control() || c.is_whitespace())
        {
            return None;
        }
        value
    } else {
        raw
    };
    (value.len() == 43
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')))
    .then_some(value)
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && !matches!(id, "." | "..")
        && !id.contains(['/', '\\'])
        && !id.chars().any(|c| c.is_whitespace() || c.is_control())
}

#[derive(Default)]
pub struct Access {
    pub devices: Option<Registry>,
    pub family: Option<FamilyState>,
    pub limited: bool,
    /// Only set after an explicit device_token_required response.
    pub rebind: Option<String>,
    pub message: String,
    invitation: Option<String>,
    generation: u64,
    loading_devices: bool,
    loading_family: bool,
    pending: Option<Change>,
}
impl Access {
    pub fn busy(&self) -> bool {
        self.loading_devices || self.loading_family || self.pending.is_some()
    }
    pub fn refreshing(&self) -> bool {
        self.loading_devices || self.loading_family
    }
    pub fn invitation(&self) -> Option<&str> {
        self.invitation
            .as_deref()
            .filter(|_| !self.busy() && !self.limited)
    }
    pub fn dismiss(&mut self) {
        self.invitation = None;
        self.message.clear();
    }
    pub fn refresh(&mut self) -> Option<u64> {
        if self.busy() {
            return None;
        }
        self.generation = self.generation.wrapping_add(1);
        self.loading_devices = true;
        self.loading_family = !self.limited;
        if self.limited {
            self.family = None
        }
        Some(self.generation)
    }
    pub fn read_devices(&mut self, g: u64, status: isize, v: Value, install: &str) -> bool {
        if !self.loading_devices || g != self.generation {
            return false;
        }
        self.loading_devices = false;
        self.devices = if status == 200 && v["ok"] != false {
            serde_json::from_value::<Registry>(v)
                .ok()
                .filter(|r| r.devices.len() == r.count)
        } else {
            None
        };
        if let Some(reg) = &mut self.devices {
            for d in &mut reg.devices {
                // Keep the server's current flag authoritative. A locally
                // matching ID alone is insufficient during key recovery.
                d.current |= d.id == install && self.rebind.is_none()
            }
        }
        true
    }
    pub fn read_family(&mut self, g: u64, status: isize, v: Value, account: &str) -> bool {
        if !self.loading_family || g != self.generation {
            return false;
        }
        self.loading_family = false;
        self.family = if status == 200 && v["ok"] != false && v.get("family").is_some() {
            serde_json::from_value::<FamilyState>(v).ok()
        } else {
            None
        };
        if let Some(group) = self.family.as_mut().and_then(|f| f.family.as_mut()) {
            for member in &mut group.members {
                member.me = member.account_id == account
            }
        }
        if !self.family.as_ref().is_some_and(|f| {
            f.family
                .as_ref()
                .map_or(f.access.billing_owner, |group| group.role == "owner")
        }) {
            self.invitation = None;
        }
        true
    }
    pub fn allows(&self, change: &Change) -> bool {
        if self.busy() {
            return false;
        }
        if let Change::Unlink(id) = change {
            if let Some(target) = &self.rebind {
                if !self.limited || target != id || !self.devices.as_ref().is_some_and(|r| {
                    r.devices.iter().all(|d| !d.current)
                        && r.devices.iter().any(|d| d.id == *id && d.platform == "android")
                }) {
                    return false;
                }
            }
            return valid_id(id)
                && self.devices.as_ref().is_some_and(|r| {
                    let mut matching = r.devices.iter().filter(|d| d.id == *id);
                    matching.next().is_some_and(|d| !d.current) && matching.next().is_none()
                });
        }
        let Some(f) = &self.family else { return false };
        if self.limited {
            return false;
        }
        let Some(group) = &f.family else {
            return matches!(change, Change::Join)
                || matches!(change, Change::Invite) && f.access.billing_owner;
        };
        if group.role != "owner" {
            return group.role == "member" && matches!(change, Change::Leave);
        }
        match change {
            Change::Invite => group.available_invites.unwrap_or_default() > 0,
            Change::Dissolve => true,
            Change::Revoke(id) => {
                valid_id(id)
                    && group
                        .pending_invites
                        .iter()
                        .flatten()
                        .any(|inv| inv.id == *id)
            }
            Change::Remove(id) => {
                valid_id(id) && {
                    let mut matching = group.members.iter().filter(|m| m.account_id == *id);
                    matching.next().is_some_and(|m| m.role == "member" && !m.me)
                        && matching.next().is_none()
                }
            }
            _ => false,
        }
    }
    pub fn begin(&mut self, change: &Change) -> Option<u64> {
        if !self.allows(change) {
            return None;
        }
        self.message.clear();
        self.generation = self.generation.wrapping_add(1);
        self.pending = Some(change.clone());
        Some(self.generation)
    }
    /// Return None for stale completions. A lost response must not trigger a
    /// second write. The caller follows up with a read instead.
    pub fn finish(&mut self, g: u64, change: &Change, status: isize, v: &Value) -> Option<bool> {
        if g != self.generation || self.pending.as_ref() != Some(change) {
            return None;
        }
        self.pending = None;
        let mut ok = matches!(status, 200 | 201 | 204) && v["ok"] != false;
        if !matches!(change, Change::Unlink(_)) {
            self.invitation = None;
        }
        let success = match change {
            Change::Invite => {
                if ok {
                    self.invitation = v["invite_url"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| s.contains("#invite=") && token(s).is_some())
                        .map(str::to_owned);
                }
                ok &= self.invitation.is_some();
                "Приглашение создано"
            }
            Change::Join => {
                ok &= serde_json::from_value::<FamilyState>(v.clone())
                    .is_ok_and(|f| f.family.is_some());
                "Ты в семейной группе"
            }
            _ => {
                ok &= v["ok"] == true || status == 204;
                match change {
                    Change::Unlink(_) => "Устройство удалено",
                    Change::Remove(_) => "Участник исключён",
                    Change::Revoke(_) => "Приглашение отозвано",
                    Change::Dissolve => "Семья распущена",
                    Change::Leave => "Ты вышел из семьи",
                    _ => unreachable!(),
                }
            }
        };
        self.message = if ok {
            success
        } else if matches!(status, 400 | 404 | 410) && *change == Change::Join {
            "Приглашение недействительно или истекло"
        } else if status == 403 {
            "Недостаточно прав для этого действия"
        } else if status == 409 {
            "Данные изменились. Проверь список"
        } else {
            "Изменение не подтверждено. Проверь список"
        }
        .into();
        Some(ok)
    }
}

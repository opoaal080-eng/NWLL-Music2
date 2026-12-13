use super::*;
use crate::{
    access::{token, Change},
    ui::Action,
};

impl App {
    pub(super) unsafe fn refresh_access(&mut self) {
        if self.account.is_empty() || (!self.connected && !self.db.session.access.limited) {
            self.notice = "Для управления устройствами нужна сеть".into();
            return;
        }
        let Some(g) = self.db.session.access.refresh() else {
            return;
        };
        self.get(Job::Devices(g));
        if !self.db.session.access.limited {
            self.get(Job::Family(g))
        }
    }
    pub(super) unsafe fn access_action(&mut self, change: Change) {
        if self.account.is_empty()
            || self.busy
            || (!self.connected && !self.db.session.access.limited)
            || !self.db.session.access.allows(&change)
        {
            return;
        }
        if change.confirmation().is_some() {
            if self.page != Page::ConfirmAccess(change.clone()) {
                return;
            }
            self.act(Action::Back);
        }
        if self.page != Page::Devices {
            return;
        }
        let body = if change == Change::Join {
            let input = self.input(0);
            let Some(code) = token(&input) else {
                self.db.session.access.message = "Проверь ссылку или код приглашения".into();
                self.reset_collection();
                return;
            };
            json!({"token":code})
        } else {
            json!({})
        };
        let Some(g) = self.db.session.access.begin(&change) else {
            return;
        };
        self.send(Job::Manage(g, change), body);
        self.reset_collection();
    }
    pub(super) unsafe fn share_invite(&self) {
        if self.page != Page::Devices || !self.connected {
            return;
        }
        if let Some(link) = self.db.session.access.invitation() {
            let url: Obj = msg_send![class!(NSURL),URLWithString:&*ns(link)];
            if !url.is_null() {
                self.share_item(url)
            }
        }
    }
    pub(super) unsafe fn access_result(
        &mut self,
        g: u64,
        change: Change,
        status: isize,
        v: Value,
    ) -> bool {
        let Some(ok) = self.db.session.access.finish(g, &change, status, &v) else {
            return false;
        };
        if self.page != Page::Devices {
            self.db.session.access.dismiss();
        }
        if matches!(change, Change::Unlink(_)) && ok && self.db.session.access.limited {
            if !self.busy {
                self.busy = true;
                self.get(Job::Me);
            }
        } else {
            if matches!(change, Change::Join | Change::Leave | Change::Dissolve) {
                self.db.session.browse.family_until = 0;
                self.db.session.identity.remote = Default::default();
                self.get(Job::Access)
            }
            self.refresh_access()
        }
        self.page == Page::Devices
    }
    pub(super) unsafe fn family_result(&mut self, g: u64, status: isize, v: Value) -> bool {
        let state = &mut self.db.session.access;
        if !state.read_family(g, status, v, &self.account) {
            return false;
        }
        if let Some(f) = &mut state.family {
            self.db.session.browse.family_until = if f.access.premium {
                f.access
                    .expires_at
                    .map(|t| t as u64)
                    .unwrap_or_else(|| now() + 300)
            } else {
                0
            };
            if let Some(invites) = f
                .family
                .as_mut()
                .and_then(|group| group.pending_invites.as_mut())
            {
                let formatter: Owned = msg_send![class!(NSDateFormatter), new];
                let _: () = msg_send![&*formatter,setDateStyle:2usize];
                for invite in invites {
                    if !(1.0..253402300800.).contains(&invite.expires_at) {
                        continue;
                    }
                    let date: Obj =
                        msg_send![class!(NSDate),dateWithTimeIntervalSince1970:invite.expires_at];
                    invite.date = string(msg_send![&*formatter,stringFromDate:date]);
                }
            }
        }
        self.page == Page::Devices
    }
}

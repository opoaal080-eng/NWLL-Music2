use super::*;
use crate::{
    offline::Staging,
    support::{Command, Outcome, Task, Upload, LIMIT},
    ui::Action,
};

impl App {
    pub(super) unsafe fn capture_help(&mut self) {
        if self
            .visible
            .as_ref()
            .is_none_or(|(p, _, _)| *p != self.page)
        {
            return;
        }
        match self.page {
            Page::Compose if self.inputs.len() == 2 => {
                self.db.session.support.subject = self.input(0);
                self.db.session.support.body = self.input(1);
            }
            Page::Ticket(_) if self.inputs.len() == 1 => {
                self.db.session.support.reply = self.input(0)
            }
            _ => {}
        }
    }
    pub(super) unsafe fn help_request(&mut self, task: Task) {
        if !self.connected || self.account.is_empty() {
            return;
        }
        if let Some((n, body)) = self.db.session.support.begin(&task) {
            self.send(Job::Support(n, task), body)
        }
    }
    pub(super) unsafe fn help_inbox(&mut self) {
        self.db.session.support.clear_ticket();
        self.help_request(Task::Inbox(self.db.session.support.admin))
    }
    pub(super) unsafe fn help_action(&mut self, c: Command) {
        use Command::*;
        self.capture_help();
        let s = &self.db.session.support;
        let mode = s.admin;
        let page = self.page.clone();
        let current = |id: &str| matches!(&page,Page::Ticket(t) if id==t);
        if s.writing() {
            return;
        }
        match c {
            Close if matches!(page, Page::Support | Page::Compose | Page::Ticket(_)) => {
                if self.page != Page::Support {
                    self.stack.pop();
                }
                self.page = Page::Support;
                self.act(Action::Back)
            }
            Refresh if page == Page::Support => self.help_inbox(),
            Refresh => {
                if let Page::Ticket(id) = page {
                    self.help_request(Task::Open(mode, id))
                }
            }
            Switch(admin) if page == Page::Support && s.authorized && mode != admin => {
                self.db.session.support.reset(admin);
                self.help_inbox()
            }
            Category(index)
                if page == Page::Compose && index < crate::support::CATEGORIES.len() =>
            {
                self.db.session.support.category = index
            }
            Create if page == Page::Compose => {
                self.help_request(Task::Create);
                self.reset_collection();
            }
            Reply(id) if current(&id) => {
                self.help_request(Task::Reply(mode, id));
                self.reset_collection()
            }
            Status(id, i) if current(&id) && mode => self.help_request(Task::Status(id, i)),
            Pick(id, photo) if current(&id) && !s.busy() && s.writable(&id) => {
                if photo {
                    self.pick_avatar()
                } else {
                    self.pick_files()
                }
            }
            DiscardFile if matches!(page, Page::Ticket(_)) => self.db.session.support.upload = None,
            SendFile(id) if current(&id) => self.help_request(Task::Upload(id)),
            Download(id, file) if current(&id) => self.help_request(Task::Download(id, file)),
            _ => {}
        }
    }
    pub(super) unsafe fn stage_support(&mut self, id: &str, item: Option<Upload>) {
        if self.page != Page::Ticket(id.into())
            || !self.connected
            || !self.db.session.support.writable(id)
        {
            return;
        }
        self.capture_help();
        let s = &mut self.db.session.support;
        s.notice = if item.is_none() {
            "Не удалось прочитать файл. Лимит 10 МБ".into()
        } else {
            String::new()
        };
        s.upload = item;
        self.draw()
    }
    pub(super) unsafe fn stage_document(&mut self, id: &str, path: &Path) {
        use std::io::Read;
        let read = || {
            let metadata = path.symlink_metadata().ok()?;
            if !metadata.is_file() || metadata.len() > LIMIT as u64 {
                return None;
            }
            let mut bytes = Vec::new();
            fs::File::open(path)
                .ok()?
                .take((LIMIT + 1) as u64)
                .read_to_end(&mut bytes)
                .ok()?;
            Upload::new(path.file_name()?.to_str()?, bytes)
        };
        self.stage_support(id, read())
    }
    pub(super) unsafe fn support_result(
        &mut self,
        n: u64,
        job: Task,
        status: isize,
        v: Value,
        file: Option<Staging>,
    ) -> bool {
        let s = &mut self.db.session.support;
        let mode = s.admin;
        match s.finish(n, &job, status, v) {
            Outcome::Stale => return false,
            Outcome::Done => {}
            Outcome::Created(id) => {
                if self.page == Page::Compose {
                    self.page = Page::Ticket(id.clone());
                    self.help_request(Task::Open(mode, id));
                }
            }
            Outcome::Reload(id) => {
                if self.page == Page::Ticket(id.clone()) {
                    self.help_request(Task::Open(mode, id));
                }
            }
            Outcome::Preview => {
                if let Some(file) = file {
                    let url: Obj =
                        msg_send![class!(NSURL),fileURLWithPath:&*ns(&file.0.to_string_lossy())];
                    let viewer: Owned = msg_send![class!(UIDocumentInteractionController),interactionControllerWithURL:url];
                    let _: () = msg_send![&*viewer,setDelegate:self.delegate];
                    let shown: bool = msg_send![&*viewer,presentPreviewAnimated:true];
                    if !shown {
                        self.share_item(url)
                    }
                    self.support_file = Some((viewer, file));
                }
            }
        }
        true
    }
}
// The preview delegate can be called synchronously while App is mutably
// borrowed. This application uses one window and its permanent root controller.
pub(super) extern "C" fn presenter(_: &AnyObject, _: Sel, _: Obj) -> Obj {
    unsafe {
        let app: Obj = msg_send![class!(UIApplication), sharedApplication];
        let windows: Obj = msg_send![app, windows];
        let window: Obj = msg_send![windows, firstObject];
        msg_send![window, rootViewController]
    }
}

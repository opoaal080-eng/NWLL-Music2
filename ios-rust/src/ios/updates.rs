use super::*;
use crate::ui::Action;
use crate::updates::{self, State};
use block2::RcBlock;

extern "C" {
    fn nw_signature_active(window: *const std::ffi::c_void, url: *const std::ffi::c_char);
    fn nw_signature_expiry() -> f64;
}

impl App {
    pub(super) unsafe fn check_signature(&self) {
        if let Ok(url) = std::ffi::CString::new(updates::guide()) {
            nw_signature_active(Retained::as_ptr(&self.window).cast(), url.as_ptr());
        }
    }

    pub(super) unsafe fn signature_expiry(&self) -> Option<String> {
        let end = nw_signature_expiry();
        if end <= 0. {
            return None;
        }
        let fmt: Owned = msg_send![class!(NSDateFormatter), new];
        let locale: Obj = msg_send![class!(NSLocale),localeWithLocaleIdentifier:&*ns("ru_RU")];
        let _: () = msg_send![&*fmt,setLocale:locale];
        let _: () = msg_send![&*fmt,setDateFormat:&*ns("dd.MM.yyyy 'в' HH:mm")];
        let date: Obj = msg_send![class!(NSDate),dateWithTimeIntervalSince1970:end];
        Some(string(msg_send![&*fmt,stringFromDate:date]))
    }

    pub(super) unsafe fn check_release_if_due(&mut self, interval: u64) {
        if self.live.background || self.account.is_empty() || self.update_rx.is_some()
            || self.update_checked.is_some_and(|last| last.elapsed().as_secs() < interval)
        {
            return;
        }
        self.fetch_update(false);
        self.pending_draw |= self.page == Page::Updates;
    }

    pub(super) unsafe fn fetch_update(&mut self, download: bool) {
        if self.update_rx.is_some() {
            return;
        }
        let state = &mut self.db.session.update;
        let release = match (&*state, download) {
            (State::Available(r) | State::Current(r), true) if r.installable() => Some(r.clone()),
            (_, false) => None,
            _ => return,
        };
        let known = state.has_update();
        if !download {
            self.update_checked = Some(Instant::now());
        }
        let path = release
            .as_ref()
            .map_or(updates::LATEST, |r| r.ipa_url.as_str())
            .to_owned();
        let url: Obj = msg_send![class!(NSURL),URLWithString:&*ns(&path)];
        if url.is_null() {
            state.apply(State::Failed(known));
            return;
        }
        let request: Obj = msg_send![class!(NSURLRequest),requestWithURL:url,cachePolicy:1usize,timeoutInterval:if download{120f64}else{15f64}];
        let (tx, rx) = channel();
        self.update_rx = Some(rx);
        if download {
            *state = State::Downloading(known);
        } else if !matches!(state, State::Ready(..)) {
            *state = State::Checking(known);
        }
        let callback = RcBlock::new(move |file: Obj, response: Obj, error: Obj| {
            let result = (|| {
                if !error.is_null() || response.is_null() || file.is_null() {
                    return None;
                }
                let status: isize = msg_send![response, statusCode];
                let end: Obj = msg_send![response, URL];
                if status != 200 || end.is_null() || string(msg_send![end, absoluteString]) != path
                {
                    return None;
                }
                let tmp = string(msg_send![file, path]);
                updates::read(Path::new(&tmp), release.as_ref())
            })();
            let _ = tx.send(result.unwrap_or(State::Failed(known)));
        });
        let task: Owned = msg_send![&*self.public_session,downloadTaskWithRequest:request,completionHandler:&*callback];
        let _: () = msg_send![&*task, resume];
    }

    pub(super) unsafe fn local_update(&self, action: Action) {
        if self.page != Page::Updates {
            return;
        }
        let app: Obj = msg_send![class!(UIApplication), sharedApplication];
        let address = match action {
            Action::InstallLocal => match &self.db.session.update {
                State::Available(r) | State::Current(r) | State::Ready(r, _) => r.install_url(),
                _ => None,
            },
            Action::RenewLocal | Action::SetupLocal => Some(updates::guide()),
            _ => None,
        };
        let Some(address) = address else { return };
        let target: Obj = msg_send![class!(NSURL),URLWithString:&*ns(&address)];
        if target.is_null() {
            return;
        }
        let options: Obj = msg_send![class!(NSDictionary), dictionary];
        let _: () =
            msg_send![app,openURL:target,options:options,completionHandler:null_mut::<AnyObject>()];
    }
}

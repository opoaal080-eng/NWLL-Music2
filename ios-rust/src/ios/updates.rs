use super::*;
use crate::ui::Action;
use crate::updates::{self, State};
use block2::RcBlock;

impl App {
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
        let path = release
            .as_ref()
            .map_or(updates::LATEST, |r| r.ipa_url.as_str())
            .to_owned();
        let url: Obj = msg_send![class!(NSURL),URLWithString:&*ns(&path)];
        if url.is_null() {
            *state = State::Failed;
            return;
        }
        let request: Obj = msg_send![class!(NSURLRequest),requestWithURL:url,cachePolicy:1usize,timeoutInterval:if download{120f64}else{15f64}];
        let (tx, rx) = channel();
        self.update_rx = Some(rx);
        *state = if download {
            State::Downloading
        } else {
            State::Checking
        };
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
            let _ = tx.send(result.unwrap_or(State::Failed));
        });
        let task: Owned = msg_send![&*self.public_session,downloadTaskWithRequest:request,completionHandler:&*callback];
        let _: () = msg_send![&*task, resume];
    }

    pub(super) unsafe fn local_update(&self, action: Action) {
        if self.page != Page::Updates {
            return;
        }
        let app: Obj = msg_send![class!(UIApplication), sharedApplication];
        let command = match action {
            Action::InstallLocal => match &self.db.session.update {
                State::Available(r) | State::Current(r) | State::Ready(r, _) => r.install_command(),
                _ => return,
            },
            Action::RenewLocal => {
                let bundle: Obj = msg_send![class!(NSBundle), mainBundle];
                updates::refresh_command(&string(msg_send![bundle, bundleIdentifier]))
            }
            Action::SetupLocal => None,
            _ => return,
        };
        let mut target: Obj = msg_send![class!(NSURL),URLWithString:&*ns(updates::GUIDE)];
        if let Some(command) = command {
            for scheme in ["ashellmini", "ashellplus"] {
                let url: Obj =
                    msg_send![class!(NSURL),URLWithString:&*ns(&format!("{scheme}:{command}"))];
                if !url.is_null() && {
                    let ok: bool = msg_send![app,canOpenURL:url];
                    ok
                } {
                    target = url;
                    break;
                }
            }
        }
        let options: Obj = msg_send![class!(NSDictionary), dictionary];
        let _: () =
            msg_send![app,openURL:target,options:options,completionHandler:null_mut::<AnyObject>()];
    }
}

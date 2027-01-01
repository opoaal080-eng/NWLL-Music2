use super::*;
use crate::updates::{self, State};
use block2::RcBlock;

impl App {
    pub(super) unsafe fn fetch_update(&mut self, download: bool) {
        if self.update_rx.is_some() {
            return;
        }
        self.db.session.personal_updates = pairing().is_some();
        let state = &mut self.db.session.update;
        let release = match (&*state, download) {
            (State::Available(r), true) => Some(r.clone()),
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
}

unsafe fn pairing() -> Option<(String, String)> {
    let bundle: Obj = msg_send![class!(NSBundle), mainBundle];
    let id = string(msg_send![bundle, bundleIdentifier]);
    let dir = string(msg_send![bundle, bundlePath]);
    let team = id.strip_prefix("fun.nightwell.music.")?;
    if dir.is_empty() || team.len() != 10 || !team.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let code = fs::read_to_string(Path::new(&dir).join("NightwellUpdate.key")).ok()?;
    updates::valid_token(&code).then_some((id, code))
}

impl App {
    pub(super) unsafe fn sign_update(&mut self) {
        if self.update_rx.is_some() || self.page != Page::Updates {
            return;
        }
        let (State::Available(r) | State::Current(r)) = &self.db.session.update else {
            return;
        };
        if r.build.parse::<u64>().unwrap_or_default() < updates::BUILD {
            return;
        }
        let r = r.clone();
        let Some((id, key)) = pairing() else {
            return;
        };
        let url: Obj = msg_send![class!(NSURL),URLWithString:&*ns(updates::SIGN)];
        let req: Obj = msg_send![class!(NSMutableURLRequest),requestWithURL:url];
        let _: () = msg_send![req,setHTTPMethod:&*ns("POST")];
        let _: () = msg_send![req,setTimeoutInterval:180f64];
        let _: () = msg_send![req,setCachePolicy:1usize];
        for (name, value) in [
            ("Authorization", format!("Bearer {key}")),
            ("X-Source-SHA256", r.sha256.clone()),
            ("X-Build", r.build.clone()),
            ("X-Bundle", id.clone()),
        ] {
            let _: () = msg_send![req,setValue:&*ns(&value),forHTTPHeaderField:&*ns(name)];
        }
        let (tx, rx) = channel();
        self.update_rx = Some(rx);
        self.db.session.update = State::Signing;
        let callback = RcBlock::new(move |file: Obj, response: Obj, error: Obj| {
            let state=(||{
                if response.is_null() || !error.is_null(){return None;}
                let status:isize=msg_send![response,statusCode];
                let end:Obj=msg_send![response,URL];
                if end.is_null() || string(msg_send![end,absoluteString])!=updates::SIGN{return None;}
                if status!=200 {
                    return Some(State::InstallError(match status {
                        401|403=>"Нет доступа к подписи. Проверь привязку на компьютере.",
                        409=>"Изменилась сборка или команда подписи. Проверь версию и свой Apple Account на компьютере.",
                        429=>"Подпись уже выполняется. Повтори через минуту.",
                        503=>"Не удалось подписать сборку. Проверь сеанс Apple на компьютере.",
                        _=>"Запусти AUTO_IPHONE.bat на подключённом компьютере и повтори.",
                    }));
                }
                if file.is_null(){return None;}
                let file=PathBuf::from(string(msg_send![file,path]));
                if file.metadata().ok()?.len()>2048{return None;}
                let ticket=updates::ticket(&fs::read(file).ok()?,&r,&id)?;
                Some(State::Install(ticket))
            })().unwrap_or(State::InstallError("Нет ответа от службы обновлений. Проверь подключение и окно AUTO_IPHONE.bat."));
            let _ = tx.send(state);
        });
        let task: Owned = msg_send![&*self.public_session,downloadTaskWithRequest:req,completionHandler:&*callback];
        let _: () = msg_send![&*task, resume];
    }

    pub(super) unsafe fn open_install(&self, safari: bool) {
        let State::Install(token) = &self.db.session.update else {
            return;
        };
        if !updates::valid_token(token) {
            return;
        }
        let target = if safari {
            format!("{ORIGIN}/downloads/#install={token}")
        } else {
            format!("itms-services://?action=download-manifest&url=https%3A%2F%2Fmusic.nightwell.fun%2Fapi%2Fnightwell-ota%2F{token}%2Fmanifest.plist")
        };
        let app: Obj = msg_send![class!(UIApplication), sharedApplication];
        let url: Obj = msg_send![class!(NSURL),URLWithString:&*ns(&target)];
        let options: Obj = msg_send![class!(NSDictionary), dictionary];
        let _: () =
            msg_send![app,openURL:url,options:options,completionHandler:null_mut::<AnyObject>()];
    }
}

use super::*;
use block2::RcBlock;
use objc2_foundation::NSData;
use security_framework::passwords::{get_generic_password, set_generic_password};
use std::io::Read;
use std::sync::mpsc::Sender;

const SERVICE: &str = "fun.nightwell.music.rust.device";
pub fn secret(account: &str) -> String {
    get_generic_password(SERVICE, account)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_default()
}
pub fn store(account: &str, value: &str) -> bool {
    set_generic_password(SERVICE, account, value.as_bytes()).is_ok()
}
pub struct Reply {
    pub effect: Option<crate::offline::Staging>,
    pub epoch: u64,
    pub request: Request,
    pub attempt: u8,
    pub status: isize,
    pub value: Value,
    pub retry_after: f64,
}
unsafe fn read_response(
    file: Obj,
    response: Obj,
    error: Obj,
    destination: Option<&Path>,
) -> (isize, Value, f64) {
    if !error.is_null() {
        let code: isize = msg_send![error, code];
        return (
            code,
            json!({"error":string(msg_send![error,localizedDescription])}),
            0.,
        );
    }
    if response.is_null() {
        return (-1, Value::Null, 0.);
    }
    let status: isize = msg_send![response, statusCode];
    let retry = string(msg_send![response,valueForHTTPHeaderField:&*ns("Retry-After")])
        .parse()
        .unwrap_or_default();
    if file.is_null() {
        return (status, Value::Null, retry);
    }
    let path = string(msg_send![file, path]);
    if let Some(target) = destination.filter(|_| status == 200) {
        let save = || -> std::io::Result<()> {
            let mut f = fs::File::open(&path)?;
            let mut header = [0; 8];
            f.read_exact(&mut header)?;
            if target.extension().is_some_and(|s| s == "art") {
                if f.metadata()?.len() > 8 * 1024 * 1024 {
                    return Err(std::io::ErrorKind::InvalidData.into());
                }
            } else if !(257..=128 * 1024 * 1024).contains(&f.metadata()?.len())
                || crate::offline::inspect(Path::new(&path), None).is_err()
            {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
            let tmp = target.with_extension(format!(
                "{}.{}.download",
                uuid(),
                target.extension().unwrap_or_default().to_string_lossy()
            ));
            let staging = crate::offline::Staging(tmp);
            fs::copy(&path, &staging.0)?;
            fs::rename(&staging.0, target)
        };
        return if save().is_ok() {
            (200, json!({"ok":true}), 0.)
        } else {
            (-1, json!({"error":"Не удалось сохранить M4A"}), 0.)
        };
    }
    let value = fs::File::open(path)
        .ok()
        .and_then(|f| serde_json::from_reader(f.take(64 * 1024 * 1024)).ok())
        .unwrap_or(Value::Null);
    (status, value, retry)
}
pub unsafe fn send(app: &App, request: Request, attempt: u8) {
    send_payload(app, request, attempt, None)
}
pub(super) unsafe fn send_payload(app: &App, request: Request, attempt: u8, payload: Option<(&str, &[u8])>) {
    let url: Obj = msg_send![class!(NSURL),URLWithString:&*ns(&request.path)];
    if url.is_null() {
        let _ = app.tx.send(Reply {
            effect: None,
            epoch: app.epoch,
            request,
            attempt,
            status: -1,
            value: Value::Null,
            retry_after: 0.,
        });
        return;
    }
    let external = !request.path.starts_with(&format!("{ORIGIN}/"));
    let r: Obj = msg_send![class!(NSMutableURLRequest),requestWithURL:url];
    let _: () = msg_send![r,setHTTPMethod:&*ns(request.method)];
    let _: () = msg_send![r,setCachePolicy:1usize];
    let _: () = msg_send![r,setTimeoutInterval:if matches!(request.job,Job::Download(_)|Job::Effects(..)|Job::SupportUpload(_)|Job::SupportDownload(..)){90f64}else{15f64}];
    let header = |name: &str, value: &str| {
        if !value.is_empty() {
            let _: () = msg_send![r,setValue:&*ns(value),forHTTPHeaderField:&*ns(name)];
        }
    };
    if !external {
        header("X-NW-Device-ID", &app.device);
        header("X-NW-Device-Platform", "ios");
        header("X-NW-Device-Token", &app.token);
    } else {
        let _: () = msg_send![r,setHTTPShouldHandleCookies:false];
    }
    if request.method != "GET" {
        header("X-CSRF-Token", &app.csrf);
        let data = if let Some((mime, bytes)) = payload {
            header("Content-Type", mime);
            NSData::with_bytes(bytes)
        } else {
            header("Content-Type", "application/json");
            NSData::with_bytes(request.body.to_string().as_bytes())
        };
        let _: () = msg_send![r,setHTTPBody:&*data];
    }
    let dest = match &request.job {
        Job::Avatar => Some(app.dir.join("avatar.art")),
        Job::Cover(id) => Some(cover(&app.dir, id)),
        Job::Effects(_, key) => Some(std::env::temp_dir().join(format!("nw-eq-{key}.m4a"))),
        Job::Download(id) => Some(audio(&app.dir, id)),
        Job::SupportDownload(_, _, name) => Some(std::env::temp_dir().join(format!("nw-support-{}-{}", uuid(), crate::support::filename(name)))),
        _ => None,
    };
    let epoch = app.epoch;
    let tx: Sender<Reply> = app.tx.clone();
    // NSURLSession owns the temporary file only until this block returns.
    let callback = RcBlock::new(move |file: Obj, response: Obj, error: Obj| {
        let attachment = matches!(request.job, Job::SupportDownload(..));
        let response_status: isize = if response.is_null() { 0 } else { msg_send![response, statusCode] };
        let (status, value, retry_after) = if attachment && error.is_null() && !file.is_null() && response_status == 200 {
            let path = PathBuf::from(string(msg_send![file, path]));
            let saved = dest.as_ref().is_some_and(|target| {
                fs::metadata(&path).is_ok_and(|m| m.len() <= crate::support::MAX_ATTACHMENT as u64)
                    && fs::copy(&path, target).is_ok()
            });
            if saved { (200, json!({"ok":true}), 0.) } else { (-1, json!({"error":"Не удалось сохранить вложение до 10 МБ"}), 0.) }
        } else { read_response(file, response, error, if attachment { None } else { dest.as_deref() }) };
        let request = Request {
            job: request.job.clone(),
            path: request.path.clone(),
            method: request.method,
            body: Value::Null,
        };
        let effect = if matches!(request.job, Job::Effects(..) | Job::SupportDownload(..)) && status == 200 {
            dest.clone()
                .filter(|p| p.is_file())
                .map(crate::offline::Staging)
        } else {
            None
        };
        let reply = Reply {
            effect,
            epoch,
            request,
            attempt,
            status,
            value,
            retry_after,
        };
        let _ = tx.send(reply);
    });
    let session = if external {
        &app.public_session
    } else {
        &app.session
    };
    let task: Retained<AnyObject> =
        msg_send![&**session,downloadTaskWithRequest:r,completionHandler:&*callback];
    let _: () = msg_send![&*task, resume];
}

// Do not forward device credentials, CSRF headers or POST bodies across origins.
pub(super) extern "C" fn redirect(
    _: &AnyObject,
    _: Sel,
    _: Obj,
    _: Obj,
    _: Obj,
    request: Obj,
    completion: Obj,
) {
    unsafe {
        let url: Obj = msg_send![request, URL];
        let target = string(msg_send![url, absoluteString]);
        let accept = target.starts_with(&format!("{ORIGIN}/"));
        let block = &*(completion as *const block2::Block<dyn Fn(Obj)>);
        block.call((if accept { request } else { null_mut() },));
    }
}

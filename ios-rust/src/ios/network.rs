use super::*;
use crate::support::{safe_name, Task, LIMIT};
use block2::RcBlock;
use objc2_foundation::NSData;
use security_framework::passwords::{get_generic_password, set_generic_password};
use std::io::Read;
use std::sync::mpsc::Sender;

const SERVICE: &str = "fun.nightwell.music.device";
pub fn secret(account: &str) -> Option<String> {
    match get_generic_password(SERVICE, account) {
        Ok(b) => String::from_utf8(b).ok(),
        Err(e) if e.code() == -25300 => Some(String::new()), // errSecItemNotFound
        Err(_) => None, // A locked Keychain must never cause a new installation.
    }
}
pub fn installation() -> Option<String> {
    let saved = secret("install")?;
    if !saved.is_empty() {
        return Some(saved);
    }
    let id = format!("ios_{}", unsafe { uuid() }.replace('-', ""));
    store("install", &id).then_some(id)
}
pub fn store(account: &str, value: &str) -> bool {
    set_generic_password(SERVICE, account, value.as_bytes()).is_ok()
}
pub struct Reply {
    pub effect: Option<crate::offline::Staging>,
    pub epoch: u64,
    pub binding_revision: u64,
    pub request: Request,
    pub attempt: u8,
    pub status: isize,
    pub value: Value,
    pub tracks: Option<Vec<Track>>,
    pub retry_after: f64,
}
// Check the staged .m4a with the same decoder as Swift, before replacement.
unsafe fn playable_export(path: &Path) -> bool {
    let url: Obj = msg_send![class!(NSURL),fileURLWithPath:&*ns(&path.to_string_lossy())];
    let raw: Obj = msg_send![class!(AVAudioFile), alloc];
    let Some(file): Option<Owned> =
        Retained::from_raw(msg_send![raw,initForReading:url,error:null_mut::<Obj>()])
    else {
        return false;
    };
    let n: i64 = msg_send![&*file, length];
    let format: Obj = msg_send![&*file, processingFormat];
    if n <= 0 || format.is_null() {
        return false;
    }
    let channels: u32 = msg_send![format, channelCount];
    channels > 0
}
unsafe fn read_response(
    file: Obj,
    response: Obj,
    error: Obj,
    destination: Option<&Path>,
    attachment: bool,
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
    let audio =
        destination.is_some_and(|p| p.extension().is_some_and(|ext| ext == "m4a")) && !attachment;
    if audio && (200..300).contains(&status) && status != 202 {
        use crate::offline::{save_export_checked, ExportError};
        let result = if status != 200 || file.is_null() {
            Err(ExportError::Incomplete)
        } else {
            let path = string(msg_send![file, path]);
            let encoding =
                string(msg_send![response,valueForHTTPHeaderField:&*ns("Content-Encoding")]);
            let expected =
                string(msg_send![response,valueForHTTPHeaderField:&*ns("Content-Length")])
                    .parse::<u64>()
                    .ok()
                    .filter(|_| encoding.is_empty() || encoding.eq_ignore_ascii_case("identity"));
            save_export_checked(
                Path::new(&path),
                destination.unwrap(),
                expected,
                &uuid(),
                |file| playable_export(file),
            )
        };
        return match result {
            Ok(n) => (200, json!({"ok":true,"bytes":n}), 0.),
            Err(issue) => {
                let (code, message, wait) = issue.response();
                (code, json!({"error":message}), wait.max(retry))
            }
        };
    }
    if file.is_null() {
        return (
            if destination.is_some() && status == 200 {
                -1
            } else {
                status
            },
            Value::Null,
            retry,
        );
    }
    let path = string(msg_send![file, path]);
    if let Some(target) = destination.filter(|_| status == 200) {
        let save = || -> std::io::Result<()> {
            let mut f = fs::File::open(&path)?;
            if attachment {
                if !(1..=LIMIT as u64).contains(&f.metadata()?.len()) {
                    return Err(std::io::ErrorKind::InvalidData.into());
                }
                let mut out = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(target)?;
                if let Err(e) = std::io::copy(&mut f, &mut out) {
                    let _ = fs::remove_file(target);
                    return Err(e);
                }
                return Ok(());
            }
            if !(8..=8 * 1024 * 1024).contains(&f.metadata()?.len()) {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
            // Reject HTML and undecodable artwork before the atomic rename.
            // This runs on the URL session queue, not in the scrolling callback.
            let image: Obj = msg_send![class!(UIImage),imageWithContentsOfFile:&*ns(&path)];
            if image.is_null() {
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
        return match save() {
            Ok(()) => (200, json!({"ok":true}), 0.),
            Err(err) => (
                if !attachment && err.kind() == std::io::ErrorKind::InvalidData {
                    422
                } else {
                    -1
                },
                json!({"error":if attachment {"Не удалось сохранить вложение"} else {"Не удалось сохранить обложку"}}),
                0.,
            ),
        };
    }
    let value = fs::File::open(path)
        .ok()
        .and_then(|f| serde_json::from_reader(f.take(64 * 1024 * 1024)).ok())
        .unwrap_or(Value::Null);
    (status, value, retry)
}
pub unsafe fn send(app: &App, request: Request, attempt: u8) {
    if let Job::Support(serial, task) = &request.job {
        if !app.db.session.support.matches(*serial, task) {
            return;
        }
    }
    let url: Obj = msg_send![class!(NSURL),URLWithString:&*ns(&request.path)];
    if url.is_null() {
        let _ = app.tx.send(Reply {
            effect: None,
            epoch: app.epoch,
            binding_revision: app.binding_revision,
            request,
            attempt,
            status: -1,
            value: Value::Null,
            tracks: None,
            retry_after: 0.,
        });
        return;
    }
    let external = !request.path.starts_with(&format!("{ORIGIN}/"));
    let r: Obj = msg_send![class!(NSMutableURLRequest),requestWithURL:url];
    let _: () = msg_send![r,setHTTPMethod:&*ns(request.method)];
    let _: () = msg_send![r,setCachePolicy:1usize];
    let _: () = msg_send![r,setTimeoutInterval:if matches!(request.job,Job::Portrait(_) | Job::PhotoSearch(..) | Job::PublicArt(..)){6f64}else if let Job::Import(_,task)=&request.job{task.timeout()}else if matches!(request.job,Job::Download(_)|Job::Effects(..)|Job::Support(_,Task::Upload(_) | Task::Download(..))){90f64}else{15f64}];
    let header = |name: &str, value: &str| {
        if !value.is_empty() {
            let _: () = msg_send![r,setValue:&*ns(value),forHTTPHeaderField:&*ns(name)];
        }
    };
    if !external {
        header("X-NW-Device-ID", &app.device);
        header("X-NW-Device-Platform", "ios");
        if crate::device::send_token(&request.job) {
            header("X-NW-Device-Token", &app.token);
        }
        if matches!(request.job, Job::ReadPlayback(_))
            || (matches!(request.job, Job::PublishPlayback(_))
                && request.body.get("queue").is_none())
        {
            header("X-NW-Playback-Mode", "compact");
        }
        if matches!(request.job, Job::PublishPlayback(_)) {
            if request.body["playing"] == true {
                header(
                    "X-NW-Playback-Source",
                    &crate::live::source_header(&app.db.queue),
                );
            }
            for (key, value) in app.output.headers() {
                header(key, &value);
            }
        }
    } else {
        let _: () = msg_send![r,setHTTPShouldHandleCookies:false];
    }
    if request.method != "GET" {
        header("X-CSRF-Token", &app.csrf);
        let data = if let Job::Support(serial, task @ Task::Upload(_)) = &request.job {
            let desk = &app.db.session.support;
            let Some(file) = desk.upload.as_ref().filter(|_| desk.matches(*serial, task)) else {
                return;
            };
            let boundary = format!("Nightwell{}", uuid());
            header(
                "Content-Type",
                &format!("multipart/form-data; boundary={boundary}"),
            );
            NSData::with_bytes(&file.multipart(&boundary))
        } else {
            header("Content-Type", "application/json");
            NSData::with_bytes(request.body.to_string().as_bytes())
        };
        let _: () = msg_send![r,setHTTPBody:&*data];
    }
    let attachment = matches!(request.job, Job::Support(_, Task::Download(..)));
    let dest = match &request.job {
        Job::Support(_, Task::Download(_, file)) => {
            let name = app
                .db
                .session
                .support
                .selected
                .as_ref()
                .and_then(|t| t.file(file))
                .map_or_else(|| "attachment".into(), |f| safe_name(&f.name));
            Some(std::env::temp_dir().join(format!("nw-{}-{name}", uuid())))
        }
        Job::Avatar => Some(app.dir.join("avatar.art")),
        Job::Cover(id) => Some(cover(&app.dir, id)),
        Job::PublicArt(_, crate::covers::Fallback::Search(_)) => None,
        Job::PublicArt(id, _) => Some(crate::covers::external_file(&app.dir, id)),
        Job::Effects(_, key) => Some(std::env::temp_dir().join(format!("nw-eq-{key}.m4a"))),
        Job::Download(id) => Some(audio(&app.dir, id)),
        _ => None,
    };
    let epoch = app.epoch;
    let binding_revision = app.binding_revision;
    let tx: Sender<Reply> = app.tx.clone();
    // NSURLSession owns the temporary file only until this block returns.
    let callback = RcBlock::new(move |file: Obj, response: Obj, error: Obj| {
        let (status, mut value, retry_after) =
            read_response(file, response, error, dest.as_deref(), attachment);
        let request = Request {
            job: request.job.clone(),
            path: request.path.clone(),
            method: request.method,
            body: Value::Null,
        };
        let effect = if (attachment || matches!(request.job, Job::Effects(..))) && status == 200 {
            dest.clone()
                .filter(|p| p.is_file())
                .map(crate::offline::Staging)
        } else {
            None
        };
        // Deserialize and resolve uploader credits on the URL session queue.
        let tracks = if (200..300).contains(&status) {
            request.job.take_tracks(&mut value)
        } else {
            None
        };
        let reply = Reply {
            tracks,
            effect,
            epoch,
            binding_revision,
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

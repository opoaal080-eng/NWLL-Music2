// Blocking Android system APIs run only on attached worker threads.
use super::*;
use std::io::Write;
use streaming::{Failure, Mode};
pub enum Reply {
    Retry(Instant, Request, u8),
    Document(Page, Option<files::Document>),
    Attachment(Job, isize, Vec<u8>),

    Http(Job, isize, Value, String, Option<Vec<library::Track>>),
    Audio(mix::Ticket, Option<mix::Prepared>, Failure),
    Art(
        String,
        u64,
        Option<GlobalRef>,
        Option<music::palette::Palette>,
    ),
    Event(live::Snapshot),
    Closed,
}
// Wake the looper for time-sensitive results only. Covers and bulk metadata
// remain batched on the frame timer. A nonblocking eventfd coalesces signals.
#[derive(Clone)]
pub(super) struct Sender {
    pub channel: mpsc::Sender<(u64, Reply)>,
    pub wake: Option<Arc<std::os::fd::OwnedFd>>,
}
impl Sender {
    fn send(&self, pair: (u64, Reply)) -> std::result::Result<(), ()> {
        use std::os::fd::AsRawFd;
        let urgent = matches!(
            &pair.1,
            Reply::Audio(..)
                | Reply::Event(_)
                | Reply::Http(
                    Job::Auth(_)
                        | Job::Register
                        | Job::Me
                        | Job::Search(_)
                        | Job::Provider { .. }
                        | Job::Wave(_),
                    ..
                )
        );
        self.channel.send(pair).map_err(|_| ())?;
        if urgent {
            if let Some(fd) = &self.wake {
                // The worker retains the descriptor until after this write.
                unsafe {
                    libc::write(fd.as_raw_fd(), 1u64.to_ne_bytes().as_ptr().cast(), 8);
                }
            }
        }
        Ok(())
    }
}
pub enum Work {
    File(GlobalRef, GlobalRef, files::Operation, Page),
    Upload(Request, String, Vec<u8>),

    Fetch(Request),
    Audio(
        mix::Ticket,
        String,
        bool,
        f64,
        music::stream::Route,
        GlobalRef,
        Arc<std::sync::atomic::AtomicBool>,
        usize,
        bool,
    ),
    Events,
    Art(
        String,
        String,
        Option<Box<library::Track>>,
        i32,
        u64,
        std::sync::Weak<()>,
    ),
}
pub struct Task {
    pub attempt: u8,
    pub search: Option<std::sync::Weak<()>>,
    pub auth: Session,
    pub epoch: u64,
    pub dir: PathBuf,
    pub work: Work,
}
pub fn pool(vm: Arc<JavaVM>, tx: Sender, n: usize) -> std::sync::mpsc::Sender<Task> {
    let (send, rx) = std::sync::mpsc::channel::<Task>();
    let queue = Arc::new(std::sync::Mutex::new(rx));
    for _ in 0..n {
        let (vm, queue, tx) = (vm.clone(), queue.clone(), tx.clone());
        std::thread::spawn(move || {
            let Ok(mut e) = vm.attach_current_thread() else {
                return;
            };
            loop {
                let task = queue.lock().unwrap().recv();
                let Ok(t) = task else { break };
                if t.search.as_ref().is_some_and(|s| s.strong_count() == 0) {
                    continue;
                }
                let _lease = if let Work::Art(.., lease) = &t.work {
                    let Some(active) = lease.upgrade() else {
                        continue;
                    };
                    Some(active)
                } else {
                    None
                };
                let epoch = t.epoch;
                let response = e.with_local_frame(80, |e| -> Result<Reply> {
                    Ok(match t.work {
                        Work::File(res, uri, op, page) => {
                            Reply::Document(page, files::process(e, &t.dir, res, uri, op).ok())
                        }
                        Work::Upload(r, boundary, data) => {
                            let (code, v, cookie) =
                                fetch(e, &t.auth, &t.dir, &r, None, Some((&boundary, &data)), None)
                                    .unwrap_or_default();
                            Reply::Http(r.job, code, v, cookie, None)
                        }
                        Work::Fetch(r)
                            if matches!(
                                r.job,
                                Job::Support(_, music::support::Task::Download(..))
                            ) =>
                        {
                            let mut bytes = Vec::new();
                            let (code, _, _) =
                                fetch(e, &t.auth, &t.dir, &r, None, None, Some(&mut bytes))
                                    .unwrap_or_default();
                            Reply::Attachment(r.job, code, bytes)
                        }
                        Work::Fetch(r) => {
                            let result = fetch(e, &t.auth, &t.dir, &r, None, None, None);
                            let (mut code, mut v, cookie) =
                                result.unwrap_or((-1005, Value::Null, String::new()));
                            if let Some(wait) = requests::delay(&r, code, &v, t.attempt) {
                                return Ok(Reply::Retry(Instant::now() + wait, r, t.attempt + 1));
                            }
                            if matches!(r.job, Job::Download(_))
                                && (200..300).contains(&code)
                                && !v["bytes"].is_u64()
                            {
                                code = -1016;
                                v = json!({"error":"Не удалось получить аудиофайл целиком"});
                            }
                            // Deserialize the catalog and normalize credits before returning to the looper.
                            let rows = if (200..300).contains(&code) {
                                r.job.take_tracks(&mut v)
                            } else {
                                None
                            };
                            Reply::Http(r.job, code, v, cookie, rows)
                        }
                        Work::Audio(
                            gen,
                            id,
                            cloud,
                            expected,
                            route,
                            observer,
                            stop,
                            skip,
                            retry,
                        ) => {
                            let (audio, status) = prepare(
                                e,
                                &t.auth,
                                &t.dir,
                                &id,
                                cloud,
                                expected,
                                route,
                                &observer,
                                &stop,
                                skip,
                                matches!(gen, mix::Ticket::Current(_)),
                                retry,
                            );
                            Reply::Audio(gen, audio, status)
                        }
                        Work::Art(id, url, track, size, ticket, _) => {
                            let image =
                                art(e, &t.auth, &t.dir, &id, &url, track.as_deref(), size).ok();
                            let colors = image
                                .as_ref()
                                .filter(|_| id != "@avatar" && !id.starts_with("portrait:"))
                                .and_then(|b| palette(e, b).ok().flatten());
                            Reply::Art(id, ticket, image, colors)
                        }
                        Work::Events => {
                            let mut r = Request::new(Job::ReadPlayback(0), Value::Null);
                            r.path = format!("{ORIGIN}/api/playback/events");
                            let _ = fetch(e, &t.auth, &t.dir, &r, Some((&tx, epoch)), None, None);
                            Reply::Closed
                        }
                    })
                });
                clear(&mut e);
                if let Ok(msg) = response {
                    if tx.send((epoch, msg)).is_err() {
                        break;
                    }
                }
            }
        });
    }
    send
}
fn headers(auth: &Session) -> [(&'static str, &str); 4] {
    [
        ("Cookie", &auth.cookie),
        ("X-NW-Device-ID", &auth.device),
        ("X-NW-Device-Platform", "android"),
        ("X-NW-Device-Token", &auth.token),
    ]
}
fn property(e: &mut JNIEnv, conn: &JObject, k: &str, v: &str) -> Result<()> {
    if v.is_empty() {
        return Ok(());
    }
    let key = e.new_string(k)?;
    let val = e.new_string(v)?;
    e.call_method(
        conn,
        "setRequestProperty",
        "(Ljava/lang/String;Ljava/lang/String;)V",
        &[O(&key), O(&val)],
    )?;
    Ok(())
}
fn open<'a>(e: &mut JNIEnv<'a>, auth: &Session, url: &str, timeout: i32) -> Result<JObject<'a>> {
    let raw = e.new_string(url)?;
    let u = e.new_object("java/net/URL", "(Ljava/lang/String;)V", &[O(&raw)])?;
    let c = e
        .call_method(u, "openConnection", "()Ljava/net/URLConnection;", &[])?
        .l()?;
    e.call_method(&c, "setConnectTimeout", "(I)V", &[I(timeout.min(9000))])?;
    e.call_method(&c, "setReadTimeout", "(I)V", &[I(timeout)])?;
    e.call_method(&c, "setInstanceFollowRedirects", "(Z)V", &[Z(0)])?;
    e.call_method(&c, "setUseCaches", "(Z)V", &[Z(0)])?;
    if streaming::own(url) {
        for (k, v) in headers(auth) {
            property(e, &c, k, v)?
        }
    }
    Ok(c)
}
fn fetch(
    e: &mut JNIEnv,
    auth: &Session,
    dir: &std::path::Path,
    r: &Request,
    events: Option<(&Sender, u64)>,
    upload: Option<(&str, &[u8])>,
    attachment: Option<&mut Vec<u8>>,
) -> Result<(isize, Value, String)> {
    let downloading = matches!(r.job, Job::Download(_));
    let c = open(
        e,
        auth,
        &r.path,
        if events.is_some() {
            90000
        } else {
            requests::timeout_ms(&r.job)
        },
    )?;
    let result = (|| -> Result<_> {
        if streaming::own(&r.path) && requests::compact(r) {
            property(e, &c, "X-NW-Playback-Mode", "compact")?;
        }
        if r.method != "GET" {
            if !streaming::own(&r.path) {
                return Ok((-1, Value::Null, String::new()));
            }
            let method = e.new_string(r.method)?;
            e.call_method(
                &c,
                "setRequestMethod",
                "(Ljava/lang/String;)V",
                &[O(&method)],
            )?;
            property(e, &c, "X-CSRF-Token", &auth.csrf)?;
            if let Some((key, _)) = upload {
                property(
                    e,
                    &c,
                    "Content-Type",
                    &format!("multipart/form-data; boundary={key}"),
                )?
            } else {
                property(e, &c, "Content-Type", "application/json")?;
            }
            if matches!(r.job, Job::PublishPlayback(_)) {
                if r.body["playing"] == true {
                    property(e, &c, "X-NW-Playback-Source", &auth.source)?;
                }
                for (k, v) in auth.output.headers() {
                    property(e, &c, k, &v)?
                }
            }
            e.call_method(&c, "setDoOutput", "(Z)V", &[Z(1)])?;
            let out = e
                .call_method(&c, "getOutputStream", "()Ljava/io/OutputStream;", &[])?
                .l()?;
            let body = if let Some((_, data)) = upload {
                e.byte_array_from_slice(data)?
            } else {
                e.byte_array_from_slice(
                    if r.body.is_null() {
                        b"{}".to_vec()
                    } else {
                        r.body.to_string().into_bytes()
                    }
                    .as_slice(),
                )?
            };
            e.call_method(&out, "write", "([B)V", &[O(&body)])?;
            e.call_method(out, "close", "()V", &[])?;
        }
        let status = e.call_method(&c, "getResponseCode", "()I", &[])?.i()? as isize;
        let mut cookie = String::new();
        if matches!(r.job, Job::Me | Job::Auth(_)) {
            for i in 0..64 {
                let field = e
                    .call_method(&c, "getHeaderFieldKey", "(I)Ljava/lang/String;", &[I(i)])?
                    .l()?;
                if field.is_null() {
                    if i == 0 {
                        continue;
                    } // Some HTTP implementations reserve index 0 for the status line.
                    break;
                }
                if text(e, field)?.eq_ignore_ascii_case("set-cookie") {
                    let val = e
                        .call_method(&c, "getHeaderField", "(I)Ljava/lang/String;", &[I(i)])?
                        .l()?;
                    let line = text(e, val)?;
                    let token = line.split(';').next().unwrap_or("").trim();
                    if token.starts_with("nw_session=") && token.len() > 11 {
                        cookie = token.into()
                    }
                }
            }
        }
        if status == 204 || (300..400).contains(&status) {
            return Ok((status, Value::Null, cookie));
        }
        let method = if status >= 400 {
            "getErrorStream"
        } else {
            "getInputStream"
        };
        let input = e
            .call_method(&c, method, "()Ljava/io/InputStream;", &[])?
            .l()?;
        if input.is_null() {
            return Ok((status, Value::Null, cookie));
        }
        let mut bytes = Vec::new();
        let mut parser = live::Events::default();
        let tmp =
            downloading.then(|| Temp(dir.join(format!("tmp-{}-{}.audio", now(), crate::random()))));
        let mut file = if downloading && status == 200 {
            fs::File::create(&tmp.as_ref().unwrap().0).ok()
        } else {
            None
        };
        if downloading && status == 200 && file.is_none() {
            return Ok((-1, Value::Null, cookie));
        }
        let arr = e.new_byte_array(32768)?;
        let mut data = vec![0i8; 32768];
        let mut total = 0usize;
        loop {
            let n = e.call_method(&input, "read", "([B)I", &[O(&arr)])?.i()?;
            if n < 0 {
                break;
            }
            e.get_byte_array_region(&arr, 0, &mut data[..n as usize])?;
            let block =
                unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, n as usize) };
            if let Some((tx, epoch)) = events {
                match parser.push(block) {
                    Ok(Some(s)) => {
                        if tx.send((epoch, Reply::Event(s))).is_err() {
                            break;
                        }
                    }
                    Ok(None) => (),
                    Err(_) => break,
                }
            } else if let Some(f) = &mut file {
                total += block.len();
                if total > 128 * 1024 * 1024 {
                    return Ok((-1103, json!({"error":"Аудиофайл больше 128 МБ"}), cookie));
                }
                if let Err(err) = f.write_all(block) {
                    let (code, msg, _) = music::offline::ExportError::from(err).response();
                    return Ok((code, json!({"error":msg}), cookie));
                }
            } else {
                if bytes.len() + block.len()
                    > if attachment.is_some() {
                        music::support::LIMIT
                    } else {
                        64 * 1024 * 1024
                    }
                {
                    return Ok((-1, Value::Null, cookie));
                }
                bytes.extend_from_slice(block)
            }
        }
        e.call_method(input, "close", "()V", &[])?;
        if let Job::Download(id) = &r.job {
            if file.is_some() {
                drop(file);
                let len = e.call_method(&c, "getContentLengthLong", "()J", &[])?.j()?;
                let saved = music::offline::save_export(
                    &tmp.as_ref().unwrap().0,
                    &library::audio(dir, id),
                    (len > 0).then_some(len as u64),
                    &crate::random().to_string(),
                );
                return Ok(match saved {
                    Ok(len) => (200, json!({"bytes":len}), cookie),
                    Err(err) => {
                        let (code, msg, wait) = err.response();
                        (code, json!({"error":msg,"retry_after":wait}), cookie)
                    }
                });
            }
        }
        if let Some(out) = attachment {
            *out = bytes;
            return Ok((status, Value::Null, cookie));
        }
        Ok((
            status,
            serde_json::from_slice(&bytes).unwrap_or_default(),
            cookie,
        ))
    })();
    clear(e);
    let mut result = result;
    if downloading {
        if let Ok((_, body, _)) = &mut result {
            if let Some(wait) = response_header(e, &c, "Retry-After")
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok())
            {
                let wait =
                    (wait.min(300) as f64).max(body["retry_after"].as_f64().unwrap_or_default());
                if !body.is_object() {
                    *body = json!({});
                }
                body["retry_after"] = json!(wait);
            }
        }
        clear(e);
    }
    let _ = e.call_method(&c, "disconnect", "()V", &[]);
    result
}
fn image_bytes(e: &mut JNIEnv, auth: &Session, url: &str) -> Result<(isize, Vec<u8>)> {
    let c = open(e, auth, url, if streaming::own(url) { 15000 } else { 6000 })?;
    let result = (|| -> Result<_> {
        let status = e.call_method(&c, "getResponseCode", "()I", &[])?.i()? as isize;
        if status != 200 {
            return Ok((status, vec![]));
        }
        let input = e
            .call_method(&c, "getInputStream", "()Ljava/io/InputStream;", &[])?
            .l()?;
        let mut bytes = Vec::new();
        let arr = e.new_byte_array(16384)?;
        let mut data = [0i8; 16384];
        loop {
            let n = e.call_method(&input, "read", "([B)I", &[O(&arr)])?.i()?;
            if n <= 0 {
                break;
            }
            if bytes.len() + n as usize > 5_000_000 {
                return Err(jni::errors::Error::NullPtr("art too large"));
            }
            e.get_byte_array_region(&arr, 0, &mut data[..n as usize])?;
            bytes.extend(data[..n as usize].iter().map(|b| *b as u8))
        }
        Ok((status, bytes))
    })();
    clear(e);
    e.call_method(&c, "disconnect", "()V", &[])?;
    result
}
fn portrait(e: &mut JNIEnv, auth: &Session, name: &str, url: &str) -> Result<Vec<u8>> {
    use music::portrait::{self, Lookup, Next};
    let (status, json) = image_bytes(e, auth, url)?;
    if name.trim().is_empty() || matches!(status, 401 | 403 | 429) {
        return Ok(vec![]);
    }
    if status == 200 {
        let v: Value = serde_json::from_slice(&json).unwrap_or_default();
        if let Some(photo) = v["image_url"].as_str().and_then(ui::cover_url) {
            let (code, bytes) = image_bytes(e, auth, &photo)?;
            if code == 200 && !bytes.is_empty() {
                return Ok(bytes);
            }
        }
    }
    let mut next = Next::Query(Lookup::Artists);
    for _ in 0..5 {
        match next {
            Next::End => break,
            Next::Photo(url) => return image_bytes(e, auth, &url).map(|p| p.1),
            Next::Query(stage) => {
                let (code, bytes) = image_bytes(e, auth, &stage.url(name))?;
                if code != 200 {
                    break;
                }
                next = portrait::advance(
                    stage,
                    name,
                    &serde_json::from_slice(&bytes).unwrap_or_default(),
                );
            }
        }
    }
    Ok(vec![])
}

fn art(
    e: &mut JNIEnv,
    auth: &Session,
    dir: &std::path::Path,
    id: &str,
    url: &str,
    track: Option<&library::Track>,
    size: i32,
) -> Result<GlobalRef> {
    use music::covers::{self, Fallback};
    let mut path = library::cover(dir, id);
    if let Ok(bytes) = fs::read(&path) {
        if let Ok(bitmap) = decode(e, &bytes, size) {
            return Ok(bitmap);
        }
        clear(e);
    }
    if music::offline::local(id) {
        return Err(jni::errors::Error::NullPtr("local artwork"));
    }
    let bytes = if let Some(name) = id.strip_prefix("portrait:") {
        portrait(e, auth, name, url)?
    } else {
        let response = image_bytes(e, auth, url);
        if response.as_ref().is_ok_and(|(code, _)| *code == 200) {
            response?.1
        } else if let Some(track) = track {
            // The server always gets first refusal. A public cover is stored
            // separately and cannot replace artwork from Nightwell.
            path = covers::external_file(dir, id);
            if let Ok(bytes) = fs::read(&path) {
                if let Ok(bitmap) = decode(e, &bytes, size) {
                    return Ok(bitmap);
                }
                clear(e);
            }
            let (status, _) = response?;
            let mut next = covers::next(track, None, status, &Value::Null);
            let mut found = vec![];
            while let Some(step) = next {
                let (code, data) = image_bytes(e, auth, step.url())?;
                if code == 200 && !matches!(step, Fallback::Search(_)) {
                    found = data;
                    break;
                }
                next = covers::next(
                    track,
                    Some(&step),
                    code,
                    &serde_json::from_slice(&data).unwrap_or_default(),
                )
            }
            found
        } else {
            return Err(jni::errors::Error::NullPtr("art"));
        }
    };
    if bytes.is_empty() {
        return Err(jni::errors::Error::NullPtr("empty artwork"));
    }
    let bitmap = decode(e, &bytes, size)?;
    let _ = library::atomic(&path, &bytes);
    Ok(bitmap)
}
fn palette(e: &mut JNIEnv, bitmap: &GlobalRef) -> Result<Option<music::palette::Palette>> {
    use music::palette::SIDE;
    let n = SIDE as i32;
    let thumb = e
        .call_static_method(
            "android/graphics/Bitmap",
            "createScaledBitmap",
            "(Landroid/graphics/Bitmap;IIZ)Landroid/graphics/Bitmap;",
            &[O(bitmap), I(n), I(n), Z(1)],
        )?
        .l()?;
    let pixels = e.new_int_array(n * n)?;
    e.call_method(
        &thumb,
        "getPixels",
        "([IIIIIII)V",
        &[O(&pixels), I(0), I(n), I(0), I(0), I(n), I(n)],
    )?;
    let mut words = vec![0i32; SIDE * SIDE];
    e.get_int_array_region(&pixels, 0, &mut words)?;
    Ok(performance::art_palette(&words))
}

pub(super) fn decode(e: &mut JNIEnv, bytes: &[u8], limit: i32) -> Result<GlobalRef> {
    let a = e.byte_array_from_slice(bytes)?;
    let opts = e.new_object("android/graphics/BitmapFactory$Options", "()V", &[])?;
    e.set_field(&opts, "inJustDecodeBounds", "Z", Z(1))?;
    e.call_static_method(
        "android/graphics/BitmapFactory",
        "decodeByteArray",
        "([BIILandroid/graphics/BitmapFactory$Options;)Landroid/graphics/Bitmap;",
        &[O(&a), I(0), I(bytes.len() as i32), O(&opts)],
    )?;
    let side = e
        .get_field(&opts, "outWidth", "I")?
        .i()?
        .max(e.get_field(&opts, "outHeight", "I")?.i()?);
    if !(1..=65536).contains(&side) {
        return Err(jni::errors::Error::NullPtr("image size"));
    }
    let mut sample = 1;
    while side / sample > limit {
        sample *= 2
    }
    e.set_field(&opts, "inJustDecodeBounds", "Z", Z(0))?;
    e.set_field(&opts, "inSampleSize", "I", I(sample))?;
    let bitmap = e
        .call_static_method(
            "android/graphics/BitmapFactory",
            "decodeByteArray",
            "([BIILandroid/graphics/BitmapFactory$Options;)Landroid/graphics/Bitmap;",
            &[O(&a), I(0), I(bytes.len() as i32), O(&opts)],
        )?
        .l()?;
    if bitmap.is_null() {
        return Err(jni::errors::Error::NullPtr("image"));
    }

    e.new_global_ref(bitmap)
}
fn response_header(e: &mut JNIEnv, c: &JObject, name: &str) -> Result<String> {
    let key = e.new_string(name)?;
    let value = e
        .call_method(
            c,
            "getHeaderField",
            "(Ljava/lang/String;)Ljava/lang/String;",
            &[O(&key)],
        )?
        .l()?;
    if value.is_null() {
        Ok(String::new())
    } else {
        text(e, value)
    }
}

// Android's MediaHTTPConnection either rejects a cross-host redirect entirely
// or may forward its original headers. Resolve each hop ourselves instead.
fn resolved<'a>(
    e: &mut JNIEnv<'a>,
    auth: &Session,
    mut url: String,
    mode: Mode,
    status: &mut i32,
) -> Result<(String, JObject<'a>)> {
    for _ in 0..5 {
        *status = 0;
        let conn = open(
            e,
            auth,
            &url,
            match mode {
                Mode::Export => 30000,
                Mode::File => 14000,
                _ => 7500,
            },
        )?;
        let result = (|| -> Result<Option<String>> {
            property(e, &conn, "Accept-Encoding", "identity")?;
            property(
                e,
                &conn,
                "User-Agent",
                concat!("NightwellMusic/", env!("CARGO_PKG_VERSION"), " (Android)"),
            )?;
            match mode {
                Mode::Part(from, to) => property(e, &conn, "Range", &format!("bytes={from}-{to}"))?,
                Mode::Playlist => property(
                    e,
                    &conn,
                    "Accept",
                    "application/vnd.apple.mpegurl, application/x-mpegURL, */*",
                )?,
                Mode::Range => property(e, &conn, "Range", "bytes=0-4095")?,
                Mode::Cloud => property(e, &conn, "Range", "bytes=0-")?,
                _ => (),
            }
            *status = e.call_method(&conn, "getResponseCode", "()I", &[])?.i()?;
            if matches!(*status, 301 | 302 | 303 | 307 | 308) {
                let location = response_header(e, &conn, "Location")?;
                return streaming::redirect(&url, &location)
                    .map(Some)
                    .ok_or(jni::errors::Error::NullPtr("unexpected stream redirect"));
            }
            // Signed CDN URLs can expire separately from the Nightwell login.
            if !streaming::own(&url) && matches!(*status, 401 | 403) {
                *status = 410;
            }
            if !matches!(*status, 200 | 206) {
                return Err(jni::errors::Error::NullPtr("stream status"));
            }
            let mime = response_header(e, &conn, "Content-Type")?.to_ascii_lowercase();
            if mode == Mode::Export && mime.contains("json") {
                // Older servers signal preparation in the body of HTTP 200.
                let input = e
                    .call_method(&conn, "getInputStream", "()Ljava/io/InputStream;", &[])?
                    .l()?;
                let data = e.new_byte_array(4096)?;
                let mut bytes = Vec::new();
                while bytes.len() < 4096 {
                    let n = e.call_method(&input, "read", "([B)I", &[O(&data)])?.i()?;
                    if n <= 0 {
                        break;
                    }
                    let part = e.convert_byte_array(&data)?;
                    bytes.extend_from_slice(&part[..n as usize]);
                }
                if let Ok(doc) = serde_json::from_slice::<Value>(&bytes) {
                    if matches!(
                        doc["status"].as_str(),
                        Some("pending" | "queued" | "preparing" | "processing" | "loading")
                    ) {
                        *status = 202;
                    }
                }
            }
            if mime.contains("json") || mime.contains("text/html") {
                return Err(jni::errors::Error::NullPtr("no audio"));
            }
            Ok(None)
        })();
        if matches!(result, Ok(None)) {
            return Ok((url, conn));
        }
        clear(e);
        let _ = e.call_method(&conn, "disconnect", "()V", &[]);
        clear(e);
        url = result?.unwrap();
    }
    Err(jni::errors::Error::NullPtr("redirect loop"))
}

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
mod staged;
use staged::{stage, stage_playlist};

fn prepare(
    e: &mut JNIEnv,
    auth: &Session,
    dir: &std::path::Path,
    id: &str,
    cloud: bool,
    expected: f64,
    first: music::stream::Route,
    observer: &GlobalRef,
    stop: &std::sync::atomic::AtomicBool,
    skip: usize,
    current: bool,
    retry: bool,
) -> (Option<mix::Prepared>, Failure) {
    use std::sync::atomic::Ordering;
    let path = library::audio(dir, id);
    let mut urls = streaming::candidates(id, first);
    if retry {
        urls.retain(|route| route.mode == Mode::Range);
    }
    if cloud {
        // A SoundCloud redirect can be single-use. Avoid probing 4 KiB
        // and asking the device HTTP stack to fetch the same URL again.
        for r in &mut urls {
            if r.mode == Mode::Range {
                r.mode = Mode::Cloud;
            }
        }
    }
    let mut failure = Failure::default();
    let mut offline = 0;
    // A previous job (preload or async MediaPlayer failure) may already
    // have tried the native HLS route for this track.
    let mut try_playlist = cloud && skip > 0;
    let local = (skip == 0 && path.is_file()).then_some(None);
    for candidate in local
        .into_iter()
        .chain(urls.iter().filter(|r| r.slot >= skip).map(Some))
    {
        let index = candidate.map_or(0, |r| r.slot);
        if stop.load(Ordering::Relaxed) || failure.terminal() {
            break;
        }
        let mut temp = None;
        let mut stream = None;
        let mut label = "Локально";
        if let Some(route) = candidate {
            label = route.name;
            // Do not request large temporary files for speculative preloads.
            if route.mode == Mode::Playlist && !try_playlist {
                continue;
            }
            if !current && matches!(route.mode, Mode::File | Mode::Playlist | Mode::Export) {
                failure.resume_slot = route.slot;
                break;
            }
            let mut code = 0;
            let mut retries = 0;
            let source = loop {
                let result = resolved(e, auth, route.url.clone(), route.mode, &mut code);
                if result.is_ok() || route.mode != Mode::Export || code != 202 || retries >= 2 {
                    break result;
                }
                clear(e);
                retries += 1;
                for _ in 0..15 {
                    if stop.load(Ordering::Relaxed) {
                        return (None, failure);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            };
            let Ok((address, conn)) = source else {
                clear(e);
                failure.record(label, code);
                // Repeated connection failures to the same API host should
                // not keep a skipped song occupying an audio worker for minutes.
                if code == 0 {
                    offline += 1;
                    if offline >= 2 {
                        break;
                    }
                } else {
                    offline = 0;
                }
                continue;
            };
            offline = 0;
            let mime = response_header(e, &conn, "Content-Type")
                .unwrap_or_default()
                .to_ascii_lowercase();
            clear(e);
            let playlist = mime.contains("mpegurl") || address.contains(".m3u8");
            try_playlist |= playlist || (cloud && route.slot == 3);
            // Reuse a complete response if the gateway ignored Range. Closing it
            // and handing Android the URL causes a second, sometimes invalid GET.
            let length = e
                .call_method(&conn, "getContentLengthLong", "()J", &[])
                .and_then(|v| v.j())
                .unwrap_or(-1);
            clear(e);
            let range = if code == 206 {
                response_header(e, &conn, "Content-Range").unwrap_or_default()
            } else {
                String::new()
            };
            clear(e);
            let whole_file =
                streaming::reusable_response(route.mode, code, length, &range, &mime, &address)
                    || (cloud
                        && route.mode == Mode::Stream
                        && !playlist
                        && code == 200
                        && mime.starts_with("audio/")
                        && (1..=12 * 1024 * 1024).contains(&length));
            if whole_file && !current {
                // Bound speculative traffic when the server ignores Range.
                if !(1..=12 * 1024 * 1024).contains(&length) {
                    let _ = e.call_method(&conn, "disconnect", "()V", &[]);
                    clear(e);
                    failure.resume_slot = index;
                    break;
                }
            }
            if route.mode == Mode::Playlist
                || matches!(route.mode, Mode::File | Mode::Export)
                || whole_file
            {
                let staged = if route.mode == Mode::Playlist || playlist {
                    stage_playlist(e, auth, dir, stop, address, conn, &mut code)
                } else {
                    stage(e, conn, dir, stop, code)
                };
                match staged {
                    Ok(t) => temp = Some(t),
                    Err(_) => {
                        clear(e);
                        failure.record(label, code);
                        continue;
                    }
                }
            } else {
                let _ = e.call_method(conn, "disconnect", "()V", &[]);
                clear(e);
                stream = Some(address);
            }
        }
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let source = temp.as_ref().map_or(path.as_path(), |t| t.0.as_path());
        let mut result = native_player(e, observer, auth, stream.as_deref(), source, index, label);
        // A valid but incomplete file can successfully prepare. Check both
        // preloads and foreground downloads before linking a successor.
        let partial =
            |audio: &mix::Prepared| temp.is_some() && timeline::fragment(audio.duration, expected);
        let suspect = result.as_ref().is_ok_and(partial);
        let container = if stream.is_none() && result.is_err() {
            Some(streaming::container(source))
        } else {
            None
        };
        try_playlist |= cloud && result.is_err();
        // Missing provider metadata must not exclude an identifiable Opus file.
        // Never transcode a speculative preload or a playlist URL.
        // On devices that fail after prepare(), retry the full file through
        // the independent decoder as well, retaining the native result on failure.
        if current
            && (cloud || suspect || container == Some("Opus"))
            && stream.is_none()
            && (result.is_err() || suspect || (skip > 0 && index == 5))
            && !stop.load(Ordering::Relaxed)
        {
            clear(e);
            if let Ok(wav) = pcm_file(source, dir, stop) {
                if let Ok(audio) =
                    native_player(e, observer, auth, None, &wav.0, index, "Rust · PCM")
                {
                    if partial(&audio) {
                        mix::release(e, audio.player);
                    } else {
                        if let Ok(old) = result {
                            mix::release(e, old.player);
                        }
                        result = Ok(audio);
                    }
                }
            }
        }
        if let Ok(audio) = result {
            if partial(&audio) {
                failure.record(
                    &format!("{label} {:.0}/{:.0}с", audio.duration, expected),
                    -2,
                );
                mix::release(e, audio.player);
                continue;
            }
            if !stop.load(Ordering::Relaxed) {
                return (Some(audio), failure);
            }
            mix::release(e, audio.player);
            break;
        }
        if let Some(format) = container {
            failure.record(&format!("{label} ({format})"), -1);
        } else {
            failure.record(label, -1);
        }
        clear(e);
    }
    if failure.attempts.is_empty() {
        failure.record("Плеер", -1);
    }
    (None, failure)
}

fn pcm_file(
    source: &std::path::Path,
    dir: &std::path::Path,
    stop: &std::sync::atomic::AtomicBool,
) -> std::io::Result<Temp> {
    let name = dir.join(format!("listen-{}-{}.wav", now(), crate::random()));
    let output = fs::File::create_new(&name)?;
    let temp = Temp(name);
    crate::decode::pcm(fs::File::open(source)?, output, stop)?;
    Ok(temp)
}

fn native_player(
    e: &mut JNIEnv,
    observer: &GlobalRef,
    auth: &Session,
    stream: Option<&str>,
    path: &std::path::Path,
    index: usize,
    label: &'static str,
) -> Result<mix::Prepared> {
    let Ok(player) = e.new_object("android/media/MediaPlayer", "()V", &[]) else {
        clear(e);
        return Err(jni::errors::Error::NullPtr("player"));
    };
    let result = (|| -> Result<mix::Prepared> {
        let state = e.new_object(observer, "()V", &[])?;
        for (method, sig) in [
            (
                "setOnBufferingUpdateListener",
                "(Landroid/media/MediaPlayer$OnBufferingUpdateListener;)V",
            ),
            (
                "setOnInfoListener",
                "(Landroid/media/MediaPlayer$OnInfoListener;)V",
            ),
            (
                "setOnCompletionListener",
                "(Landroid/media/MediaPlayer$OnCompletionListener;)V",
            ),
            (
                "setOnErrorListener",
                "(Landroid/media/MediaPlayer$OnErrorListener;)V",
            ),
        ] {
            e.call_method(&player, method, sig, &[O(&state)])?;
        }
        if let Some(address) = stream {
            let url = e.new_string(address)?;
            let map = e.new_object("java/util/HashMap", "()V", &[])?;
            let own = streaming::own(address);
            for (k, v) in headers(auth)
                .into_iter()
                .filter(|(_, v)| own && !v.is_empty())
                .chain([
                    ("android-allow-cross-domain-redirect", "0"),
                    (
                        "User-Agent",
                        concat!("NightwellMusic/", env!("CARGO_PKG_VERSION"), " (Android)"),
                    ),
                    ("Accept-Encoding", "identity"),
                ])
            {
                let (k, v) = (e.new_string(k)?, e.new_string(v)?);
                e.call_method(
                    &map,
                    "put",
                    "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
                    &[O(&k), O(&v)],
                )?;
            }
            e.call_method(
                &player,
                "setDataSource",
                "(Ljava/lang/String;Ljava/util/Map;)V",
                &[O(&url), O(&map)],
            )?;
        } else {
            let p = path;
            let name = e.new_string(p.to_string_lossy())?;
            e.call_method(
                &player,
                "setDataSource",
                "(Ljava/lang/String;)V",
                &[O(&name)],
            )?;
        }
        e.call_method(&player, "prepare", "()V", &[])?;
        Ok(mix::Prepared {
            duration: mix::media_duration(e, &player),
            player: e.new_global_ref(&player)?,
            updates: mix::Updates {
                state: e.new_global_ref(state)?,
                local: stream.is_none(),
                next_route: index + 1,
                route: label,
            },
        })
    })();
    if result.is_err() {
        clear(e);
        let _ = e.call_method(player, "release", "()V", &[]);
        clear(e);
    }
    result
}

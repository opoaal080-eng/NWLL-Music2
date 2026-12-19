// Blocking Android system APIs run only on attached worker threads.
use super::*;
use std::io::Write;
pub enum Reply {
    Document(Page, Option<files::Document>),
    Attachment(Job, isize, Vec<u8>),

    Http(Job, isize, Value, String),
    Audio(mix::Ticket, Option<mix::Prepared>),
    Art(
        String,
        u64,
        Option<GlobalRef>,
        Option<music::palette::Palette>,
    ),
    Event(live::Snapshot),
    Closed,
}
pub type Sender = std::sync::mpsc::Sender<(u64, Reply)>;
pub enum Work {
    File(GlobalRef, GlobalRef, files::Operation, Page),
    Upload(Request, String, Vec<u8>),

    Fetch(Request),
    Audio(mix::Ticket, String, music::stream::Route, GlobalRef),
    Events,
    Art(String, String, Option<Box<library::Track>>, i32, u64),
}
pub struct Task {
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
                            Reply::Http(r.job, code, v, cookie)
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
                            let (code, v, cookie) =
                                result.unwrap_or((-1, Value::Null, String::new()));
                            Reply::Http(r.job, code, v, cookie)
                        }
                        Work::Audio(gen, id, route, observer) => {
                            Reply::Audio(gen, prepare(e, &t.auth, &t.dir, &id, route, &observer))
                        }
                        Work::Art(id, url, track, size, ticket) => {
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
fn headers(auth: &Session) -> [(&'static str, &str); 5] {
    [
        ("Cookie", &auth.cookie),
        ("X-NW-Device-ID", &auth.device),
        ("X-NW-Device-Platform", "android"),
        ("X-NW-Device-Token", &auth.token),
        ("X-NW-Playback-Mode", "compact"),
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
    e.call_method(&c, "setConnectTimeout", "(I)V", &[I(9000)])?;
    e.call_method(&c, "setReadTimeout", "(I)V", &[I(timeout)])?;
    e.call_method(&c, "setInstanceFollowRedirects", "(Z)V", &[Z(0)])?;
    if url.starts_with(&format!("{ORIGIN}/")) {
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
        if downloading || events.is_some() {
            90000
        } else {
            20000
        },
    )?;
    let result = (|| -> Result<_> {
        if r.method != "GET" {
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
            for i in 1..64 {
                let field = e
                    .call_method(&c, "getHeaderFieldKey", "(I)Ljava/lang/String;", &[I(i)])?
                    .l()?;
                if field.is_null() {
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
        let tmp = dir.join(format!("tmp-{}-{}.audio", now(), crate::random()));
        let mut file = if downloading && status == 200 {
            fs::File::create(&tmp).ok()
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
                if total > 512 * 1024 * 1024 || f.write_all(block).is_err() {
                    let _ = fs::remove_file(&tmp);
                    return Ok((-1, Value::Null, cookie));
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
                    &tmp,
                    &library::audio(dir, id),
                    (len > 0).then_some(len as u64),
                    &crate::random().to_string(),
                );
                let _ = fs::remove_file(&tmp);
                return Ok(match saved {
                    Ok(len) => (200, json!({"bytes":len}), cookie),
                    Err(_) => (
                        -1,
                        json!({"error":"Файл повреждён или загружен не полностью"}),
                        cookie,
                    ),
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
    let _ = e.call_method(&c, "disconnect", "()V", &[]);
    result
}
fn image_bytes(e: &mut JNIEnv, auth: &Session, url: &str) -> Result<(isize, Vec<u8>)> {
    let c = open(e, auth, url, 10000)?;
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
fn prepare(
    e: &mut JNIEnv,
    auth: &Session,
    dir: &std::path::Path,
    id: &str,
    first: music::stream::Route,
    observer: &GlobalRef,
) -> Option<mix::Prepared> {
    let path = library::audio(dir, id);
    let mut local = path.is_file();
    let mut route = (!music::offline::local(id)).then_some(first);
    while local || route.is_some() {
        let player = e.new_object("android/media/MediaPlayer", "()V", &[]).ok()?;
        let state = e.new_object(observer, "()V", &[]).ok()?;
        let from_disk = local;
        let result = (|| -> Result<()> {
            e.call_method(
                &player,
                "setOnBufferingUpdateListener",
                "(Landroid/media/MediaPlayer$OnBufferingUpdateListener;)V",
                &[O(&state)],
            )?;
            e.call_method(
                &player,
                "setOnInfoListener",
                "(Landroid/media/MediaPlayer$OnInfoListener;)V",
                &[O(&state)],
            )?;
            e.call_method(
                &player,
                "setOnCompletionListener",
                "(Landroid/media/MediaPlayer$OnCompletionListener;)V",
                &[O(&state)],
            )?;
            if local {
                local = false;
                let path = e.new_string(path.to_string_lossy())?;
                e.call_method(
                    &player,
                    "setDataSource",
                    "(Ljava/lang/String;)V",
                    &[O(&path)],
                )?;
            } else {
                let r = route.take().unwrap();
                route = r.fallback();
                let url = e.new_string(r.url(id).ok_or(jni::errors::Error::NullPtr("track"))?)?;
                let map = e.new_object("java/util/HashMap", "()V", &[])?;
                for (k, v) in headers(auth)
                    .into_iter()
                    .chain([("android-allow-cross-domain-redirect", "0")])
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
            }
            e.call_method(&player, "prepare", "()V", &[])?;
            Ok(())
        })();
        if result.is_ok() {
            return Some(mix::Prepared {
                player: e.new_global_ref(player).ok()?,
                updates: mix::Updates {
                    state: e.new_global_ref(state).ok()?,
                    local: from_disk,
                },
            });
        }
        clear(e);
        let _ = e.call_method(player, "release", "()V", &[]);
        clear(e);
    }
    None
}

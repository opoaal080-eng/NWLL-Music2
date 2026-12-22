// All component callbacks are delivered on the Android main looper. Queue
// events instead of borrowing the activity during a re-entrant JNI call.
use super::*;
use jni::objects::{JClass, JValueGen::Long as L};
use std::cell::RefCell;
const PKG: &str = "fun.nightwell.music";
const CHANNEL: &str = "playback";
const NOTIFICATION: i32 = 59;
pub enum Event {
    Key(String, i64),
    Open(String),
    File(i32, Option<GlobalRef>),
}
thread_local! {
    static INBOX:RefCell<Vec<Event>>=const{RefCell::new(Vec::new())};
    static SNAPSHOT:RefCell<Option<(String,String,Option<GlobalRef>)>>=const{RefCell::new(None)};
}
fn post(ev: Event) {
    INBOX.with(|q| q.borrow_mut().push(ev))
}
pub fn take() -> Vec<Event> {
    INBOX.with(|q| std::mem::take(&mut *q.borrow_mut()))
}
fn action(e: &mut JNIEnv, intent: &JObject) -> Result<String> {
    if intent.is_null() {
        return Ok(String::new());
    }
    let a = e
        .call_method(intent, "getAction", "()Ljava/lang/String;", &[])?
        .l()?;
    if a.is_null() {
        return Ok(String::new());
    }
    text(e, a)
}
pub fn route(e: &mut JNIEnv, i: &JObject) {
    if let Ok(a) = action(e, i) {
        if a.starts_with("nw.") {
            post(Event::Open(a))
        }
    }
    clear(e);
}
#[no_mangle]
extern "system" fn Java_fun_nightwell_music_Host_navigate(mut e: JNIEnv, _: JClass, i: JObject) {
    route(&mut e, &i)
}
#[no_mangle]
extern "system" fn Java_fun_nightwell_music_Host_command(
    mut e: JNIEnv,
    _: JClass,
    key: JString,
    value: i64,
) {
    if let Ok(k) = text(&mut e, key.into()) {
        post(Event::Key(k, value))
    }
    clear(&mut e)
}
#[no_mangle]
extern "system" fn Java_fun_nightwell_music_Host_result(
    mut e: JNIEnv,
    _: JClass,
    n: i32,
    status: i32,
    i: JObject,
) {
    let uri = if status == -1 && !i.is_null() {
        e.call_method(&i, "getData", "()Landroid/net/Uri;", &[])
            .and_then(|v| v.l())
            .and_then(|o| e.new_global_ref(o))
            .ok()
            .filter(|o| !o.is_null())
    } else {
        None
    };
    post(Event::File(n, uri));
    clear(&mut e)
}
#[no_mangle]
extern "system" fn Java_fun_nightwell_music_Host_update(mut e: JNIEnv, _: JClass, c: JObject) {
    let _ = widgets(&mut e, &c);
    clear(&mut e)
}
#[no_mangle]
extern "system" fn Java_fun_nightwell_music_Host_promote(
    mut e: JNIEnv,
    _: JClass,
    svc: JObject,
    intent: JObject,
) {
    let result = (|| -> Result<()> {
        let key = action(&mut e, &intent)?;
        if key == "notify" {
            let arg = e.new_string("media")?;
            let note = e
                .call_method(
                    &intent,
                    "getParcelableExtra",
                    "(Ljava/lang/String;)Landroid/os/Parcelable;",
                    &[O(&arg)],
                )?
                .l()?;
            if !note.is_null() {
                e.call_method(
                    &svc,
                    "startForeground",
                    "(ILandroid/app/Notification;)V",
                    &[I(NOTIFICATION), O(&note)],
                )?;
            }
        } else {
            post(Event::Key(key, 0))
        }
        Ok(())
    })();
    if result.is_err() {
        clear(&mut e);
        let _ = e.call_method(&svc, "stopSelf", "()V", &[]);
        clear(&mut e)
    }
}
pub fn resource(e: &mut JNIEnv, c: &JObject, kind: &str, id: &str) -> Result<i32> {
    let res = e
        .call_method(c, "getResources", "()Landroid/content/res/Resources;", &[])?
        .l()?;
    let (a, b, p) = (e.new_string(id)?, e.new_string(kind)?, e.new_string(PKG)?);
    e.call_method(
        res,
        "getIdentifier",
        "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
        &[O(&a), O(&b), O(&p)],
    )?
    .i()
}
fn intent<'a>(e: &mut JNIEnv<'a>, service: bool, key: &str) -> Result<JObject<'a>> {
    let key = e.new_string(key)?;
    let i = e.new_object(
        "android/content/Intent",
        "(Ljava/lang/String;)V",
        &[O(&key)],
    )?;
    let package = e.new_string(PKG)?;
    let class = e.new_string(if service {
        "fun.nightwell.music.Host$Playback"
    } else {
        "fun.nightwell.music.Host"
    })?;
    e.call_method(
        &i,
        "setClassName",
        "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
        &[O(&package), O(&class)],
    )?;
    Ok(i)
}
fn tap<'a>(e: &mut JNIEnv<'a>, c: &JObject, service: bool, key: &str) -> Result<JObject<'a>> {
    let i = intent(e, service, key)?;
    e.call_static_method(
        "android/app/PendingIntent",
        if service { "getService" } else { "getActivity" },
        "(Landroid/content/Context;ILandroid/content/Intent;I)Landroid/app/PendingIntent;",
        &[O(c), I(0), O(&i), I(0x0c000000)],
    )?
    .l()
}
fn widget<'a>(e: &mut JNIEnv<'a>, c: &JObject, quick: bool) -> Result<(JObject<'a>, JObject<'a>)> {
    let manager = e
        .call_static_method(
            "android/appwidget/AppWidgetManager",
            "getInstance",
            "(Landroid/content/Context;)Landroid/appwidget/AppWidgetManager;",
            &[O(c)],
        )?
        .l()?;
    let class = e.new_string(if quick {
        "fun.nightwell.music.Host$Quick"
    } else {
        "fun.nightwell.music.Host$Now"
    })?;
    let component = e.new_object(
        "android/content/ComponentName",
        "(Landroid/content/Context;Ljava/lang/String;)V",
        &[O(c), O(&class)],
    )?;
    Ok((manager, component))
}
pub fn pin(e: &mut JNIEnv, c: &JObject, quick: bool) -> Result<bool> {
    let (m, k) = widget(e, c, quick)?;
    e.call_method(
        m,
        "requestPinAppWidget",
        "(Landroid/content/ComponentName;Landroid/os/Bundle;Landroid/app/PendingIntent;)Z",
        &[O(&k), O(&JObject::null()), O(&JObject::null())],
    )?
    .z()
}
fn widgets(e: &mut JNIEnv, c: &JObject) -> Result<()> {
    for quick in [false, true] {
        let (m, k) = widget(e, c, quick)?;
        let ids = e
            .call_method(
                &m,
                "getAppWidgetIds",
                "(Landroid/content/ComponentName;)[I",
                &[O(&k)],
            )?
            .l()?;
        if e.get_array_length(&jni::objects::JIntArray::from(ids))? == 0 {
            continue;
        }
        let layout = resource(
            e,
            c,
            "layout",
            if quick { "widget_quick" } else { "widget_now" },
        )?;
        let pkg = e.new_string(PKG)?;
        let v = e.new_object(
            "android/widget/RemoteViews",
            "(Ljava/lang/String;I)V",
            &[O(&pkg), I(layout)],
        )?;
        if !quick {
            if let Some((title, artist, cover)) = SNAPSHOT.with(|s| s.borrow().clone()) {
                for (id, val) in [("track", title), ("artist", artist)] {
                    let id = resource(e, c, "id", id)?;
                    let value = e.new_string(val)?;
                    e.call_method(
                        &v,
                        "setTextViewText",
                        "(ILjava/lang/CharSequence;)V",
                        &[I(id), O(&value)],
                    )?;
                }
                if let Some(bitmap) = cover {
                    let id = resource(e, c, "id", "cover")?;
                    e.call_method(
                        &v,
                        "setImageViewBitmap",
                        "(ILandroid/graphics/Bitmap;)V",
                        &[I(id), O(&bitmap)],
                    )?;
                }
            }
        }
        let targets: &[&str] = if quick {
            &["home", "likes", "search", "offline"]
        } else {
            &["panel"]
        };
        for id in targets {
            let view = resource(e, c, "id", id)?;
            let t = tap(e, c, false, &format!("nw.{id}"))?;
            e.call_method(
                &v,
                "setOnClickPendingIntent",
                "(ILandroid/app/PendingIntent;)V",
                &[I(view), O(&t)],
            )?;
        }
        e.call_method(
            &m,
            "updateAppWidget",
            "(Landroid/content/ComponentName;Landroid/widget/RemoteViews;)V",
            &[O(&k), O(&v)],
        )?;
    }
    Ok(())
}
#[derive(Default)]
pub(super) struct Media {
    session: Option<GlobalRef>,
    last: Option<(String, bool, bool, bool)>,
    duration_ms: i64,
    position: f64,
    buffered: f64,
    foreground: bool,
    last_time: Option<Instant>,
}
impl Media {
    pub fn close(&mut self, e: &mut JNIEnv, c: &JObject) {
        if let Some(s) = self.session.take() {
            let _ = e.call_method(&s, "release", "()V", &[]);
            clear(e)
        }
        if self.foreground {
            if let Ok(i) = intent(e, true, "notify") {
                let _ = e.call_method(c, "stopService", "(Landroid/content/Intent;)Z", &[O(&i)]);
            }
            clear(e);
        }
        SNAPSHOT.with(|s| *s.borrow_mut() = None);
        let _ = widgets(e, c);
        clear(e);
        *self = Self::default()
    }
    fn session(&mut self, e: &mut JNIEnv, c: &JObject) -> Result<GlobalRef> {
        if let Some(s) = &self.session {
            return Ok(s.clone());
        }
        let tag = e.new_string("Nightwell Music")?;
        let s = e.new_object(
            "android/media/session/MediaSession",
            "(Landroid/content/Context;Ljava/lang/String;)V",
            &[O(c), O(&tag)],
        )?;
        // NativeActivity's timer is not a Java frame. Use the activity loader.
        let loader = e
            .call_method(c, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
            .l()?;
        let name = e.new_string("fun.nightwell.music.Host$Controls")?;
        let cls = JClass::from(
            e.call_method(
                loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[O(&name)],
            )?
            .l()?,
        );
        let callback = e.new_object(cls, "()V", &[])?;
        e.call_method(
            &s,
            "setCallback",
            "(Landroid/media/session/MediaSession$Callback;)V",
            &[O(&callback)],
        )?;
        let open = tap(e, c, false, "nw.panel")?;
        e.call_method(
            &s,
            "setSessionActivity",
            "(Landroid/app/PendingIntent;)V",
            &[O(&open)],
        )?;
        e.call_method(&s, "setActive", "(Z)V", &[Z(1)])?;
        let s = e.new_global_ref(s)?;
        self.session = Some(s.clone());
        Ok(s)
    }
    fn notify(
        &mut self,
        e: &mut JNIEnv,
        c: &JObject,
        session: &JObject,
        title: &str,
        artist: &str,
        playing: bool,
        art: Option<&GlobalRef>,
    ) -> Result<()> {
        let key = e.new_string(CHANNEL)?;
        let name = e.new_string("Воспроизведение")?;
        let channel = e.new_object(
            "android/app/NotificationChannel",
            "(Ljava/lang/String;Ljava/lang/CharSequence;I)V",
            &[O(&key), O(&name), I(2)],
        )?;
        let service = e.new_string("notification")?;
        let manager = e
            .call_method(
                c,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[O(&service)],
            )?
            .l()?;
        e.call_method(
            &manager,
            "createNotificationChannel",
            "(Landroid/app/NotificationChannel;)V",
            &[O(&channel)],
        )?;
        let b = e.new_object(
            "android/app/Notification$Builder",
            "(Landroid/content/Context;Ljava/lang/String;)V",
            &[O(c), O(&key)],
        )?;
        let icon = resource(e, c, "drawable", "nw_brand")?;
        e.call_method(
            &b,
            "setSmallIcon",
            "(I)Landroid/app/Notification$Builder;",
            &[I(icon)],
        )?;
        for (method, value) in [("setContentTitle", title), ("setContentText", artist)] {
            let value = e.new_string(value)?;
            e.call_method(
                &b,
                method,
                "(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;",
                &[O(&value)],
            )?;
        }
        if let Some(bitmap) = art {
            e.call_method(
                &b,
                "setLargeIcon",
                "(Landroid/graphics/Bitmap;)Landroid/app/Notification$Builder;",
                &[O(bitmap)],
            )?;
        }
        let open = tap(e, c, false, "nw.panel")?;
        e.call_method(
            &b,
            "setContentIntent",
            "(Landroid/app/PendingIntent;)Landroid/app/Notification$Builder;",
            &[O(&open)],
        )?;
        e.call_method(
            &b,
            "setOnlyAlertOnce",
            "(Z)Landroid/app/Notification$Builder;",
            &[Z(1)],
        )?;
        e.call_method(
            &b,
            "setOngoing",
            "(Z)Landroid/app/Notification$Builder;",
            &[Z(playing as u8)],
        )?;
        for (key, icon, label) in [
            ("prev", "nw_backward_end_fill", "Назад"),
            if playing {
                ("pause", "nw_pause_fill", "Пауза")
            } else {
                ("play", "nw_play_fill", "Играть")
            },
            ("next", "nw_forward_end_fill", "Дальше"),
        ] {
            let icon = resource(e, c, "drawable", icon)?;
            let label = e.new_string(label)?;
            let tap = tap(e, c, true, key)?;
            e.call_method(&b,"addAction","(ILjava/lang/CharSequence;Landroid/app/PendingIntent;)Landroid/app/Notification$Builder;",&[I(icon),O(&label),O(&tap)])?;
        }
        let token = e
            .call_method(
                session,
                "getSessionToken",
                "()Landroid/media/session/MediaSession$Token;",
                &[],
            )?
            .l()?;
        let style = e.new_object("android/app/Notification$MediaStyle", "()V", &[])?;
        e.call_method(
            &style,
            "setMediaSession",
            "(Landroid/media/session/MediaSession$Token;)Landroid/app/Notification$MediaStyle;",
            &[O(&token)],
        )?;
        let compact = e.new_int_array(3)?;
        e.set_int_array_region(&compact, 0, &[0, 1, 2])?;
        e.call_method(
            &style,
            "setShowActionsInCompactView",
            "([I)Landroid/app/Notification$MediaStyle;",
            &[O(&compact)],
        )?;
        e.call_method(
            &b,
            "setStyle",
            "(Landroid/app/Notification$Style;)Landroid/app/Notification$Builder;",
            &[O(&style)],
        )?;
        let note = e
            .call_method(&b, "build", "()Landroid/app/Notification;", &[])?
            .l()?;
        if self.foreground {
            // Updating a playing service from the lock screen needs no new start.
            e.call_method(
                &manager,
                "notify",
                "(ILandroid/app/Notification;)V",
                &[I(NOTIFICATION), O(&note)],
            )?;
            return Ok(());
        }
        let i = intent(e, true, "notify")?;
        let arg = e.new_string("media")?;
        e.call_method(
            &i,
            "putExtra",
            "(Ljava/lang/String;Landroid/os/Parcelable;)Landroid/content/Intent;",
            &[O(&arg), O(&note)],
        )?;
        e.call_method(
            c,
            "startForegroundService",
            "(Landroid/content/Intent;)Landroid/content/ComponentName;",
            &[O(&i)],
        )?;
        self.foreground = true;
        Ok(())
    }
}
impl Native {
    pub(super) fn sync_media(&mut self, e: &mut JNIEnv) -> Result<()> {
        let app = &self.app;
        let c = self.activity.as_obj();
        let Some(id) = app
            .db
            .queue
            .current()
            .filter(|_| app.signed() && app.live.remote().is_none())
        else {
            if self.media.last.is_some() {
                self.media.close(e, c)
            }
            return Ok(());
        };
        let playing = app.playing;
        let loading = app.loading || playing && self.mix.waiting;
        let duration = app.observed_duration();
        let duration_ms = if duration > 0. {
            (duration * 1000.).round() as i64
        } else {
            -1
        };
        let buffered = self.mix.buffered * duration;
        let bitmap = self.art.get(id);
        let pos = app.db.queue.position;
        let m = &mut self.media;
        let changed = m.duration_ms != duration_ms
            || m.last.as_ref().is_none_or(|(old, p, l, art)| {
                old != id || playing != *p || loading != *l || bitmap.is_some() != *art
            });
        let predicted = m.position
            + if playing {
                m.last_time.map_or(0., |t| t.elapsed().as_secs_f64())
            } else {
                0.
            };
        if !changed && (pos - predicted).abs() < 1.2 && (buffered - m.buffered).abs() < 1. {
            return Ok(());
        }
        let (title, artist) = ui::track_names(&app.db, id);
        let mut cover = None;
        if changed {
            m.duration_ms = duration_ms;
            m.last = Some((id.to_string(), playing, loading, bitmap.is_some()));
            if let Some(b) = bitmap {
                let thumb = e
                    .call_static_method(
                        "android/graphics/Bitmap",
                        "createScaledBitmap",
                        "(Landroid/graphics/Bitmap;IIZ)Landroid/graphics/Bitmap;",
                        &[O(b), I(180), I(180), Z(1)],
                    )?
                    .l()?;
                cover = Some(e.new_global_ref(thumb)?)
            }
            if !app.preview {
                SNAPSHOT.with(|s| {
                    *s.borrow_mut() = Some((title.clone(), artist.clone(), cover.clone()))
                });
                let _ = widgets(e, c);
                clear(e);
            }
        }
        m.position = pos;
        m.buffered = buffered;
        m.last_time = Some(Instant::now());
        if !playing && !loading && m.session.is_none() {
            return Ok(());
        }
        let s = m.session(e, c)?;
        let builder = e.new_object("android/media/session/PlaybackState$Builder", "()V", &[])?;
        e.call_method(
            &builder,
            "setActions",
            "(J)Landroid/media/session/PlaybackState$Builder;",
            &[L(1 | 2 | 4 | 16 | 32 | 256 | 512)],
        )?;
        e.call_method(
            &builder,
            "setBufferedPosition",
            "(J)Landroid/media/session/PlaybackState$Builder;",
            &[L((buffered * 1000.) as i64)],
        )?;
        e.call_method(
            &builder,
            "setState",
            "(IJF)Landroid/media/session/PlaybackState$Builder;",
            &[
                I(if loading {
                    6
                } else if playing {
                    3
                } else {
                    2
                }),
                L((pos * 1000.) as i64),
                F(if playing { 1. } else { 0. }),
            ],
        )?;
        let state = e
            .call_method(
                builder,
                "build",
                "()Landroid/media/session/PlaybackState;",
                &[],
            )?
            .l()?;
        e.call_method(
            &s,
            "setPlaybackState",
            "(Landroid/media/session/PlaybackState;)V",
            &[O(&state)],
        )?;
        if changed {
            let b = e.new_object("android/media/MediaMetadata$Builder", "()V", &[])?;
            for (name, value) in [
                ("android.media.metadata.TITLE", &title),
                ("android.media.metadata.ARTIST", &artist),
            ] {
                let k = e.new_string(name)?;
                let v = e.new_string(value)?;
                e.call_method(
                    &b,
                    "putString",
                    "(Ljava/lang/String;Ljava/lang/String;)Landroid/media/MediaMetadata$Builder;",
                    &[O(&k), O(&v)],
                )?;
            }
            if let Some(ref bitmap) = cover {
                let k = e.new_string("android.media.metadata.ALBUM_ART")?;
                e.call_method(&b,"putBitmap","(Ljava/lang/String;Landroid/graphics/Bitmap;)Landroid/media/MediaMetadata$Builder;",&[O(&k),O(bitmap)])?;
            }
            let k = e.new_string("android.media.metadata.DURATION")?;
            e.call_method(
                &b,
                "putLong",
                "(Ljava/lang/String;J)Landroid/media/MediaMetadata$Builder;",
                &[O(&k), L(duration_ms)],
            )?;
            let data = e
                .call_method(b, "build", "()Landroid/media/MediaMetadata;", &[])?
                .l()?;
            e.call_method(
                &s,
                "setMetadata",
                "(Landroid/media/MediaMetadata;)V",
                &[O(&data)],
            )?;
            m.notify(e, c, &s, &title, &artist, playing, cover.as_ref())?;
        }
        Ok(())
    }
    pub(super) fn system_events(&mut self, e: &mut JNIEnv) -> Result<()> {
        for event in take() {
            match event {
                Event::Open(key) if self.app.signed() => {
                    let page = match key.as_str() {
                        "nw.home" => Page::Home,
                        "nw.search" => Page::Search,
                        "nw.offline" => Page::Downloads,
                        "nw.likes" => Page::Likes,
                        "nw.panel" if self.app.db.queue.current().is_some() => Page::Full,
                        _ => continue,
                    };
                    self.act(Action::Go(page))
                }
                Event::Key(key, n) if self.app.signed() => match key.as_str() {
                    "play" if !self.app.playing && !self.app.loading => self.act(Action::Toggle),
                    "pause" if self.app.playing || self.app.loading => self.act(Action::Toggle),
                    "prev" => self.act(Action::Prev),
                    "next" => self.act(Action::Next),
                    "seek" => self.act(Action::SeekTo(n as f64 / 1000.)),
                    "stop" => {
                        if self.app.playing || self.app.loading {
                            self.act(Action::Toggle)
                        }
                        self.media.close(e, &self.activity)
                    }
                    _ => (),
                },
                Event::File(code, uri) => self.picked(e, code, uri)?,
                _ => (),
            }
        }
        Ok(())
    }
}

// Android 7+ exposes the output used by this player. Querying the route does
// not need permission to enumerate nearby Bluetooth devices.
pub(super) fn model_name(e: &mut JNIEnv) -> Result<String> {
    let s = e
        .get_static_field("android/os/Build", "MODEL", "Ljava/lang/String;")?
        .l()?;
    text(e, s)
}
pub(super) fn routed_name(e: &mut JNIEnv, player: &GlobalRef) -> Result<String> {
    let route = e
        .call_method(
            player,
            "getRoutedDevice",
            "()Landroid/media/AudioDeviceInfo;",
            &[],
        )?
        .l()?;
    if route.is_null() {
        return Ok(String::new());
    }
    let kind = e.call_method(&route, "getType", "()I", &[])?.i()?;
    if matches!(kind, 1 | 2 | 24) {
        return Ok(String::new());
    }
    let product = e
        .call_method(&route, "getProductName", "()Ljava/lang/CharSequence;", &[])?
        .l()?;
    if product.is_null() {
        return Ok(String::new());
    }
    let s = e
        .call_method(product, "toString", "()Ljava/lang/String;", &[])?
        .l()?;
    text(e, s)
}

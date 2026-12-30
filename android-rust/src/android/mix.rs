//! MediaPlayer observers and transitions. Each player owns its own observer,
//! including during blocking prepare() on a worker and after a skip.
use super::*;

#[no_mangle]
extern "system" fn Java_fun_nightwell_music_Host_00024Audio_onBufferingUpdate(
    mut e: JNIEnv,
    state: JObject,
    _: JObject,
    percent: i32,
) {
    let _ = e.set_field(state, "percent", "I", I(percent.clamp(0, 100)));
    clear(&mut e);
}

#[no_mangle]
extern "system" fn Java_fun_nightwell_music_Host_00024Audio_onInfo(
    mut e: JNIEnv,
    state: JObject,
    _: JObject,
    what: i32,
    _: i32,
) -> u8 {
    // MEDIA_INFO_BUFFERING_START / MEDIA_INFO_BUFFERING_END
    if matches!(what, 701 | 702) {
        let _ = e.set_field(state, "waiting", "I", I((what == 701) as i32));
        clear(&mut e);
    }
    0
}

#[no_mangle]
extern "system" fn Java_fun_nightwell_music_Host_00024Audio_onCompletion(
    mut e: JNIEnv,
    state: JObject,
    _: JObject,
) {
    let _ = e.set_field(state, "finished", "I", I(1));
    clear(&mut e);
}

#[no_mangle]
extern "system" fn Java_fun_nightwell_music_Host_00024Audio_onError(
    mut e: JNIEnv,
    state: JObject,
    _: JObject,
    _: i32,
    _: i32,
) -> u8 {
    // A decoder/network failure is not the end of the song.
    let _ = e.set_field(state, "failed", "I", I(1));
    clear(&mut e);
    1
}
use std::sync::atomic::{AtomicBool, Ordering};
pub enum Ticket {
    Current(u64),
    Next(u64),
}
pub struct Updates {
    pub state: GlobalRef,
    pub local: bool,
    pub next_route: usize,
    pub route: &'static str,
}
pub struct Prepared {
    pub duration: f64,
    pub player: GlobalRef,
    pub updates: Updates,
}
struct Next {
    serial: u64,
    // None while preparing, otherwise the first untried full-playback route.
    failed: Option<(usize, Instant)>,
    id: String,
    route: music::stream::Route,
    ready: Option<Prepared>,
    linked: bool,
    overlap: f64,
}
struct Tail {
    player: GlobalRef,
    effects: [Option<GlobalRef>; 2],
    volume: f32,
    held: Instant,
    blending: Option<Instant>,
    duration: f64,
}
#[derive(Default)]
pub(super) struct Mixer {
    observer: Option<GlobalRef>,
    checked_duration: Option<Instant>,
    pub(super) watch: music::stream::Monitor,
    recovery: music::playback::Recovery,
    retry_generation: Option<u64>,
    initial_failure: Option<String>,
    current_cancel: Option<Arc<AtomicBool>>,
    preload_cancel: Option<Arc<AtomicBool>>,
    promoted: Option<(u64, u64)>,
    serial: u64,
    next: Option<Next>,
    tail: Option<Tail>,
    updates: Option<Updates>,
    pub buffered: f64,
    pub waiting: bool,
    pub volume: f32,
    pub gain: f32,
}

impl Mixer {
    pub(super) fn transitioning(&self) -> bool {
        self.tail.as_ref().is_some_and(|t| t.blending.is_some())
    }
}

pub(super) fn media_duration(e: &mut JNIEnv, player: &JObject) -> f64 {
    match e
        .call_method(player, "getDuration", "()I", &[])
        .and_then(|v| v.i())
    {
        Ok(ms) => ms.max(0) as f64 / 1000.,
        Err(_) => {
            clear(e);
            0.
        }
    }
}

fn volume(e: &mut JNIEnv, p: &GlobalRef, v: f32) -> Result<()> {
    e.call_method(p, "setVolume", "(FF)V", &[F(v), F(v)])?;
    Ok(())
}
pub(super) fn release(e: &mut JNIEnv, player: GlobalRef) {
    let _ = e.call_method(player, "release", "()V", &[]);
    clear(e);
}

// A network decoder may wait for a socket during release(). Silence it on
// the looper, then dispose it on a separate thread from new audio requests.
pub(super) fn release_queue(vm: Arc<JavaVM>) -> mpsc::Sender<GlobalRef> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let Ok(mut e) = vm.attach_current_thread() else {
            return;
        };
        for player in rx {
            let _ = e.with_local_frame(8, |e| -> Result<()> {
                release(e, player);
                Ok(())
            });
        }
    });
    tx
}
impl Native {
    pub(super) fn retire(&self, e: &mut JNIEnv, player: GlobalRef) {
        if volume(e, &player, 0.).is_err() {
            clear(e);
            release(e, player);
        } else if let Err(failed) = self.retired.send(player) {
            release(e, failed.0);
        }
    }
    fn route(&self, id: &str) -> music::stream::Route {
        let db = &self.app.db;
        music::stream::Route::first(
            db.tracks.get(id),
            db.settings.quality,
            db.session.quality_available,
        )
    }
    fn request_audio(
        &mut self,
        e: &mut JNIEnv,
        ticket: Ticket,
        id: String,
        skip: usize,
    ) -> Result<()> {
        if self.mix.observer.is_none() {
            let loader = e
                .call_method(
                    &self.activity,
                    "getClassLoader",
                    "()Ljava/lang/ClassLoader;",
                    &[],
                )?
                .l()?;
            let name = e.new_string("fun.nightwell.music.Host$Audio")?;
            let cls = e
                .call_method(
                    loader,
                    "loadClass",
                    "(Ljava/lang/String;)Ljava/lang/Class;",
                    &[O(&name)],
                )?
                .l()?;
            self.mix.observer = Some(e.new_global_ref(cls)?);
        }
        let route = self.route(&id);
        let slot = match ticket {
            Ticket::Current(_) => &mut self.mix.current_cancel,
            Ticket::Next(_) => &mut self.mix.preload_cancel,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        if let Some(old) = slot.replace(cancel.clone()) {
            old.store(true, Ordering::Relaxed)
        }
        let retry = matches!(ticket,Ticket::Current(g) if Some(g)==self.mix.retry_generation);
        let track = self.app.db.tracks.get(&id);
        let cloud = streaming::soundcloud(&id, track);
        let expected = timeline::catalog(track);
        self.task(Work::Audio(
            ticket,
            id,
            cloud,
            expected,
            route,
            self.mix.observer.as_ref().unwrap().clone(),
            cancel,
            skip,
            retry,
        ));
        Ok(())
    }

    fn discard_next(&mut self, e: &mut JNIEnv) {
        if let Some(flag) = self.mix.preload_cancel.take() {
            flag.store(true, Ordering::Relaxed)
        }
        if let Some(next) = self.mix.next.take() {
            if next.linked {
                if let Some(p) = &self.player {
                    let _ = e.call_method(
                        p,
                        "setNextMediaPlayer",
                        "(Landroid/media/MediaPlayer;)V",
                        &[O(&JObject::null())],
                    );
                    clear(e);
                }
            }
            if let Some(audio) = next.ready {
                self.retire(e, audio.player);
            }
        }
    }

    pub(super) fn finish_tail(&mut self, e: &mut JNIEnv) {
        if let Some(old) = self.mix.tail.take() {
            self.retire(e, old.player);
            for effect in old.effects.into_iter().flatten() {
                release(e, effect);
            }
        }
        self.mix.gain = 1.;
        if let Some(p) = &self.player {
            let _ = volume(e, p, self.mix.volume);
            clear(e);
        }
    }

    pub(super) fn stop(&mut self, e: &mut JNIEnv) {
        self.discard_next(e);
        self.release_current(e);
        self.finish_tail(e);
    }

    fn release_current(&mut self, e: &mut JNIEnv) {
        self.mix.promoted = None;
        if let Some(flag) = self.mix.current_cancel.take() {
            flag.store(true, Ordering::Relaxed)
        }
        self.room_mix = Default::default();
        self.mix.watch = Default::default();
        self.mix.updates = None;
        self.mix.buffered = 0.;
        self.mix.waiting = false;
        if let Some(player) = self.player.take() {
            self.retire(e, player);
        }
        for obj in [self.reverb.take(), self.eq.take()].into_iter().flatten() {
            release(e, obj);
        }
    }

    fn hold_current(&mut self, e: &mut JNIEnv, duration: f64, keep: bool) {
        if let Some(p) = &self.player {
            let playing = e
                .call_method(p, "isPlaying", "()Z", &[])
                .and_then(|v| v.z())
                .unwrap_or(false);
            clear(e);
            if playing && keep {
                self.finish_tail(e);
                self.mix.tail = Some(Tail {
                    player: self.player.take().unwrap(),
                    effects: [self.reverb.take(), self.eq.take()],
                    volume: self.mix.volume,
                    held: Instant::now(),
                    blending: None,
                    duration,
                });
            } else {
                self.finish_tail(e);
            }
        } else if !keep {
            self.finish_tail(e);
        }
        self.release_current(e);
    }

    pub(super) fn play_request(&mut self, e: &mut JNIEnv, g: u64) -> Result<()> {
        if g != self.app.gen || !self.app.loading {
            return Ok(());
        }
        let Some(id) = self.app.db.queue.current().map(str::to_owned) else {
            self.stop(e);
            self.app.loading = false;
            return Ok(());
        };
        self.mix.retry_generation = None;
        self.mix.recovery = Default::default();
        self.mix.initial_failure = None;
        let duration = self.app.db.settings.fade.min(10) as f64;
        let keep = self.app.autoplay
            && self.app.clip.is_none()
            && (self.app.db.settings.seamless || duration > 0.);
        // A manual skip can use the prepared decoder even with crossfade off.
        // Transfer an in-flight job rather than cancelling and opening it twice.
        let matching = self.app.autoplay
            && self.app.clip.is_none()
            && self.app.db.queue.position == 0.
            && self
                .mix
                .next
                .as_ref()
                .is_some_and(|n| n.id == id && n.route == self.route(&id));
        let mut prepared = None;
        let mut pending = None;
        let mut skip = 0;
        if let Some(next) = self.mix.next.as_mut().filter(|_| matching) {
            prepared = next.ready.take();
            if let Some((resume, at)) = next.failed {
                if at.elapsed().as_secs() < 15 {
                    skip = resume;
                }
            } else if prepared.is_none() {
                pending = self
                    .mix
                    .preload_cancel
                    .take()
                    .map(|cancel| (next.serial, cancel));
            }
        }
        self.discard_next(e);
        self.hold_current(e, duration, keep);
        if let Some(audio) = prepared {
            self.app.loading = false;
            return self.activate(e, audio);
        }
        if let Some((serial, cancel)) = pending {
            self.mix.current_cancel = Some(cancel);
            self.mix.promoted = Some((serial, g));
            return Ok(());
        }
        if let Err(err) = self.request_audio(e, Ticket::Current(g), id, skip) {
            self.app.loading = false;
            self.stop(e);
            return Err(err);
        }
        Ok(())
    }

    pub(super) fn poll_recovery(&mut self, e: &mut JNIEnv) -> Result<()> {
        let Some(g) = self.mix.retry_generation else {
            return Ok(());
        };
        if !self.app.loading || self.app.gen != g {
            self.mix.retry_generation = None;
        } else if self.mix.recovery.ready(now()) {
            if let Some(id) = self.app.db.queue.current().map(str::to_owned) {
                if let Err(err) = self.request_audio(e, Ticket::Current(g), id, 0) {
                    self.app.loading = false;
                    self.dirty = true;
                    return Err(err);
                }
            }
        }
        Ok(())
    }

    pub(super) fn audio_reply(
        &mut self,
        e: &mut JNIEnv,
        ticket: Ticket,
        audio: Option<Prepared>,
        failure: streaming::Failure,
    ) -> Result<()> {
        let status = failure.status;
        if let Ticket::Next(serial) = ticket {
            if self.mix.promoted == Some((serial, self.app.gen)) && self.app.loading {
                self.mix.promoted = None;
                let g = self.app.gen;
                if audio.is_none() && !failure.terminal() {
                    if let Some(id) = self.app.db.queue.current().map(str::to_owned) {
                        if let Err(err) =
                            self.request_audio(e, Ticket::Current(g), id, failure.resume_slot)
                        {
                            self.app.loading = false;
                            self.dirty = true;
                            return Err(err);
                        }
                        return Ok(());
                    }
                }
                self.dirty = true;
                self.layout = None;
                return self.audio_reply(e, Ticket::Current(g), audio, failure);
            }
        }
        match ticket {
            Ticket::Current(g) if g == self.app.gen && self.app.loading => {
                if audio.is_none() && self.app.renew_stream(status) {
                    self.stop(e);
                    return Ok(());
                }
                // Retry only the canonical file, without repeating the full
                // route chain or another offline export. Never retry auth errors.
                if audio.is_none()
                    && self.app.online
                    && (matches!(status, 0 | 408 | 500 | 502 | 503 | 504)
                        || (matches!(status, -1 | 200 | 206)
                            && self.mix.retry_generation.is_none()
                            && self.app.db.queue.current().is_some_and(|id| {
                                streaming::soundcloud(id, self.app.db.tracks.get(id))
                            })))
                    && self.mix.recovery.schedule(now())
                {
                    self.stop(e);
                    if self.mix.retry_generation.is_none() {
                        self.mix.initial_failure = Some(failure.summary());
                    }
                    self.mix.retry_generation = Some(g);
                    return Ok(());
                }
                let initial = self.mix.initial_failure.take();
                self.mix.retry_generation = None;
                self.app.loading = false;
                if let Some(audio) = audio {
                    self.activate(e, audio)?;
                } else {
                    self.stop(e);
                    self.app.playing = false;
                    self.app.live.changed();
                    let detail = failure.summary();
                    self.app.db.session.last_stream_failure = Some(match initial {
                        Some(first) if first != detail => format!("{first}\nПовтор · {detail}"),
                        _ => detail,
                    });
                    self.app.notice = match status {
                        409 => "Проверь доступ устройства в профиле".into(),
                        202 => "Аудио ещё готовится. Повтори через несколько секунд".into(),
                        -2 => "Вместо полного трека пришёл фрагмент".into(),
                        -1 => "Android не смог декодировать аудио".into(),
                        0 => "Не удалось связаться с сервером аудио".into(),
                        401 => "Сессия истекла. Войди снова".into(),
                        403 => "Сервер ограничил доступ к треку".into(),
                        404 | 410 => "Трек недоступен у источника".into(),
                        429 => "Слишком много запросов. Попробуй позже".into(),
                        500..=599 => format!("Сервис музыки временно недоступен ({status})"),
                        200 | 206 => "Получен неполный или неверный аудиофайл".into(),
                        _ => format!("Ошибка аудиопотока ({status})"),
                    };
                    self.toast(e, &self.app.notice)?;
                }
            }
            Ticket::Next(serial) if self.mix.next.as_ref().is_some_and(|n| n.serial == serial) => {
                let next = self.mix.next.as_mut().unwrap();
                if audio.is_none() {
                    next.failed = Some((failure.resume_slot, Instant::now()));
                }
                next.ready = audio;
            }
            _ => {
                if let Some(old) = audio {
                    self.retire(e, old.player);
                }
            }
        }
        Ok(())
    }

    fn activate(&mut self, e: &mut JNIEnv, audio: Prepared) -> Result<()> {
        self.mix.watch = Default::default();
        self.app.duration = audio.duration;
        self.mix.checked_duration = Some(Instant::now());
        self.app.db.session.transport = Some(audio.updates.route.into());
        self.mix.updates = Some(audio.updates);
        self.player = Some(audio.player);
        self.mix.gain = if self.mix.tail.as_ref().is_some_and(|t| t.duration > 0.) {
            0.
        } else {
            1.
        };
        self.mix.volume = self.track_volume();
        let started = (|| -> Result<()> {
            volume(
                e,
                self.player.as_ref().unwrap(),
                self.mix.volume * self.mix.gain,
            )?;
            self.ready(e)?;
            self.sample_buffer(e)?;
            self.blend(e)
        })();
        if started.is_err() {
            clear(e);
            // Some devices do not report the decoder failure until start().
            // Continue with the next source just as for onError.
            if let Some(u) = &self.mix.updates {
                if self
                    .app
                    .db
                    .queue
                    .current()
                    .is_some_and(|id| streaming::soundcloud(id, self.app.db.tracks.get(id)))
                    && u.next_route <= 7
                {
                    e.set_field(&u.state, "failed", "I", I(1))?;
                    self.app.playing = self.app.autoplay;
                    return self.sample_buffer(e);
                }
            }
            self.stop(e);
            self.app.playing = false;
            self.toast(e, "Не удалось запустить трек")?;
        }
        self.dirty = true;
        Ok(())
    }
    fn track_volume(&self) -> f32 {
        let db = &self.app.db;
        let profile = db
            .queue
            .current()
            .and_then(|id| db.sound.get(id))
            .copied()
            .unwrap_or_default();
        music::preferences::combined(profile, &db.settings).volume as f32
    }

    // Streaming extractors can revise their estimate after prepare(). Recheck
    // sparsely on playback ticks, never on a frame or for a known local file.
    pub(super) fn refresh_duration(&mut self, e: &mut JNIEnv) {
        let Some(p) = self.player.as_ref() else {
            return;
        };
        if (self.mix.updates.as_ref().is_some_and(|u| u.local) && self.app.duration > 0.)
            || self
                .mix
                .checked_duration
                .is_some_and(|at| at.elapsed().as_secs() < 1)
        {
            return;
        }
        self.mix.checked_duration = Some(Instant::now());
        let d = media_duration(e, p);
        if d > 0. && (self.app.duration - d).abs() >= 0.001 {
            self.app.duration = d;
            self.dirty = true;
        }
    }

    pub(super) fn watch_stream(&mut self, e: &mut JNIEnv, delta: f64, pos: f64) -> Result<bool> {
        if self.mix.updates.as_ref().is_none_or(|u| u.local) {
            return Ok(false);
        }
        let ahead = (self.mix.buffered * self.app.observed_duration() - pos).max(0.);
        match self.mix.watch.poll(Instant::now(), delta > 0., ahead) {
            music::stream::State::Timeout => {
                if let Some(u) = &self.mix.updates {
                    e.set_field(&u.state, "failed", "I", I(1))?;
                }
                self.sample_buffer(e)?;
                return Ok(true);
            }
            music::stream::State::Buffering => {
                self.discard_next(e);
                return Ok(true);
            }
            _ => (),
        }
        Ok(false)
    }

    pub(super) fn sample_buffer(&mut self, e: &mut JNIEnv) -> Result<()> {
        let Some(u) = &self.mix.updates else {
            return Ok(());
        };
        if e.get_field(&u.state, "failed", "I")?.i()? != 0 {
            let skip = u.next_route;
            if let Some(id) = self.app.db.queue.current().map(str::to_owned) {
                self.app.autoplay = self.app.playing;
                self.app.playing = false;
                self.app.loading = true;
                self.stop(e);
                self.dirty = true;
                self.app.gen = self.app.gen.wrapping_add(1);
                if let Err(err) = self.request_audio(e, Ticket::Current(self.app.gen), id, skip) {
                    self.app.loading = false;
                    return Err(err);
                }
            }
            return Ok(());
        }
        let fraction = if u.local {
            1.
        } else {
            transition::buffer_fraction(e.get_field(&u.state, "percent", "I")?.i()?)
        };
        let waiting = !u.local && e.get_field(&u.state, "waiting", "I")?.i()? != 0;
        // Buffer percentage belongs to the live timeline, not the static scene.
        self.dirty |= self.mix.waiting != waiting;
        self.mix.buffered = fraction;
        self.mix.waiting = waiting;
        Ok(())
    }

    pub(super) fn blend(&mut self, e: &mut JNIEnv) -> Result<()> {
        let Some(tail) = self.mix.tail.as_mut() else {
            return Ok(());
        };
        if tail.held.elapsed().as_secs() >= 20 {
            self.finish_tail(e);
            return Ok(());
        }
        let Some(new) = &self.player else {
            return Ok(());
        };
        if tail.blending.is_none()
            && (!self.app.playing
                || self.mix.waiting
                || !e.call_method(new, "isPlaying", "()Z", &[])?.z()?)
        {
            return Ok(());
        }
        let elapsed = tail
            .blending
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f64();
        let (old_gain, new_gain) = transition::gains(elapsed, tail.duration);
        self.mix.gain = new_gain;
        volume(e, new, self.mix.volume * new_gain)?;
        volume(e, &tail.player, tail.volume * old_gain)?;
        if new_gain >= 1. {
            self.finish_tail(e);
        }
        Ok(())
    }

    // Keep at most one prepared successor. Revalidate it against live queue edits,
    // manual requests, repeat mode and quality before allowing Android to start it.
    pub(super) fn check_successor(&mut self, e: &mut JNIEnv, pos: f64, delta: f64) -> Result<()> {
        let duration = self.app.observed_duration();
        let remain = duration - pos;
        let Some(p) = &self.player else { return Ok(()) };
        let finished = if let Some(u) = &self.mix.updates {
            e.get_field(&u.state, "finished", "I")?.i()? != 0
        } else {
            false
        };
        let near_end = duration > 0. && remain <= 0.6;
        let near_reported = self.app.duration > 0. && (pos - self.app.duration).abs() <= 0.6;
        let ended = finished
            || ((near_end || near_reported)
                && !self.mix.waiting
                && !e.call_method(p, "isPlaying", "()Z", &[])?.z()?);
        if ended {
            // Recover an interrupted stream before the ordinary completion
            // logic can advance the queue. A new source seeks to this position.
            if let Some(u) = self.mix.updates.as_ref().filter(|u| !u.local) {
                // Some MediaPlayer implementations reset the position to
                // zero on completion. Resume from the last playback tick.
                let at = if finished && pos == 0. {
                    (-delta).max(0.)
                } else {
                    pos
                };
                if timeline::fragment(at, duration) {
                    self.app.db.queue.position = at;
                    e.set_field(&u.state, "failed", "I", I(1))?;
                    return self.sample_buffer(e);
                }
            }
        } else if self.watch_stream(e, delta, pos)? {
            return Ok(());
        }
        let settings = &self.app.db.settings;
        let fade = (settings.fade.min(10) as f64).min(duration * 0.5);
        let automatic = (settings.seamless || fade > 0.) && duration > 0. && remain <= fade + 8.;
        let seed = self.app.next_seed;
        let id = transition::target(&self.app.db.queue, seed, automatic)
            .filter(|_| self.app.clip.is_none());
        let ready = transition::ready_for_skip(
            pos,
            duration,
            self.mix.buffered,
            self.mix.waiting,
            settings.buffer,
        );
        if self.mix.next.as_ref().is_some_and(|n| {
            Some(n.id.as_str()) != id
                || n.overlap != fade
                || n.route != self.route(&n.id)
                || n.linked && !automatic
        }) {
            self.discard_next(e);
        }
        if self.mix.next.is_none() && ready {
            if let Some(id) = transition::target(&self.app.db.queue, seed, automatic)
                .filter(|_| self.app.clip.is_none())
                .filter(|id| {
                    self.app.online
                        || music::offline::local(id)
                        || self.app.db.downloads.iter().any(|d| d == id)
                })
                .map(str::to_owned)
            {
                self.mix.serial = self.mix.serial.wrapping_add(1);
                let serial = self.mix.serial;
                self.mix.next = Some(Next {
                    serial,
                    failed: None,
                    route: self.route(&id),
                    id: id.clone(),
                    ready: None,
                    linked: false,
                    overlap: fade,
                });
                if let Err(err) = self.request_audio(e, Ticket::Next(serial), id, 0) {
                    self.discard_next(e);
                    return Err(err);
                }
            }
        }
        let Some(p) = &self.player else { return Ok(()) };
        if let Some(next) = self.mix.next.as_mut().filter(|_| automatic) {
            if let Some(audio) = &next.ready {
                if !ended && fade == 0. && !next.linked {
                    // Delegate the boundary to the audio service, independent of UI frame rate.
                    next.linked = e
                        .call_method(
                            p,
                            "setNextMediaPlayer",
                            "(Landroid/media/MediaPlayer;)V",
                            &[O(&audio.player)],
                        )
                        .is_ok();
                    clear(e);
                }
                if ended || (fade > 0. && remain <= fade && !self.mix.waiting) {
                    let next = self.mix.next.take().unwrap();
                    let audio = next.ready.unwrap();
                    if self.app.db.queue.advance(true, seed) {
                        self.hold_current(e, remain.max(0.).min(fade), !ended);
                        self.app.begin_track(true, true);
                        return self.activate(e, audio);
                    }
                    self.retire(e, audio.player);
                }
            }
        }
        if ended {
            // play_request will validate and adopt the destination, if ready.
            self.app.step(true);
            self.dirty = true;
        }
        Ok(())
    }

    pub(super) fn interrupt_transition(&mut self, e: &mut JNIEnv) {
        self.discard_next(e);
        self.finish_tail(e);
    }
    pub(super) fn clear_completion(&self, e: &mut JNIEnv) -> Result<()> {
        if let Some(u) = &self.mix.updates {
            e.set_field(&u.state, "finished", "I", I(0))?;
        }
        Ok(())
    }

    pub(super) fn reset_buffer_on_seek(&mut self, e: &mut JNIEnv) -> Result<()> {
        self.mix.watch.reset_wait();
        self.clear_completion(e)?;
        if let Some(u) = &self.mix.updates {
            if !u.local {
                e.set_field(&u.state, "percent", "I", I(0))?;
                self.mix.buffered = 0.;
            }
        }
        Ok(())
    }
}

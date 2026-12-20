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
    pub player: GlobalRef,
    pub updates: Updates,
}
struct Next {
    serial: u64,
    seed: usize,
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
    pub(super) watch: music::stream::Monitor,
    recovery: music::playback::Recovery,
    retry_generation: Option<u64>,
    current_cancel: Option<Arc<AtomicBool>>,
    preload_cancel: Option<Arc<AtomicBool>>,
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
        self.task(Work::Audio(
            ticket,
            id,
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
        if let Some(flag) = self.mix.current_cancel.take() {
            flag.store(true, Ordering::Relaxed)
        }
        self.room_depth = 0.;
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
        let duration = self.app.db.settings.fade.min(10) as f64;
        let keep = self.app.autoplay
            && self.app.clip.is_none()
            && (self.app.db.settings.seamless || duration > 0.);
        // A skip near the end can reuse the same decoder as an automatic switch.
        // Unlink first so Android cannot start it while we take ownership.
        let prepared = if keep
            && self.app.db.queue.position == 0.
            && self
                .mix
                .next
                .as_ref()
                .is_some_and(|n| n.id == id && n.route == self.route(&id))
        {
            self.mix.next.as_mut().and_then(|n| n.ready.take())
        } else {
            None
        };
        self.discard_next(e);
        self.hold_current(e, duration, keep);
        if let Some(audio) = prepared {
            self.app.loading = false;
            return self.activate(e, audio);
        }
        if let Err(err) = self.request_audio(e, Ticket::Current(g), id, 0) {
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
                    && matches!(status, 0 | 408 | 500 | 502 | 503 | 504)
                    && self.mix.recovery.schedule(now())
                {
                    self.stop(e);
                    self.mix.retry_generation = Some(g);
                    return Ok(());
                }
                self.mix.retry_generation = None;
                self.app.loading = false;
                if let Some(audio) = audio {
                    self.activate(e, audio)?;
                } else {
                    self.stop(e);
                    self.app.playing = false;
                    self.app.live.changed();
                    self.app.db.session.last_stream_failure = Some(failure.summary());
                    self.app.notice = match status {
                        409 => "Проверь доступ устройства в профиле".into(),
                        202 => "Аудио ещё готовится. Повтори через несколько секунд".into(),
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
                self.mix.next.as_mut().unwrap().ready = audio;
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

    pub(super) fn watch_stream(&mut self, e: &mut JNIEnv, delta: f64, pos: f64) -> Result<bool> {
        if self.mix.updates.as_ref().is_none_or(|u| u.local) {
            return Ok(false);
        }
        let ahead = (self.mix.buffered * self.app.duration - pos).max(0.);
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
    pub(super) fn check_successor(&mut self, e: &mut JNIEnv, pos: f64) -> Result<()> {
        let duration = self.app.duration;
        let remain = duration - pos;
        let settings = &self.app.db.settings;
        let fade = (settings.fade.min(10) as f64).min(duration * 0.5);
        let prepare = (settings.seamless || fade > 0.)
            && self.app.clip.is_none()
            && duration > 0.
            && remain <= fade + 8.;
        if prepare {
            let seed = self
                .mix
                .next
                .as_ref()
                .map_or_else(crate::random, |n| n.seed);
            let id = transition::upcoming(&self.app.db.queue, seed);
            // Let the active track fill its buffer first. Some Android sources
            // never report a percentage, so allow those unless actively stalled.
            let ready = !self.mix.waiting
                && (self.mix.buffered <= 0.
                    || music::stream::can_prepare(
                        self.mix.buffered * duration - pos,
                        remain,
                        settings.buffer,
                    ));
            let ready =
                ready || id.is_some_and(|s| self.app.db.downloads.iter().any(|key| key == s));
            if self.mix.next.as_ref().is_some_and(|n| {
                Some(n.id.as_str()) != id || n.overlap != fade || self.route(&n.id) != n.route
            }) {
                self.discard_next(e);
            }
            if self.mix.next.is_none() && ready {
                if let Some(id) = transition::upcoming(&self.app.db.queue, seed).map(str::to_owned)
                {
                    self.mix.serial = self.mix.serial.wrapping_add(1);
                    let serial = self.mix.serial;
                    self.mix.next = Some(Next {
                        serial,
                        seed,
                        route: self.route(&id),
                        id: id.clone(),
                        ready: None,
                        linked: false,
                        overlap: fade,
                    });
                    self.request_audio(e, Ticket::Next(serial), id, 0)?;
                }
            }
        } else {
            self.discard_next(e);
        }

        let Some(p) = &self.player else { return Ok(()) };
        let ended = if let Some(u) = &self.mix.updates {
            e.get_field(&u.state, "finished", "I")?.i()? != 0
        } else {
            false
        } || (duration > 0.
            && remain <= 0.6
            && !self.mix.waiting
            && !e.call_method(p, "isPlaying", "()Z", &[])?.z()?);
        if let Some(next) = &mut self.mix.next {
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
                    if self.app.db.queue.advance(true, next.seed) {
                        self.hold_current(e, remain.max(0.).min(fade), !ended);
                        self.app.begin_track(true, true);
                        return self.activate(e, audio);
                    }
                    self.retire(e, audio.player);
                }
            }
        }
        if ended {
            self.discard_next(e);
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

mod bluetooth;
mod engine;
mod personal;
mod streaming;
pub(crate) mod torch;
mod transition;
use super::*;
use crate::offline::local;
pub(super) use transition::blend;

use objc2_core_media::CMTime;
#[link(name = "AVFoundation", kind = "framework")]
extern "C" {}
#[link(name = "AVFAudio", kind = "framework")]
extern "C" {
    static AVAudioSessionInterruptionNotification: *const NSString;
    static AVAudioSessionInterruptionTypeKey: *const NSString;
    static AVAudioSessionInterruptionOptionKey: *const NSString;
    static AVAudioSessionRouteChangeNotification: *const NSString;
    static AVAudioSessionRouteChangeReasonKey: *const NSString;
    static AVAudioSessionCategoryPlayback: *const NSString;
    static AVURLAssetHTTPCookiesKey: *const NSString;
    fn arc4random() -> u32;
    fn arc4random_uniform(bound: u32) -> u32;
}
#[derive(Default)]
pub(super) struct Player {
    tail: Option<transition::Tail>,
    bluetooth: Option<crate::output::BluetoothWatch>,
    analysis: Option<Receiver<f64>>,
    gain: Option<f64>,
    rms: Option<f64>,
    av: Option<Owned>,
    engine: Option<engine::Engine>,
    room_probe: Option<(f64, crate::dsp::RoomMix)>,
    room_unavailable: bool,
    lamp: u64,
    pub(super) room_preview: Option<crate::dsp::RoomMix>,
    active: Option<crate::personal::ActiveClip>,
    pub(super) pending: Option<String>,
    temporary: Option<crate::offline::Staging>,
    pub(super) seed: usize,
    warm_start: bool,
    pub playing: bool,
    pub(super) interrupted: bool,
    recovery: Recovery,
    stream: streaming::Transport,
    pub(super) duration: f64,
    listened: f64,
    submitted: f64,
    pub(super) session: String,
}
impl Player {
    pub(super) unsafe fn time(&self) -> Option<f64> {
        if let Some(e) = &self.engine {
            return Some(e.position());
        }
        if self.stream.retrying {
            return None;
        }
        if let Some(target) = self.stream.resume_at {
            return Some(target);
        }
        let av = self.av.as_deref()?;
        let t: CMTime = msg_send![av, currentTime];
        let time = t.seconds();
        (time.is_finite() && time >= 0.).then_some(time)
    }
    pub unsafe fn stop(&mut self) {
        torch::set(0);
        if let Some(av) = self.av.take() {
            let _: () = msg_send![&*av, pause];
        }
        *self = Self::default()
    }
}
impl App {
    fn profile(&self) -> crate::dsp::SoundProfile {
        let mut p = crate::preferences::combined(
            self.db
                .queue
                .current()
                .and_then(|id| self.db.sound.get(id))
                .copied()
                .filter(|s| s.enabled)
                .unwrap_or_default(),
            &self.db.settings,
        );
        if let Some(room) = self.player.room_preview {
            p.room_kind = room.kind;
            p.acoustic_mix = Some(room.depth);
            p.enabled |= room.depth > 0.;
        }
        p.volume *= self.player.gain.unwrap_or(1.);
        p
    }
    unsafe fn apply_sound(&mut self) {
        if self.player.engine.is_some() {
            return;
        }
        let s = self.profile();
        if let Some(av) = self.player.av.as_deref() {
            let _: () =
                msg_send![av,setVolume:if self.player.tail.is_some(){0f32}else{s.volume as f32}];
            if self.player.playing {
                if std::mem::take(&mut self.player.warm_start) {
                    let _: () = msg_send![av,playImmediatelyAtRate:s.speed as f32];
                } else {
                    let _: () = msg_send![av,setRate:s.speed as f32];
                }
            }
        }
    }
    pub(super) unsafe fn shuffle_all(&mut self) {
        self.play_collection(self.db.session.browse.shown.clone(), true)
    }
    pub(super) unsafe fn play_collection(&mut self, mut ids: Vec<String>, shuffle: bool) {
        if ids.is_empty() {
            return;
        }
        if shuffle {
            for i in (1..ids.len()).rev() {
                ids.swap(i, arc4random_uniform((i + 1) as u32) as usize)
            }
        }
        self.report(true);
        let source = self.page.playback_source(&self.db).to_owned();
        self.db
            .queue
            .start_from(&ids, 0, self.page == Page::Wave, &source);
        self.db.queue.shuffle = false;
        self.db.queue.smart_shuffle = false;
        self.start()
    }
    pub(super) unsafe fn stop_audio(&mut self) {
        if self.player.playing {
            self.live.changed()
        }
        self.player.stop();
        self.db.session.transport = None;
        self.db.session.clip_label = None;
        self.db.session.audio_status = None;
    }
    pub(super) unsafe fn start(&mut self) {
        self.start_at(None, true)
    }
    pub(super) unsafe fn start_at(
        &mut self,
        active: Option<crate::personal::ActiveClip>,
        playing: bool,
    ) {
        self.refill.waiting = false;
        self.db.session.browse.rhythm = None;
        self.autoplay_wave = false;
        let tail = if playing && active.is_none() {
            self.take_tail()
        } else {
            None
        };
        let next = self.player.stream.next.take();
        self.stop_audio();
        self.player.stream.next = next;
        self.player.tail = tail;
        self.set_clip(active);
        self.player.session = uuid();
        self.player.seed = arc4random() as usize;
        if let Some(id) = self.db.queue.current() {
            self.db.history.retain(|v| v != id);
            self.db.history.insert(0, id.into());

            if self.connected && !local(id) && !self.db.lyrics.contains_key(id) {
                self.get(Job::Lyrics(id.into()))
            }
        }
        self.load_audio(playing);
        if self.player.playing {
            self.live.play()
        }
        self.schedule_blend();
        if self.player.av.is_none() {
            self.set_clip(None)
        }
    }
    unsafe fn load_audio(&mut self, playing: bool) {
        let Some(id) = self.db.queue.current() else {
            return;
        };
        let file = audio(&self.dir, id);
        let id = id.to_owned();
        self.player.stream.retrying = false;
        self.player.warm_start = false;
        self.player.stream.resume_at = None;
        let av: Owned = if file.is_file() && !self.db.damaged.contains(&id) {
            self.analyze_local(file.clone());
            self.db.session.transport = Some("На устройстве".into());
            self.open_local(&file)
        } else {
            if local(&id) {
                self.db.mark_damaged(&id);
                self.notice = "Добавь файл повторно в разделе «Офлайн»".into();
                self.dirty = true;
                return;
            }
            if !self.connected {
                self.stop_audio();
                self.notice = "Трек не скачан. Проверьте подключение".into();
                return;
            }
            let Some(av) = self.open_stream(&id) else {
                self.stop_audio();
                return;
            };
            av
        };
        let active = self.start_session();
        if playing && !active {
            self.notice = "Не удалось включить аудиовыход. Нажми ▶ для повтора".into();
        }
        self.player.room_unavailable = false;
        self.player.room_probe = None;
        self.player.av = Some(av);
        self.player.playing = playing && active;
        self.activate();
        self.dirty = true;
    }
    pub(super) fn sync_lamp(&self) {
        torch::set(if self.player.playing && !self.player.stream.retrying { self.player.lamp } else { 0 });
    }
    pub(super) unsafe fn toggle(&mut self) {
        torch::set(0);
        if self.refill.waiting {
            self.refill.waiting = false;
            self.stop_audio();
            self.live.changed();
            return;
        }
        let was_bluetooth = self.player.bluetooth.is_some();
        if !self.player.playing && self.player.av.is_some() && !self.start_session() {
            self.notice = "Не удалось включить аудиовыход. Нажми ▶ для повтора".into();
            return;
        }
        if self.player.playing {
            self.checkpoint_listen(false);
            self.live.changed()
        } else if self.player.av.is_some() || self.player.stream.retrying {
            self.live.play()
        }
        self.player.tail = None;
        self.player.interrupted = false;
        self.player.reset_wait();
        self.player.stream.next = None;
        if self.player.stream.retrying {
            self.player.playing = !self.player.playing;
            if self.player.playing {
                self.player.recovery = Recovery::default();
                self.load_audio(true)
            }
            return;
        }
        if !self.player.playing && self.player.av.is_some() && was_bluetooth != self.player.bluetooth.is_some() {
            self.player.playing = true;
            self.activate();
            return;
        }
        if let Some(engine) = &mut self.player.engine {
            self.player.playing ^= true;
            if !self.player.playing {
                engine.pause()
            } else if !engine.play() {
                self.fallback();
                self.reposition(self.db.queue.position)
            }
        } else if let Some(av) = self.player.av.as_deref() {
            self.player.playing ^= true;
            if !self.player.playing {
                let _: () = msg_send![av, pause];
            } else {
                self.apply_sound()
            }
        } else {
            self.start()
        }
        self.sync_lamp();
    }
    pub(super) fn duration(&self) -> f64 {
        if self.player.duration > 0. {
            self.player.duration
        } else {
            self.db
                .queue
                .current()
                .and_then(|id| self.db.tracks.get(id))
                .and_then(|t| t.duration)
                .unwrap_or_default()
                .max(0.)
        }
    }
    pub(super) unsafe fn seek(&mut self, delta: f64) {
        let duration = self.duration();
        let mut position = (self.db.queue.position + delta).max(0.);
        if duration > 0. {
            position = position.min(duration)
        }
        if self
            .player
            .active
            .as_ref()
            .is_some_and(|a| !a.contains(position))
        {
            self.set_clip(None);
            self.pending_draw = true;
        }
        self.reposition(position);
    }
    pub(super) fn checkpoint_listen(&mut self, skipped: bool) {
        let total = self.player.listened;
        if total <= 0. || (!skipped && total <= self.player.submitted) {
            return;
        }
        if let Some(id) = self.db.queue.current() {
            self.db
                .browse
                .record_play(id, &self.player.session, now(), total, skipped);
            self.player.submitted = total;
            self.checkpoint_dirty = true;
        }
    }

    pub(super) unsafe fn sync_listening(&mut self) {
        if self.connected
            && !self.account.is_empty()
            && !self.db.session.access.limited
            && !self.csrf.is_empty()
        {
            if let Some(body) = self.db.browse.next_report(now()) {
                self.send(Job::Report, body);
            }
        }
    }

    pub(super) unsafe fn report(&mut self, skipped: bool) {
        self.checkpoint_listen(skipped);
        self.sync_listening();
        let seconds = std::mem::take(&mut self.player.listened);
        self.player.submitted = 0.;
        if seconds > 0. {
            if let Some(track) = self
                .db
                .queue
                .current()
                .and_then(|id| self.db.tracks.get(id))
            {
                self.db
                    .profile
                    .learn(track, seconds, skipped, self.db.queue.wave, now());
            }
        }
    }
    pub(super) unsafe fn next(&mut self, automatic: bool) {
        self.report(!automatic);
        if self.db.queue.advance(automatic, self.player.seed) {
            self.start()
        } else if self.db.queue.wave
            && self.connected
            && self.db.queue.current().is_some()
            && self.db.session.services.room.is_empty()
        {
            self.stop_audio();
            self.refill.wait(&self.db);
            self.player.playing = true;
            self.pending_draw = true;
        } else {
            self.stop_audio();
            self.db.queue.position = 0.;
            self.dirty = true;
        }
    }
    pub(super) unsafe fn update_player(&mut self) -> bool {
        if torch::unavailable() {
            self.notice = "Фонарик недоступен на этом устройстве или занят".into();
            self.pending_draw = true;
        }
        if self.player.room_preview.is_some()
            && !matches!(&self.page,crate::ui::Page::Sound(id) if self.db.queue.current()==Some(id))
        {
            self.player.room_preview = None;
            self.configure_sound();
        }
        self.update_blend();
        self.poll_level();
        if self.finish_segment() {
            return self.pending_draw;
        }
        if self.player.stream.retrying {
            if self.player.playing && self.player.recovery.ready(now()) {
                self.load_audio(true);
                return true;
            }
            return false;
        }
        if let Some(e) = &self.player.engine {
            if self.player.playing && !e.running() {
                self.fallback();
                self.reposition(self.db.queue.position);
                return true;
            }
            let (time, duration, ended) = (e.position(), e.duration(), e.ended());
            if self.player.playing && !ended {
                self.prepare_next(f64::INFINITY)
            }
            return self.observe(time, duration, ended);
        }
        let Some(av) = self.player.av.as_deref() else {
            return false;
        };
        let item: Obj = msg_send![av, currentItem];
        if item.is_null() {
            return false;
        }
        let status: isize = msg_send![item, status];
        let av_status: isize = msg_send![av, status];
        let network = self.player.stream.route.is_some();
        if self.player.playing && (status == 2 || av_status == 2) {
            if network {
                let ptr = av as *const AnyObject as Obj;
                self.failed_item(item, ptr);
            } else if let Some(id) = self.db.queue.current().map(str::to_owned) {
                self.db.mark_damaged(&id);
                self.dirty = true;
                if !local(&id) && self.connected {
                    self.load_audio(true)
                } else {
                    self.stop_audio();
                    self.notice = "Файл недоступен. Открой раздел «Офлайн»".into();
                }
            }
            return true;
        }
        if status != 1 {
            return network && self.player.playing && self.poll_stream(item, false);
        }
        let time: CMTime = msg_send![av, currentTime];
        let duration: CMTime = msg_send![item, duration];
        let (t, d) = (time.seconds(), duration.seconds());
        let rate: f32 = msg_send![av, rate];
        if self.probe_room(item, t) {
            return true;
        }
        let ended = rate == 0. && d.is_finite() && d > 0. && t >= d - 0.1;
        if self.player.playing && !ended && self.player.bluetooth.is_some() {
            let advancing = t.is_finite() && t > self.db.queue.position + 0.01;
            let playable = !network || (!advancing && (
                self.sample_buffer(item) >= 0.25
                || msg_send![item, isPlaybackLikelyToKeepUp]
                || msg_send![item, isPlaybackBufferFull]
            ));
            if self.recover_output(item, advancing, playable) {
                return true;
            }
        }
        if network {
            if !self.player.playing {
                self.sample_buffer(item);
            }
            // A replacement item can report zero before its initial seek
            // completes. Keep the saved playhead until the seek takes effect.
            if let Some(target) = self.player.stream.resume_at {
                if !crate::stream::reached(t, target, d) {
                    return self.player.playing && self.poll_stream(item, false);
                }
                self.player.stream.resume_at = None;
            }
            if self.player.playing && !ended {
                let advancing = t.is_finite() && t > self.db.queue.position + 0.01;
                if self.poll_stream(item, advancing) {
                    return true;
                }
            }
        } else if self.player.playing && !ended {
            self.prepare_next(f64::INFINITY);
        }
        self.observe(t, d, ended)
    }
    unsafe fn observe(&mut self, t: f64, d: f64, ended: bool) -> bool {
        if !t.is_finite() || t < 0. {
            return false;
        }
        let delta = t - self.db.queue.position;
        if self.player.playing && delta > 0. && delta < 2. {
            self.player.listened += delta;
            let interval = if self.player.submitted == 0. { 5. } else { 20. };
            if self.player.listened - self.player.submitted >= interval {
                self.checkpoint_listen(false);
            }
            if let Some(id) = self.db.queue.current() {
                self.db
                    .browse
                    .listen(id, &self.player.session, now(), self.player.listened);
                if self.player.listened <= delta
                    || (self.player.listened / 60.).floor()
                        != ((self.player.listened - delta) / 60.).floor()
                {
                    self.dirty = true
                }
            }
        }
        self.db.queue.position = t;

        if d.is_finite() && d > 0. {
            self.player.duration = d;
        }
        self.progress();
        if self.player.playing && ended && self.player.active.is_none() {
            self.next(true);
            return true;
        }
        false
    }
}

#[link(name = "MediaPlayer", kind = "framework")]
extern "C" {
    static MPMediaItemPropertyArtwork: *const NSString;
    static MPMediaItemPropertyAlbumTitle: *const NSString;
    static MPNowPlayingInfoPropertyPlaybackQueueCount: *const NSString;
    static MPNowPlayingInfoPropertyPlaybackQueueIndex: *const NSString;
    static MPMediaItemPropertyTitle: *const NSString;
    static MPMediaItemPropertyArtist: *const NSString;
    static MPMediaItemPropertyPlaybackDuration: *const NSString;
    static MPNowPlayingInfoPropertyElapsedPlaybackTime: *const NSString;
    static MPNowPlayingInfoPropertyPlaybackRate: *const NSString;
}
pub(super) unsafe fn current_output() -> crate::live::PlaybackDevice {
    let hardware: Obj = msg_send![class!(UIDevice), currentDevice];
    let mut name = string(msg_send![hardware, name]);
    if name.trim().is_empty() {
        name = string(msg_send![hardware, model]);
    }
    let session: Obj = msg_send![class!(AVAudioSession), sharedInstance];
    let route: Obj = msg_send![session, currentRoute];
    let outputs: Obj = msg_send![route, outputs];
    let port: Obj = msg_send![outputs, firstObject];
    let output = if port.is_null()
        || matches!(
            string(msg_send![port, portType]).as_str(),
            "Speaker" | "Receiver"
        ) {
        String::new()
    } else {
        string(msg_send![port, portName])
    };
    crate::live::PlaybackDevice::new(&name, &output)
}
pub(super) enum Command {
    Play,
    Pause,
    Toggle,
    Previous,
    Next,
    Position(f64),
    Interrupted,
    EndInterruption(bool),
    RouteChanged(usize),
}
pub(super) unsafe fn controls() -> Receiver<Command> {
    let (tx, rx) = channel();
    // Notification callbacks can arrive off the main thread. They only enqueue
    // owned events; AVPlayer and the view hierarchy stay on the main thread.
    let notifications: Obj = msg_send![class!(NSNotificationCenter), defaultCenter];
    let session: Obj = msg_send![class!(AVAudioSession), sharedInstance];
    for (name, route) in [
        (AVAudioSessionRouteChangeNotification, true),
        (AVAudioSessionInterruptionNotification, false),
    ] {
        let sender = tx.clone();
        let observer = block2::RcBlock::new(move |note: Obj| {
            let info: Obj = msg_send![note, userInfo];
            let number = |key: *const NSString| -> usize {
                let value: Obj = msg_send![info,objectForKey:key];
                if value.is_null() {
                    0
                } else {
                    msg_send![value, unsignedIntegerValue]
                }
            };
            let event = if route {
                Command::RouteChanged(number(AVAudioSessionRouteChangeReasonKey))
            } else if number(AVAudioSessionInterruptionTypeKey) == 1 {
                Command::Interrupted
            } else {
                Command::EndInterruption(number(AVAudioSessionInterruptionOptionKey) & 1 != 0)
            };
            let _ = sender.send(event);
        });
        let _: Obj = msg_send![notifications,addObserverForName:name,object:session,queue:null_mut::<AnyObject>(),usingBlock:&*observer];
    }
    let center: Obj = msg_send![class!(MPRemoteCommandCenter), sharedCommandCenter];
    let commands: [Obj; 6] = [
        msg_send![center, playCommand],
        msg_send![center, pauseCommand],
        msg_send![center, togglePlayPauseCommand],
        msg_send![center, previousTrackCommand],
        msg_send![center, nextTrackCommand],
        msg_send![center, changePlaybackPositionCommand],
    ];
    for (i, c) in commands.into_iter().enumerate() {
        let tx = tx.clone();
        let handler = block2::RcBlock::new(move |event: Obj| -> isize {
            let action = match i {
                0 => Command::Play,
                1 => Command::Pause,
                2 => Command::Toggle,
                3 => Command::Previous,
                4 => Command::Next,
                _ => Command::Position(msg_send![event, positionTime]),
            };
            if tx.send(action).is_ok() {
                0
            } else {
                200
            }
        });
        let _: Obj = msg_send![c,addTargetWithHandler:&*handler];
    }
    rx
}
impl App {
    pub(super) unsafe fn refresh_output(&mut self) -> bool {
        let output = current_output();
        if self.output == output {
            return false;
        }
        self.output = output;
        if self.player.playing {
            self.live.output_changed();
        }
        self.page.is_player()
    }
    pub(super) unsafe fn run_commands(&mut self) -> bool {
        let mut changed = false;
        while let Ok(command) = self.commands.try_recv() {
            match command {
                Command::Interrupted => {
                    if self.player.playing {
                        self.toggle();
                        self.player.interrupted = true;
                    }
                }
                Command::EndInterruption(allowed) => {
                    let resume = std::mem::take(&mut self.player.interrupted);
                    if resume && allowed && !self.player.playing {
                        self.toggle()
                    }
                }
                Command::RouteChanged(reason) => {
                    self.refresh_output();
                    self.output_changed(reason);
                }
                Command::Play if self.player.playing => continue,
                Command::Pause if !self.player.playing => {
                    self.player.interrupted = false;
                    continue;
                }
                Command::Play | Command::Pause | Command::Toggle => self.toggle(),
                Command::Previous => self.act(view::Action::Prev),
                Command::Next => self.next(false),
                Command::Position(t) if t.is_finite() => self.seek(t - self.db.queue.position),
                _ => continue,
            }
            changed = true;
        }
        changed
    }
    pub(super) unsafe fn now_playing(&mut self) {
        let center: Obj = msg_send![class!(MPNowPlayingInfoCenter), defaultCenter];
        let Some(t) = self
            .db
            .queue
            .current()
            .and_then(|id| self.db.tracks.get(id))
            .filter(|_| self.player.av.is_some())
        else {
            let _: () = msg_send![center,setNowPlayingInfo:null_mut::<AnyObject>()];
            return;
        };
        let dict: Obj = msg_send![class!(NSMutableDictionary), dictionary];
        let _: () = msg_send![dict,setObject:&*ns(&t.title),forKey:MPMediaItemPropertyTitle];
        let _: () = msg_send![dict,setObject:&*ns(&t.artist),forKey:MPMediaItemPropertyArtist];
        if let Some(album) = t.album.as_deref().filter(|a| !a.trim().is_empty()) {
            let _: () = msg_send![dict,setObject:&*ns(album),forKey:MPMediaItemPropertyAlbumTitle];
        }
        if let Some(art) = self.art.now_playing_cover(&self.dir, &t.id) {
            let _: () = msg_send![dict,setObject:&**art,forKey:MPMediaItemPropertyArtwork];
        }
        if !cover(&self.dir, &t.id).is_file() {
            self.request_cover(t.id.clone());
        }
        for (key, n) in [
            (
                MPNowPlayingInfoPropertyPlaybackQueueCount,
                self.db.queue.ids.len(),
            ),
            (
                MPNowPlayingInfoPropertyPlaybackQueueIndex,
                self.db.queue.index,
            ),
        ] {
            let number: Obj = msg_send![class!(NSNumber),numberWithUnsignedInteger:n];
            let _: () = msg_send![dict,setObject:number,forKey:key];
        }
        for (key, n) in [
            (MPMediaItemPropertyPlaybackDuration, self.duration()),
            (
                MPNowPlayingInfoPropertyElapsedPlaybackTime,
                self.db.queue.position,
            ),
            (
                MPNowPlayingInfoPropertyPlaybackRate,
                if self.player.playing && self.player.playback_note().is_empty() {
                    self.profile().speed
                } else {
                    0.
                },
            ),
        ] {
            let value: Obj = msg_send![class!(NSNumber),numberWithDouble:n];
            let _: () = msg_send![dict,setObject:value,forKey:key];
        }
        let _: () = msg_send![center,setNowPlayingInfo:dict];
    }
}

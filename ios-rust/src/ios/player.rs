mod engine;
mod personal;
use super::*;
use crate::offline::local;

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
    av: Option<Owned>,
    engine: Option<engine::Engine>,
    active: Option<crate::personal::ActiveClip>,
    pub(super) pending: Option<String>,
    temporary: Option<crate::offline::Staging>,
    pub(super) seed: usize,
    pub playing: bool,
    pub(super) interrupted: bool,
    recovery: Recovery,
    quality_requested: bool,
    pub(super) duration: f64,
    listened: f64,
    session: String,
}
impl Player {
    pub(super) unsafe fn time(&self) -> Option<f64> {
        if let Some(e) = &self.engine {
            return Some(e.position());
        }
        let av = self.av.as_deref()?;
        let t: CMTime = msg_send![av, currentTime];
        let time = t.seconds();
        (time.is_finite() && time >= 0.).then_some(time)
    }
    pub unsafe fn stop(&mut self) {
        if let Some(av) = self.av.take() {
            let _: () = msg_send![&*av, pause];
        }
        *self = Self::default()
    }
}
impl App {
    fn profile(&self) -> crate::dsp::SoundProfile {
        self.db
            .queue
            .current()
            .and_then(|id| self.db.sound.get(id))
            .copied()
            .filter(|s| s.enabled)
            .unwrap_or_default()
            .safe()
    }
    unsafe fn apply_sound(&self) {
        if self.player.engine.is_some() {
            return;
        }
        let s = self.profile();
        if let Some(av) = self.player.av.as_deref() {
            let _: () = msg_send![av,setVolume:s.volume as f32];
            if self.player.playing {
                let _: () = msg_send![av,setRate:s.speed as f32];
            }
        }
    }
    pub(super) unsafe fn shuffle_all(&mut self) {
        let mut ids = self.db.session.browse.shown.clone();
        if ids.is_empty() {
            return;
        }
        for i in (1..ids.len()).rev() {
            ids.swap(i, arc4random_uniform((i + 1) as u32) as usize)
        }
        self.report(true);
        self.db.queue.start(&ids, 0, false);
        self.db.queue.shuffle = false;
        self.db.queue.smart_shuffle = false;
        self.start();
        self.claim_live_playback()
    }
    pub(super) unsafe fn stop_audio(&mut self) {
        self.player.stop();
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
        if self.db.session.together.joined() && !self.db.session.together.applying {return;}
        self.db.session.browse.rhythm = None;
        self.autoplay_wave = false;
        self.stop_audio();
        self.set_clip(active);
        self.player.session = uuid();
        self.player.seed = arc4random() as usize;
        if let Some(id) = self.db.queue.current() {
            self.db.history.retain(|v| v != id);
            self.db.history.insert(0, id.into());
            self.db.history.truncate(200);
            if self.connected && !local(id) && !self.db.lyrics.contains_key(id) {
                self.get(Job::Lyrics(id.into()))
            }
        }
        self.load_audio(playing);
        if self.player.av.is_none() {
            self.set_clip(None)
        }
    }
    unsafe fn load_audio(&mut self, playing: bool) {
        let Some(id) = self.db.queue.current() else {
            return;
        };
        let file = audio(&self.dir, id);
        let item: Obj = if file.is_file() && !self.db.damaged.iter().any(|v| v == id) {
            let url: Obj = msg_send![class!(NSURL),fileURLWithPath:&*ns(&file.to_string_lossy())];
            msg_send![class!(AVPlayerItem),playerItemWithURL:url]
        } else {
            if local(id) {
                let missing = id.to_owned();
                self.db.mark_damaged(&missing);
                self.notice = "Добавь файл повторно в разделе «Офлайн»".into();
                self.dirty = true;
                return;
            }
            if !self.connected {
                self.notice = "Трек не скачан. Проверьте подключение".into();
                return;
            }
            let requested = self.db.settings.quality;
            let source = self
                .db
                .tracks
                .get(id)
                .and_then(|t| t.source.as_deref())
                .unwrap_or_default();
            let path = if self.db.session.quality_available
                && !self.player.quality_requested
                && requested > 0
                && source.to_lowercase().contains("soundcloud")
            {
                self.player.quality_requested = true;
                format!(
                    "{ORIGIN}/api/audio-quality/stream/{}?quality={}&format=hls",
                    encode(id),
                    if requested == 1 { "economy" } else { "high" }
                )
            } else {
                format!("{ORIGIN}/api/stream/{}?cache=1&format=file", encode(id))
            };
            let url: Obj = msg_send![class!(NSURL),URLWithString:&*ns(&path)];
            let jar: Obj = msg_send![class!(NSHTTPCookieStorage), sharedHTTPCookieStorage];
            let cookies: Obj = msg_send![jar,cookiesForURL:url];
            let options: Obj = msg_send![class!(NSMutableDictionary), dictionary];
            if !cookies.is_null() {
                let _: () = msg_send![options,setObject:cookies,forKey:AVURLAssetHTTPCookiesKey];
            }
            let asset: Obj = msg_send![class!(AVURLAsset),URLAssetWithURL:url,options:options];
            msg_send![class!(AVPlayerItem),playerItemWithAsset:asset]
        };
        let _: () =
            msg_send![item,setPreferredForwardBufferDuration:self.db.settings.buffer as f64];
        let session: Obj = msg_send![class!(AVAudioSession), sharedInstance];
        let _: bool =
            msg_send![session,setCategory:AVAudioSessionCategoryPlayback,error:null_mut::<Obj>()];
        let _: bool = msg_send![session,setActive:true,error:null_mut::<Obj>()];
        let av: Owned = msg_send![class!(AVPlayer),playerWithPlayerItem:item];
        self.player.av = Some(av);
        self.player.playing = playing;
        self.activate();
        self.dirty = true;
    }
    pub(super) unsafe fn toggle(&mut self) {
        if self.db.session.together.joined() && !self.db.session.together.applying {
            let playing=self.db.session.together.room.as_ref().is_some_and(|r|r.playing);
            self.together_command(if playing{crate::together::Command::Pause}else{crate::together::Command::Play});
            return;
        }
        if self.db.session.live.shadow && self.connected && !self.player.playing {
            self.request_live_handoff();
            return;
        }
        self.db.session.live.shadow = false;
        self.player.interrupted = false;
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
        if self.db.session.together.joined() && !self.db.session.together.applying {self.together_command(crate::together::Command::Seek(self.db.queue.position+delta));return;}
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
    pub(super) unsafe fn report(&mut self, skipped: bool) {
        let seconds = std::mem::take(&mut self.player.listened);
        if let Some(id) = self.db.queue.current() {
            self.db
                .browse
                .listen(id, &self.player.session, now(), seconds);
            self.dirty = true
        }
        if seconds <= 0. {
            return;
        }
        if let Some(track) = self
            .db
            .queue
            .current()
            .and_then(|id| self.db.tracks.get(id))
        {
            self.db
                .profile
                .learn(track, seconds, skipped, self.db.queue.wave, now());
            if self.connected && !local(&track.id) {
                self.send(Job::Report,json!({"track_id":track.id,"session_id":self.player.session,"seconds":seconds,"skipped":skipped}))
            }
        }
    }
    pub(super) unsafe fn next(&mut self, automatic: bool) {
        if self.db.session.together.joined() && !self.db.session.together.applying {
            if automatic {self.report(false);self.stop_audio();self.db.session.together.at_end=true;}
            else {self.together_command(crate::together::Command::Next);}
            return;
        }
        self.report(!automatic);
        if self.db.queue.advance(automatic, self.player.seed) {
            self.start()
        } else {
            self.stop_audio();
            self.db.queue.position = 0.;
            self.dirty = true;
        }
    }
    pub(super) unsafe fn update_player(&mut self) -> bool {
        if self.finish_segment() {
            return self.pending_draw;
        }
        if let Some(e) = &self.player.engine {
            if self.player.playing && !e.running() {
                self.fallback();
                self.reposition(self.db.queue.position);
                return true;
            }
            return self.observe(e.position(), e.duration(), e.ended());
        }
        let Some(av) = self.player.av.as_deref() else {
            return false;
        };
        let item: Obj = msg_send![av, currentItem];
        if item.is_null() {
            return false;
        }
        let status: isize = msg_send![item, status];
        if self.player.playing && status == 2 {
            if let Some(id) = self
                .db
                .queue
                .current()
                .filter(|id| self.db.downloads.iter().any(|v| v == id))
                .map(str::to_owned)
            {
                self.db.mark_damaged(&id);
                self.stop_audio();
                self.dirty = true;
                if !local(&id) && self.connected {
                    self.start()
                }
                self.notice = "Файл недоступен. Открой раздел «Офлайн»".into();
                return true;
            }
            if !self.player.recovery.schedule(now()) {
                self.stop_audio();
                self.notice = "Воспроизведение недоступно".into();
                return true;
            }
            if self.player.recovery.ready(now()) {
                self.load_audio(true)
            }
            return false;
        }
        if status != 1 {
            return false;
        }
        let time: CMTime = msg_send![av, currentTime];
        let duration: CMTime = msg_send![item, duration];
        let (t, d) = (time.seconds(), duration.seconds());
        let rate: f32 = msg_send![av, rate];
        self.observe(t, d, rate == 0. && d.is_finite() && d > 0. && t >= d - 0.1)
    }
    unsafe fn observe(&mut self, t: f64, d: f64, ended: bool) -> bool {
        if !t.is_finite() || t < 0. {
            return false;
        }
        let delta = t - self.db.queue.position;
        if self.player.playing && delta > 0. && delta < 2. {
            self.player.listened += delta;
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
    static MPMediaItemPropertyTitle: *const NSString;
    static MPMediaItemPropertyArtist: *const NSString;
    static MPMediaItemPropertyPlaybackDuration: *const NSString;
    static MPNowPlayingInfoPropertyElapsedPlaybackTime: *const NSString;
    static MPNowPlayingInfoPropertyPlaybackRate: *const NSString;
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
    Unplugged,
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
                if number(AVAudioSessionRouteChangeReasonKey) != 2 {
                    return;
                }
                Command::Unplugged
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
                        let session: Obj = msg_send![class!(AVAudioSession), sharedInstance];
                        let active: bool =
                            msg_send![session,setActive:true,error:null_mut::<Obj>()];
                        if active {
                            self.toggle()
                        }
                    }
                }
                Command::Unplugged => {
                    self.player.interrupted = false;
                    if self.player.playing {
                        self.toggle()
                    }
                }
                Command::Play if self.player.playing => continue,
                Command::Pause if !self.player.playing => {
                    self.player.interrupted = false;
                    continue;
                }
                Command::Play | Command::Pause | Command::Toggle => {
                    self.toggle();
                    if self.player.playing { self.claim_live_playback(); }
                }
                Command::Previous => self.act(view::Action::Prev),
                Command::Next => { self.next(false); self.claim_live_playback(); }
                Command::Position(t) if t.is_finite() => self.seek(t - self.db.queue.position),
                _ => continue,
            }
            changed = true;
        }
        changed
    }
    pub(super) unsafe fn now_playing(&self) {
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
        for (key, n) in [
            (MPMediaItemPropertyPlaybackDuration, self.player.duration),
            (
                MPNowPlayingInfoPropertyElapsedPlaybackTime,
                self.db.queue.position,
            ),
            (
                MPNowPlayingInfoPropertyPlaybackRate,
                if self.player.playing {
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

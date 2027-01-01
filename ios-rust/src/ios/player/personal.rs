use super::*;
use crate::dsp::{RoomKind, RoomMix};
use crate::{offline::Staging, personal::ActiveClip};
extern "C" {
    fn nw_acoustic(
        item: *const std::ffi::c_void,
        mix: f32,
        concert: i32,
        spatial: i32,
        lamp: u64,
    ) -> i32;
}
// Audio-only AVPlayerItems normally opt in to multichannel only (0x4).
// Allow mono/stereo (0x3) as well when the user requests spatial playback.
pub(super) unsafe fn spatial_formats(item: Obj, enabled: bool) {
    let formats = if enabled { 0x7usize } else { 0x4usize };
    let current: usize = msg_send![item, allowedAudioSpatializationFormats];
    if current != formats {
        let _: () = msg_send![item, setAllowedAudioSpatializationFormats:formats];
    }
}
// A port's spatial setting doesn't guarantee that this item is rendered
// spatially. On Bluetooth use the file graph instead. Leave head tracking
// and actual multichannel rendering to AVFoundation.
unsafe fn stream_room(item: Obj, room: RoomMix, spatial: bool, lamp: u64) -> bool {
    nw_acoustic(
        item.cast(),
        room.depth as f32,
        i32::from(room.kind == RoomKind::Concert),
        i32::from(spatial),
        lamp,
    ) != 0
}
impl App {
    fn file_effects(&self) -> bool {
        crate::output::file_effects(self.player.bluetooth.is_some(), self.player.room_unavailable)
    }
    pub(crate) unsafe fn update_spatial(&mut self) {
        if self.player.engine.is_some() || self.file_effects() {
            self.configure_sound();
            return;
        }
        let Some(av) = self.player.av.as_deref() else {
            return;
        };
        let item: Obj = msg_send![av, currentItem];
        if item.is_null() {
            return;
        }
        let stage = self.db.settings.spatial_audio;
        spatial_formats(item, stage);

        let room = self.profile().room_mix();
        let active = stream_room(item, room, stage, self.player.lamp);
        self.player.room_probe = ((stage || self.player.lamp != 0 || room.depth > 0.) && !active)
            .then_some((self.db.queue.position, room));
    }
    pub(crate) unsafe fn preview_room(&mut self) {
        if !matches!(&self.page,crate::ui::Page::Sound(id) if self.db.queue.current()==Some(id)) {
            return;
        }
        let room = self.db.session.editor.profile.room_mix();
        self.player.room_preview = Some(room);
        if self.player.engine.is_none() && self.file_effects() {
            if self.player.pending.is_none() {
                self.configure_sound();
            }
        } else if self.player.engine.is_none() {
            if let Some(av) = self.player.av.as_deref() {
                let item: Obj = msg_send![av, currentItem];
                if !item.is_null() {
                    let stage = self.db.settings.spatial_audio;
                    let active = stream_room(item, room, stage, self.player.lamp);
                    self.player.room_probe = ((stage || self.player.lamp != 0 || room.depth > 0.)
                        && !active)
                        .then_some((self.db.queue.position, room));
                }
            }
        } else if let Some(engine) = self.player.engine.as_mut() {
            if !engine.set_room(room) && room.depth > 0. {
                self.configure_sound()
            }
        }
    }
    // Count actual playback progress, not the time spent waiting for a network buffer.
    pub(super) unsafe fn probe_room(&mut self, item: Obj, time: f64) -> bool {
        let Some((from, room)) = self.player.room_probe else {
            return false;
        };
        if !self.player.playing || !time.is_finite() || time - from < 1.5 {
            return false;
        }
        self.player.room_probe = None;
        if stream_room(item, room, self.db.settings.spatial_audio, self.player.lamp) {
            return false;
        }
        self.player.room_unavailable = true;
        self.configure_sound();
        true
    }

    pub(crate) unsafe fn play_segment(&mut self, id: &str, start: f64, active: Option<ActiveClip>) {
        if self.db.queue.current() != Some(id) || self.player.av.is_none() {
            self.report(true);
            if let Some(i) = self.db.queue.ids.iter().position(|v| v == id) {
                self.db.queue.select(i)
            } else if let Some(i) = self.db.likes.iter().position(|v| v == id) {
                self.db
                    .queue
                    .start_from(&self.db.likes, i, false, "Избранное")
            } else {
                self.db.queue.start(&[id.to_owned()], 0, false)
            }
            self.db.queue.position = start;
            self.start_at(active, true);
        } else {
            self.set_clip(active);
            self.reposition(start);
            if !self.player.playing {
                self.toggle()
            }
        }
    }
    pub(super) fn set_clip(&mut self, active: Option<ActiveClip>) {
        self.db.session.clip_label = active.as_ref().and_then(|a| {
            let id = self.db.queue.current()?;
            let label = if a.looping {
                format!("Повтор · {}", a.clip.name)
            } else {
                a.clip.name.clone()
            };
            Some((id.into(), label))
        });
        self.player.active = active;
    }
    pub(crate) unsafe fn clear_clip(&mut self) {
        if self.player.active.is_some() {
            self.set_clip(None);
            self.reposition(self.player.time().unwrap_or(self.db.queue.position))
        }
    }
    fn end(&self) -> Option<f64> {
        self.player.active.as_ref().map(|a| a.clip.end)
    }
    pub(super) unsafe fn reposition(&mut self, position: f64) {
        self.db.queue.position = position;
        self.dirty = true;
        let end = self.end();
        if let Some(engine) = &mut self.player.engine {
            if engine.seek(position, end, self.player.playing) {
                return;
            }
            self.fallback();
        }
        self.position_av();
    }
    unsafe fn position_av(&mut self) {
        self.player.stream.buffered_until = 0.;
        self.player.reset_wait();
        self.player.stream.resume_at = (self.player.stream.route.is_some()
            && self.db.queue.position > 0.)
            .then_some(self.db.queue.position);
        if self.player.stream.retrying {
            return;
        }
        if let Some(av) = self.player.av.as_deref() {
            let item: Obj = msg_send![av, currentItem];
            let end = self.end().map_or(objc2_core_media::kCMTimeInvalid, |t| {
                CMTime::with_seconds(t, 600)
            });
            let _: () = msg_send![item,setForwardPlaybackEndTime:end];
            let t = CMTime::with_seconds(self.db.queue.position, 600);
            let zero = CMTime::with_seconds(0., 600);
            let _: () = msg_send![av,seekToTime:t,toleranceBefore:zero,toleranceAfter:zero];
            self.apply_sound()
        }
    }
    pub(super) unsafe fn fallback(&mut self) {
        self.player.engine = None;
        self.player.temporary = None;
        if let Some(id) = self.db.queue.current() {
            let msg = "Эффекты недоступны. Работают скорость и громкость";
            self.db.session.audio_status = Some((id.into(), msg.into()));
            self.notice = msg.into();
        }
    }
    pub(crate) unsafe fn configure_sound(&mut self) {
        if let Some(t) = self.player.time().filter(|t| t.is_finite() && *t >= 0.) {
            self.db.queue.position = t
        }
        self.activate();
    }
    pub(super) unsafe fn activate(&mut self) {
        let Some(av) = self.player.av.as_deref() else {
            return;
        };
        let Some(id) = self.db.queue.current().map(str::to_owned) else {
            return;
        };
        let s = self.profile();
        self.player.lamp = torch::token(s.enabled && s.beat_flash, s.flash_mode);
        self.sync_lamp();
        self.db.session.audio_status = None;
        let room = s.room_mix();
        let item: Obj = msg_send![av, currentItem];
        let stage = self.db.settings.spatial_audio;
        if !item.is_null() {
            spatial_formats(item, stage && !self.file_effects());
        }

        let direct = (room.depth > 0. || stage || self.player.lamp != 0)
            && !item.is_null()
            && !self.file_effects();
        let only_room = direct && s.bands == [0.; 5] && s.pitch == 0.;
        self.player.room_probe = None;
        if !item.is_null() {
            // Detach any existing tap before continuing on Bluetooth. Keep
            // AVPlayer audible while the effect file is being prepared.
            if !direct {
                stream_room(item, RoomMix::default(), false, 0);
            } else if !stream_room(item, room, stage, self.player.lamp) && only_room {
                self.player.room_probe = Some((self.db.queue.position, room))
            }
        }
        let pending = self.player.pending.take();
        let had_engine = self.player.engine.take().is_some();
        if (s.needs_engine() || stage || self.player.lamp != 0) && !only_room {
            let local_file = audio(&self.dir, &id);
            let path = if local_file.is_file() && !self.db.damaged.contains(&id) {
                Some(&local_file)
            } else {
                self.player.temporary.as_ref().map(|stage| &stage.0)
            };
            if let Some(path) = path {
                let _: () = msg_send![av, pause];
                if let Some(mut engine) = engine::Engine::new(path, s, stage, self.player.lamp) {
                    if engine.seek(self.db.queue.position, self.end(), self.player.playing) {
                        self.player.duration = engine.duration();
                        if !item.is_null() {
                            stream_room(item, RoomMix::default(), false, 0);
                        }
                        self.player.engine = Some(engine);
                        return;
                    }
                }
                self.fallback();
                self.position_av();
                return;
            } else if self.connected && !local(&id) {
                if let Some(key) = pending {
                    self.player.pending = Some(key);
                } else {
                    let key = uuid();
                    self.player.pending = Some(key.clone());
                    self.get(Job::Effects(id.clone(), key));
                }
                self.db.session.audio_status =
                    Some((id.clone(), "Загружаем аудио для эффектов…".into()));
            } else {
                self.fallback()
            }
        } else {
            self.player.temporary = None;
        }
        if !had_engine
            && (only_room || self.player.pending.is_some())
            && self.player.active.is_none()
            && self
                .player
                .time()
                .is_some_and(|t| (t - self.db.queue.position).abs() < 0.05)
        {
            self.apply_sound()
        } else if had_engine || self.player.active.is_some() || self.db.queue.position > 0. {
            self.position_av()
        } else {
            self.apply_sound()
        }
    }
    pub(crate) unsafe fn effect_ready(&mut self, file: Option<Staging>) -> bool {
        self.player.pending = None;
        if file.is_some() {
            if self.player.stream.retrying {
                self.player.stream.resume_at = Some(self.db.queue.position);
                self.player.recovery = Recovery::default();
                self.player.stream.retrying = false;
            }
            self.player.reset_wait();
            self.player.temporary = file;
            self.configure_sound();
        } else {
            self.fallback()
        }
        true
    }
    // The native end time (or scheduled frame count) stops audio at the
    // boundary. The display timer resumes a loop without waiting for the
    // slower library/metadata refresh.
    pub(crate) unsafe fn finish_segment(&mut self) -> bool {
        if !self.player.playing || self.player.stream.retrying {
            return false;
        }
        let Some(a) = self.player.active.as_ref() else {
            return false;
        };
        let (end, restart) = a.boundary(self.player.duration);
        if let Some(e) = &self.player.engine {
            if !e.ended() {
                return false;
            }
        } else {
            let Some(av) = self.player.av.as_deref() else {
                return false;
            };
            let rate: f32 = msg_send![av, rate];
            if rate != 0. || self.player.time().is_none_or(|t| t < end - 0.05) {
                return false;
            }
        }
        if let Some(start) = restart {
            self.reposition(start);
        } else {
            self.toggle();
            self.set_clip(None);
            self.reposition(end);
            self.pending_draw = true;
        }
        true
    }
}

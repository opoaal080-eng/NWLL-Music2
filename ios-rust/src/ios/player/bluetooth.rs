use super::*;
use crate::output::{route_change, BluetoothWatch, Change, Step};

#[link(name = "AVFAudio", kind = "framework")]
extern "C" {
    static AVAudioSessionPortBluetoothA2DP: *const NSString;
    static AVAudioSessionPortBluetoothLE: *const NSString;
    static AVAudioSessionPortBluetoothHFP: *const NSString;
}

// Playback already supports A2DP. Do not select a microphone, force a
// speaker override or change the category every time the queue advances.
unsafe fn bluetooth_selected(session: Obj) -> bool {
    let route: Obj = msg_send![session, currentRoute];
    let outputs: Obj = msg_send![route, outputs];
    let count: usize = msg_send![outputs, count];
    for i in 0..count {
        let port: Obj = msg_send![outputs, objectAtIndex:i];
        let kind: Obj = msg_send![port, portType];
        for name in [
            AVAudioSessionPortBluetoothA2DP,
            AVAudioSessionPortBluetoothLE,
            AVAudioSessionPortBluetoothHFP,
        ] {
            let matches: bool = msg_send![kind, isEqualToString:name];
            if matches {
                return true;
            }
        }
    }
    false
}

unsafe fn activate_session(session: Obj) -> bool {
    let category: Obj = msg_send![session, category];
    let playback: bool = msg_send![category, isEqualToString:AVAudioSessionCategoryPlayback];
    if !playback {
        let ok: bool =
            msg_send![session,setCategory:AVAudioSessionCategoryPlayback,error:null_mut::<Obj>()];
        if !ok {
            return false;
        }
    }
    msg_send![session,setActive:true,error:null_mut::<Obj>()]
}

impl App {
    pub(super) unsafe fn start_session(&mut self) -> bool {
        let session: Obj = msg_send![class!(AVAudioSession), sharedInstance];
        let active = activate_session(session);
        self.player.bluetooth = bluetooth_selected(session).then(BluetoothWatch::default);
        active
    }

    pub(super) unsafe fn output_changed(&mut self, reason: usize) {
        let session: Obj = msg_send![class!(AVAudioSession), sharedInstance];
        let selected = bluetooth_selected(session);
        let change = route_change(reason, self.player.bluetooth.is_some(), selected);
        let changed = self.player.bluetooth.is_some() != selected;
        if changed {
            self.player.stream.next = None;
            self.player.tail = None;
            self.player.room_probe = None;
            self.player.room_unavailable = false;
        }
        if !selected {
            self.player.bluetooth = None;
        }
        match change {
            Change::Pause => {
                self.player.interrupted = false;
                if self.player.playing {
                    self.toggle();
                }
            }
            Change::Reconnect => {
                self.player.bluetooth = Some(BluetoothWatch::default());
                self.player.stream.next = None;
                if self.player.interrupted
                    || self.player.stream.retrying
                    || self.player.av.is_none()
                {
                    return;
                }
                self.player.tail = None;
                self.player.reset_wait();
                if !self.player.playing || activate_session(session) {
                    if self.player.engine.is_some() || changed {
                        // Route changes invalidate scheduled frames. The last
                        // observed queue position survives a stopped graph.
                        self.activate();
                    } else if self.player.playing {
                        self.apply_sound();
                    }
                }
            }
            Change::Keep => {}
        }
        if changed && !selected && !self.player.stream.retrying {
            self.configure_sound();
        }
    }

    // Only called for a ready item, with an active request to play.
    pub(super) unsafe fn recover_output(
        &mut self,
        item: Obj,
        advancing: bool,
        playable: bool,
    ) -> bool {
        let Some(watch) = self.player.bluetooth.as_mut() else {
            return false;
        };
        let step = watch.poll(Instant::now(), advancing, playable);
        if step == Step::Wait {
            return false;
        }
        let session: Obj = msg_send![class!(AVAudioSession), sharedInstance];
        if !bluetooth_selected(session) {
            // A disconnect notification can still be queued. Never restart
            // on the built-in speaker from this watchdog.
            self.player.bluetooth = None;
            self.toggle();
            return true;
        }
        if step == Step::Stop || !activate_session(session) {
            self.toggle();
            self.notice = "Не удалось запустить звук по Bluetooth. Выбери колонку заново".into();
            return true;
        }
        self.player.tail = None;
        self.player.stream.next = None;
        self.player.reset_wait();
        let Some(av) = self.player.av.as_deref() else {
            return false;
        };
        if step == Step::Resume {
            self.player.warm_start = true;
            self.apply_sound();
        } else {
            // Reuse the authenticated asset and preserve the queue, clip,
            // listening session and position. Avoid the stalled item's tap.
            let asset: Obj = msg_send![item, asset];
            let fresh: Obj = msg_send![class!(AVPlayerItem), playerItemWithAsset:asset];
            let buffer: f64 = msg_send![item, preferredForwardBufferDuration];
            let _: () = msg_send![fresh, setPreferredForwardBufferDuration:buffer];
            let _: () = msg_send![av, pause];
            self.player.av = Some(msg_send![class!(AVPlayer), playerWithPlayerItem:fresh]);
            self.player.room_probe = None;
            let effects = self.player.lamp != 0
                || self.db.settings.spatial_audio
                || self.profile().room_mix().depth > 0.;
            if effects {
                self.player.lamp = 0;
                self.sync_lamp();
                self.notice = "Повторный запуск по Bluetooth без обработки звука".into();
            }
            self.reposition(self.db.queue.position);
        }
        true
    }
}

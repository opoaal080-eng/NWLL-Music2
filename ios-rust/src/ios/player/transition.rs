use super::*;
use objc2::rc::autoreleasepool;

pub(super) struct Tail {
    av: Owned,
    volume: f32,
    started: Instant,
    fade: Option<Instant>,
    duration: f64,
    timer: Option<Owned>,
}
impl Drop for Tail {
    fn drop(&mut self) {
        unsafe {
            if let Some(t) = self.timer.take() {
                let _: () = msg_send![&*t, invalidate];
            }
            let _: () = msg_send![&*self.av, pause];
        }
    }
}
pub(crate) extern "C" fn blend(_: &AnyObject, _: Sel, _: Obj) {
    with_app(|a| unsafe { a.update_blend() })
}
impl App {
    pub(super) unsafe fn take_tail(&mut self) -> Option<Tail> {
        let duration = self.db.settings.fade.min(10) as f64;
        if !self.player.playing
            || self.player.engine.is_some()
            || self.player.active.is_some()
            || (!self.db.settings.seamless && duration == 0.)
        {
            return None;
        }
        let av = self.player.av.as_deref()?;
        let running: isize = msg_send![av, timeControlStatus];
        if running != 2 {
            return None;
        }
        let volume: f32 = msg_send![av, volume];
        Some(Tail {
            av: self.player.av.take()?,
            volume,
            started: Instant::now(),
            fade: None,
            duration,
            timer: None,
        })
    }
    pub(super) unsafe fn schedule_blend(&mut self) {
        if let Some(t) = &mut self.player.tail {
            t.timer = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:0.04f64,target:self.delegate,selector:sel!(blend:),userInfo:null_mut::<AnyObject>(),repeats:true];
        }
    }
    pub(super) unsafe fn update_blend(&mut self) {
        if self.player.tail.is_none() {
            return;
        }
        let Some(av) = self.player.av.as_deref() else {
            self.player.tail = None;
            return;
        };
        let running: isize = msg_send![av, timeControlStatus];
        let tail = self.player.tail.as_mut().unwrap();
        let finished = self.player.engine.is_some()
            || !self.player.playing
            || tail.started.elapsed() > Duration::from_secs(20);
        if !finished && running != 2 && tail.fade.is_none() {
            return;
        }
        let mix = if finished || tail.duration == 0. {
            1.
        } else {
            (tail
                .fade
                .get_or_insert_with(Instant::now)
                .elapsed()
                .as_secs_f64()
                / tail.duration)
                .min(1.)
        };
        let _: () = msg_send![&*tail.av,setVolume:tail.volume*(1.-mix as f32)];
        let _: () = msg_send![av,setVolume:(self.profile().volume*mix) as f32];
        if mix >= 1. {
            self.player.tail = None
        }
    }
    pub(super) fn analyze_local(&mut self, path: PathBuf) {
        if self.db.settings.leveling == 0 || !path.is_file() {
            return;
        }
        let (tx, rx) = channel();
        if std::thread::Builder::new()
            .name("nightwell-level".into())
            .spawn(move || {
                let value = autoreleasepool(|_| unsafe { sample_level(&path) });
                if let Some(value) = value {
                    let _ = tx.send(value);
                }
            })
            .is_ok()
        {
            self.player.analysis = Some(rx)
        }
    }
    pub(super) unsafe fn poll_level(&mut self) {
        if let Some(rx) = &self.player.analysis {
            match rx.try_recv() {
                Ok(level) => self.player.rms = Some(level),
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                _ => {}
            }
            self.player.analysis = None;
        }
        if self.player.tail.is_some() {
            return;
        }
        let Some(rms) = self.player.rms else { return };
        let value = crate::preferences::gain(rms, self.db.settings.leveling);
        if (self.player.gain.unwrap_or(1.) - value).abs() < 0.001 {
            return;
        }
        self.player.gain = Some(value);
        let volume = self.profile().volume as f32;
        if let Some(engine) = &self.player.engine {
            engine.volume(volume)
        } else if let Some(av) = self.player.av.as_deref() {
            let _: () = msg_send![av,setVolume:volume];
        }
    }
}
// AVAudioFile's default processing format is deinterleaved Float32. Read
// bounded windows from the file on a worker, never from an audio callback.
unsafe fn sample_level(path: &Path) -> Option<f64> {
    let url: Obj = msg_send![class!(NSURL),fileURLWithPath:&*ns(&path.to_string_lossy())];
    let raw: Obj = msg_send![class!(AVAudioFile), alloc];
    let file: Owned =
        Retained::from_raw(msg_send![raw,initForReading:url,error:null_mut::<Obj>()])?;
    let format: Obj = msg_send![&*file, processingFormat];
    let length: i64 = msg_send![&*file, length];
    if length <= 0 || format.is_null() {
        return None;
    }
    let channels: u32 = msg_send![format, channelCount];
    if !(1..=2).contains(&channels) {
        return None;
    }
    let raw: Obj = msg_send![class!(AVAudioPCMBuffer), alloc];
    let buf: Owned =
        Retained::from_raw(msg_send![raw,initWithPCMFormat:format,frameCapacity:8192u32])?;
    let mut power = 0.;
    let mut count = 0usize;
    for i in 1..=8 {
        let _: () = msg_send![&*file,setFramePosition:(length/10)*i];
        let ok: bool =
            msg_send![&*file,readIntoBuffer:&*buf,frameCount:8192u32,error:null_mut::<Obj>()];
        if !ok {
            continue;
        }
        let n: u32 = msg_send![&*buf, frameLength];
        let samples: *const *const f32 = msg_send![&*buf, floatChannelData];
        if samples.is_null() || n > 8192 {
            continue;
        }
        for c in 0..channels {
            let data = *samples.add(c as usize);
            if data.is_null() {
                return None;
            }
            for &sample in std::slice::from_raw_parts(data, n as usize) {
                power += f64::from(sample).powi(2);
                count += 1;
            }
        }
    }
    (count > 0).then(|| (power / count as f64).sqrt())
}

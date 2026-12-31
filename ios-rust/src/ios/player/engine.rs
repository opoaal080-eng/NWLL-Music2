//! The main thread owns the graph. Every scheduled segment has a separate
//! completion flag, since stopping a node can deliver an old completion.
use super::*;
use crate::{
    dsp::{RoomKind, RoomMix, SoundProfile},
    personal::{frames, BANDS},
};
use objc2::encode::{Encode, Encoding};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[repr(C)]
struct Component {
    kind: u32,
    subtype: u32,
    vendor: u32,
    flags: u32,
    mask: u32,
}
// SAFETY: AudioComponentDescription consists of five UInt32 fields in C order.
unsafe impl Encode for Component {
    const ENCODING: Encoding =
        Encoding::Struct("AudioComponentDescription", &[const { Encoding::UInt }; 5]);
}

// AVAudioUnitReverbPreset.mediumHall3 and the existing Acoustic cathedral.
fn preset(kind: RoomKind) -> isize {
    match kind {
        RoomKind::Concert => 11,
        RoomKind::Acoustic => 8,
    }
}

// Match the tap's emphasis on early returns in both live preview and playback.
fn returns(mix: RoomMix) -> (f32, f32) {
    let depth = mix.depth as f32;
    match mix.kind {
        RoomKind::Concert => (0.39 * depth, 0.86 * depth),
        RoomKind::Acoustic => (0., depth),
    }
}

use std::ffi::c_void;
extern "C" {
    fn nw_stage_attach(eq: *const c_void, rate: f64, spatial: i32, lamp: u64) -> *mut c_void;
    fn nw_stage_detach(eq: *const c_void, state: *mut c_void);
}

pub(super) struct Engine {
    stage: *mut c_void,
    graph: Owned,
    node: Owned,
    file: Owned,
    effects: Vec<Owned>,
    reverb: Option<(Owned, Owned, RoomKind)>,
    base_bands: [f64; 5],
    rate: f64,
    length: i64,
    offset: f64,
    paused: Option<f64>,
    done: Arc<AtomicBool>,
}
impl Engine {
    pub unsafe fn new(path: &Path, s: SoundProfile, spatial: bool, lamp: u64) -> Option<Self> {
        let url: Obj = msg_send![class!(NSURL),fileURLWithPath:&*ns(&path.to_string_lossy())];
        let raw: Obj = msg_send![class!(AVAudioFile), alloc];
        let file: Owned =
            Retained::from_raw(msg_send![raw,initForReading:url,error:null_mut::<Obj>()])?;
        let format: Obj = msg_send![&*file, processingFormat];
        if format.is_null() {
            return None;
        }
        let length: i64 = msg_send![&*file, length];
        let rate: f64 = msg_send![format, sampleRate];
        let channels: u32 = msg_send![format, channelCount];
        frames(rate, length, 0., None)?;
        if !(1..=2).contains(&channels) {
            return None;
        }
        let graph: Owned = msg_send![class!(AVAudioEngine), new];
        let node: Owned = msg_send![class!(AVAudioPlayerNode), new];
        let _: () = msg_send![&*graph,attachNode:&*node];
        let mixer: Obj = msg_send![&*graph, mainMixerNode];
        let output: Obj = msg_send![&*graph, outputNode];
        let output_format: Obj = msg_send![output,outputFormatForBus:0usize];
        let hz: f64 = msg_send![output_format, sampleRate];
        let count: u32 = msg_send![output_format, channelCount];
        if hz <= 0. || count == 0 {
            return None;
        }
        let _: () = msg_send![mixer,setOutputVolume:s.volume as f32];
        let raw: Obj = msg_send![class!(AVAudioUnitEQ), alloc];
        let eq: Owned = Retained::from_raw(msg_send![raw,initWithNumberOfBands:BANDS.len()])?;
        let bands: Obj = msg_send![&*eq, bands];
        let gains = s.room_mix().stage_bands(s.bands);
        let _: () = msg_send![&*eq,setGlobalGain:s.room_mix().preamp_db(s.bands) as f32];
        for (i, hz) in BANDS.into_iter().enumerate() {
            let band: Obj = msg_send![bands,objectAtIndex:i];
            let _: () = msg_send![band,setFilterType:0isize];
            let _: () = msg_send![band,setFrequency:hz.min(rate*0.45) as f32];
            let _: () = msg_send![band,setBandwidth:2f32];
            let _: () = msg_send![band,setGain:gains[i] as f32];
            let _: () = msg_send![band,setBypass:false];
        }
        let mut effects = vec![eq];
        if s.pitch != 0. || s.speed != 1. {
            let pitch: Owned = msg_send![class!(AVAudioUnitTimePitch), new];
            let _: () = msg_send![&*pitch,setRate:s.speed as f32];
            let _: () = msg_send![&*pitch,setPitch:(s.pitch*100.) as f32];
            effects.push(pitch);
        }
        let mut reverb = None;
        if s.room_mix().depth > 0. {
            // The file graph handles pitch/EQ and streams without an audio tap.
            // A short, filtered side return precedes the diffuse hall.
            let delay: Owned = msg_send![class!(AVAudioUnitDelay), new];
            let _: () = msg_send![&*delay,setDelayTime:0.0174f64];
            let _: () = msg_send![&*delay,setFeedback:2f32];
            let _: () = msg_send![&*delay,setLowPassCutoff:4300f32];
            let (echo, hall) = returns(s.room_mix());
            let _: () = msg_send![&*delay,setWetDryMix:echo];
            effects.push(delay.clone());
            let room: Owned = msg_send![class!(AVAudioUnitReverb), new];
            let _: () = msg_send![&*room,loadFactoryPreset:preset(s.room_kind)];
            let _: () = msg_send![&*room,setWetDryMix:hall];
            let _: () = msg_send![&*room,setBypass:false];
            reverb = Some((room.clone(), delay, s.room_kind));
            effects.push(room);
        }
        let desc = Component {
            kind: u32::from_be_bytes(*b"aufx"),
            subtype: u32::from_be_bytes(*b"lmtr"),
            vendor: u32::from_be_bytes(*b"appl"),
            flags: 0,
            mask: 0,
        };
        let raw: Obj = msg_send![class!(AVAudioUnitEffect), alloc];
        effects.push(Retained::from_raw(
            msg_send![raw,initWithAudioComponentDescription:desc],
        )?);
        let mut from = &*node;
        for unit in &effects {
            let _: () = msg_send![&*graph,attachNode:&**unit];
            let _: () = msg_send![&*graph,connect:from,to:&**unit,format:format];
            from = unit;
        }
        let _: () = msg_send![&*graph,connect:from,to:mixer,format:format];
        // This graph does not use AVPlayerItem's native spatial renderer.
        let stage = if (spatial && channels == 2) || lamp != 0 {
            nw_stage_attach(
                Retained::as_ptr(&effects[0]).cast(),
                rate,
                i32::from(spatial && channels == 2),
                lamp,
            )
        } else {
            null_mut()
        };
        Some(Self {
            stage,
            graph,
            node,
            file,
            effects,
            reverb,
            base_bands: s.bands,
            rate,
            length,
            offset: 0.,
            paused: None,
            done: Arc::default(),
        })
    }
    pub unsafe fn set_room(&mut self, mix: RoomMix) -> bool {
        let Some((room, delay, kind)) = self.reverb.as_mut() else {
            return false;
        };
        if mix.depth > 0. && *kind != mix.kind {
            let _: () = msg_send![&**room,loadFactoryPreset:preset(mix.kind)];
            *kind = mix.kind;
        }
        let _: () =
            msg_send![&*self.effects[0],setGlobalGain:mix.preamp_db(self.base_bands) as f32];
        let bands: Obj = msg_send![&*self.effects[0], bands];
        for (i, gain) in mix.stage_bands(self.base_bands).into_iter().enumerate() {
            let band: Obj = msg_send![bands,objectAtIndex:i];
            let _: () = msg_send![band,setGain:gain as f32];
        }
        let (echo, hall) = returns(mix);
        let _: () = msg_send![&**delay,setWetDryMix:echo];
        let _: () = msg_send![&**room,setWetDryMix:hall];
        true
    }
    pub unsafe fn volume(&self, v: f32) {
        let mixer: Obj = msg_send![&*self.graph, mainMixerNode];
        let _: () = msg_send![mixer,setOutputVolume:v];
    }
    pub fn duration(&self) -> f64 {
        self.length as f64 / self.rate
    }
    pub fn ended(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }
    pub unsafe fn running(&self) -> bool {
        msg_send![&*self.graph, isRunning]
    }
    pub unsafe fn position(&self) -> f64 {
        if let Some(t) = self.paused {
            return t;
        }
        let t: Obj = msg_send![&*self.node, lastRenderTime];
        if t.is_null() {
            return self.offset;
        }
        let time: Obj = msg_send![&*self.node,playerTimeForNodeTime:t];
        if time.is_null() {
            return self.offset;
        }
        let sample: i64 = msg_send![time, sampleTime];
        let rate: f64 = msg_send![time, sampleRate];
        if rate > 0. {
            (self.offset + sample.max(0) as f64 / rate).min(self.duration())
        } else {
            self.offset
        }
    }
    pub unsafe fn seek(&mut self, position: f64, end: Option<f64>, playing: bool) -> bool {
        let Some((frame, count)) = frames(self.rate, self.length, position, end) else {
            return false;
        };
        let _: () = msg_send![&*self.node, stop];
        for unit in &self.effects {
            let _: () = msg_send![&**unit, reset];
        }
        self.done = Arc::default();
        let done = self.done.clone();
        let cb = block2::RcBlock::new(move |_: isize| done.store(true, Ordering::Release));
        self.offset = frame as f64 / self.rate;
        self.paused = Some(self.offset);
        let _: () = msg_send![&*self.node,scheduleSegment:&*self.file,startingFrame:frame,frameCount:count,atTime:null_mut::<AnyObject>(),completionCallbackType:2isize,completionHandler:&*cb];
        !playing || self.play()
    }
    pub unsafe fn play(&mut self) -> bool {
        if !self.running() {
            let _: () = msg_send![&*self.graph, prepare];
            let ok: bool = msg_send![&*self.graph,startAndReturnError:null_mut::<Obj>()];
            if !ok {
                return false;
            }
        }
        let _: () = msg_send![&*self.node, play];
        self.paused = None;
        true
    }
    pub unsafe fn pause(&mut self) {
        self.paused = Some(self.position());
        let _: () = msg_send![&*self.node, pause];
        let _: () = msg_send![&*self.graph, pause];
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            let _: () = msg_send![&*self.node, stop];
            let _: () = msg_send![&*self.graph, stop];
            if !self.stage.is_null() {
                nw_stage_detach(Retained::as_ptr(&self.effects[0]).cast(), self.stage);
            }
        }
    }
}

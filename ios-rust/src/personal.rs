//! Per-song settings. The editor is transient. Only saved profiles and clips
//! belong to the library snapshot.
use crate::{dsp::SoundProfile, playback::clock};
use serde::{Deserialize, Serialize};

pub const BANDS: [f64; 5] = [60., 250., 1000., 4000., 12000.];
pub const PRESETS: [(&str, f64, f64); 3] = [
    ("Оригинал", 1., 0.),
    ("Slowed", 0.8, -2.),
    ("Speed Up", 1.25, 2.),
];

impl SoundProfile {
    pub fn needs_engine(self) -> bool {
        let p = self.safe();
        p.enabled
            && (p.bands != [0.; 5] || p.pitch != 0. || p.acoustic_mix.unwrap_or_default() > 0.)
    }
    pub fn preset(&mut self, i: usize) {
        if let Some(&(_, speed, pitch)) = PRESETS.get(i) {
            self.speed = speed;
            self.pitch = pitch
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Clip {
    pub name: String,
    pub start: f64,
    pub end: f64,
}
impl Clip {
    pub fn valid(&self) -> bool {
        self.start.is_finite()
            && self.end.is_finite()
            && self.start >= 0.
            && self.end <= 604800.
            && self.end - self.start >= 1. - 1e-8
    }
    pub fn range(&self) -> String {
        format!("{} – {}", timestamp(self.start), timestamp(self.end))
    }
}
#[derive(Default)]
pub struct Editor {
    pub flash_menu: bool,
    pub profile: SoundProfile,
    pub duration: f64,
    pub start: f64,
    pub end: f64,
    pub looping: bool,
    pub name: String,
}
pub fn timestamp(t: f64) -> String {
    let ticks = (t.max(0.) * 10.).round() as u64;
    format!("{},{}", clock((ticks / 10) as f64), ticks % 10)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parameter {
    Speed,
    Pitch,
    Volume,
    Depth,
    Band(usize),
    Start,
    End,
}
use Parameter::*;
impl Parameter {
    pub fn title(self) -> &'static str {
        match self {
            Speed => "Скорость",
            Pitch => "Тональность",
            Volume => "Громкость",
            Depth => "Глубина",
            Band(i) => ["60", "250", "1k", "4k", "12k"]
                .get(i)
                .copied()
                .unwrap_or("Гц"),
            Start => "Начало",
            End => "Конец",
        }
    }
    pub fn detail(self, x: f64) -> String {
        match self {
            Speed => format!("{x:.2}×"),
            Pitch => format!("{x:+.0} пт"),
            Volume => format!("{:.0}%", 100. * x),
            Depth => format!("{x:.0}%"),
            Band(_) => format!("{x:+.1}"),
            Start | End => timestamp(x),
        }
    }
}
impl Editor {
    pub fn toggle_flash_menu(&mut self) {
        self.flash_menu = self.profile.enabled && self.profile.beat_flash && !self.flash_menu;
    }
    pub fn choose_flash_mode(&mut self, mode: crate::beat::Mode) {
        if self.flash_menu && self.profile.enabled && self.profile.beat_flash {
            self.profile.flash_mode = mode;
        }
        self.flash_menu = false;
    }

    pub fn new(duration: f64, profile: SoundProfile) -> Self {
        let duration = if duration.is_finite() {
            (duration.clamp(0., 604800.) * 10.).floor() / 10.
        } else {
            0.
        };
        Self {
            profile: profile.safe(),
            duration,
            end: duration.min(15.),
            ..Self::default()
        }
    }
    pub fn range(&self, p: Parameter) -> (f64, f64, f64) {
        match p {
            Speed => (0.5, 2., 0.05),
            Pitch => (-12., 12., 1.),
            Volume => (0., 1., 0.01),
            Depth => (0., 70., 1.),
            Band(_) => (-6., 6., 0.5),
            Start => (0., (self.duration - 1.).max(0.1), 0.1),
            End => (1., self.duration.max(1.1), 0.1),
        }
    }
    pub fn value(&self, p: Parameter) -> f64 {
        let s = &self.profile;
        match p {
            Speed => s.speed,
            Pitch => s.pitch,
            Volume => s.volume,
            Depth => s.acoustic_mix.unwrap_or_default(),
            Band(i) => s.bands.get(i).copied().unwrap_or_default(),
            Start => self.start,
            End => self.end,
        }
    }
    pub fn change(&mut self, p: Parameter, x: f64) {
        if !x.is_finite() {
            return;
        }
        let (min, max, step) = self.range(p);
        let x = (((x / step).round() * step * 100.).round() / 100.).clamp(min, max);
        match p {
            Speed => self.profile.speed = x,
            Pitch => self.profile.pitch = x,
            Volume => self.profile.volume = x,
            Depth => self.profile.acoustic_mix = Some(x),
            Band(i) => {
                if let Some(b) = self.profile.bands.get_mut(i) {
                    *b = x
                }
            }
            Start => {
                self.start = x;
                self.end = self.end.max(x + 1.).min(self.duration)
            }
            End => {
                self.end = x.min(self.duration);
                self.start = self.start.min((x - 1.).max(0.))
            }
        }
    }
    pub fn at(&mut self, t: f64) {
        let len = (self.end - self.start).max(1.);
        self.change(Start, t);
        self.change(End, self.start + len)
    }
    pub fn clip(&self) -> Option<Clip> {
        let mut name: String = self.name.trim().chars().take(80).collect();
        if name.is_empty() {
            name = format!("Момент {}", timestamp(self.start))
        }
        let value = Clip {
            name,
            start: self.start,
            end: self.end,
        };
        (value.valid() && value.end <= self.duration).then_some(value)
    }
}
#[derive(Clone, Debug)]
pub struct ActiveClip {
    pub clip: Clip,
    pub looping: bool,
}
impl ActiveClip {
    /// End position and optional restart, limited to the decoded audio length.
    pub fn boundary(&self, duration: f64) -> (f64, Option<f64>) {
        let end = if duration > 0. {
            self.clip.end.min(duration)
        } else {
            self.clip.end
        };
        (
            end,
            (self.looping && self.clip.start < end).then_some(self.clip.start),
        )
    }
    pub fn contains(&self, time: f64) -> bool {
        time >= self.clip.start && time < self.clip.end
    }
}
/// AVAudioPlayerNode accepts a signed starting frame and an unsigned 32-bit count.
pub fn frames(rate: f64, length: i64, position: f64, end: Option<f64>) -> Option<(i64, u32)> {
    if !(8000.0..=192000.0).contains(&rate) || length <= 0 || !position.is_finite() {
        return None;
    }
    let start = ((position.max(0.) * rate).round() as i64).min(length - 1);
    let stop = match end {
        Some(n) if n.is_finite() && n > position => (n * rate).round() as i64,
        Some(_) => return None,
        None => length,
    }
    .min(length);
    let count = u32::try_from(stop - start).ok()?;
    (count > 0).then_some((start, count))
}

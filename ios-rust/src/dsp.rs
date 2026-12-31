//! PCM processing state belongs to one audio render thread. No allocation in sample().
use std::f64::consts::TAU;
#[derive(Default)]
pub struct Eq {
    gains: [f64; 5],
    rate: f64,
    coeff: [[f64; 5]; 5],
    state: Vec<[[f64; 2]; 5]>,
}
impl Eq {
    pub fn prepare(
        &mut self,
        rate: f64,
        channels: usize,
        mut gains: [f64; 5],
        deadline: f64,
        now: f64,
    ) {
        if !(8000.0..=192000.0).contains(&rate) || !(1..=8).contains(&channels) {
            *self = Self::default();
            return;
        }
        for g in &mut gains {
            *g = if g.is_finite() && now < deadline {
                g.clamp(-6., 6.)
            } else {
                0.
            }
        }
        if self.rate == rate && self.gains == gains && self.state.len() == channels {
            return;
        }
        self.gains = gains;
        self.rate = rate;
        self.state = vec![[[0.; 2]; 5]; channels];
        for (i, hz) in [60f64, 250., 1000., 4000., 12000.].into_iter().enumerate() {
            let a = 10f64.powf(gains[i] / 40.);
            let w = TAU * hz.min(rate * 0.45) / rate;
            let alpha = w.sin() / 2.;
            let c = w.cos();
            let d = 1. + alpha / a;
            self.coeff[i] = [
                (1. + alpha * a) / d,
                -2. * c / d,
                (1. - alpha * a) / d,
                -2. * c / d,
                (1. - alpha / a) / d,
            ];
        }
    }
    pub fn sample(&mut self, x: f64, channel: usize) -> f64 {
        if self.gains == [0.; 5] || channel >= self.state.len() {
            return x;
        }
        let mut x = if x.is_finite() { x } else { 0. };
        for (c, z) in self.coeff.iter().zip(&mut self.state[channel]) {
            let y = c[0] * x + z[0];
            z[0] = c[1] * x - c[3] * y + z[1];
            z[1] = c[2] * x - c[4] * y;
            x = y;
        }
        if x.is_finite() {
            x.clamp(-1., 1.)
        } else {
            0.
        }
    }
}
struct Delay {
    buffer: Vec<f32>,
    cursor: usize,
    damp: f32,
}
#[derive(Default)]
pub struct Room {
    lines: Vec<[Delay; 4]>,
    wet: f32,
}
impl Room {
    pub fn configure(&mut self, rate: f64, channels: usize) {
        *self = Self::default();
        if !(8000.0..=192000.0).contains(&rate) || !(1..=8).contains(&channels) {
            return;
        }
        self.lines = (0..channels)
            .map(|ch| {
                [0.071, 0.089, 0.113, 0.139].map(|s| Delay {
                    buffer: vec![0.; ((s + (ch % 2) as f64 * 0.009) * rate) as usize],
                    cursor: 0,
                    damp: 0.,
                })
            })
            .collect()
    }
    pub fn set(&mut self, amount: f32) {
        self.wet = if amount.is_finite() {
            amount.clamp(0., 70.) / 100.
        } else {
            0.
        }
    }
    pub fn sample(&mut self, x: f32, channel: usize) -> f32 {
        if self.wet == 0. || channel >= self.lines.len() {
            return x;
        }
        let dry = if x.is_finite() { x } else { 0. };
        let mut reflected = 0.;
        for d in &mut self.lines[channel] {
            let previous = d.buffer[d.cursor];
            d.damp += 0.35 * (previous - d.damp);
            d.buffer[d.cursor] = dry * 0.25 + d.damp * 0.78;
            d.cursor = (d.cursor + 1) % d.buffer.len();
            reflected += previous;
        }
        (dry * (1. - self.wet * 0.45) + reflected * self.wet).clamp(-1., 1.)
    }
}
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Envelope {
    #[serde(rename = "framesPerSecond")]
    pub fps: f64,
    pub duration: f64,
    pub levels: Vec<f32>,
    #[serde(rename = "averageRMS")]
    pub rms: Option<f32>,
}
impl Envelope {
    pub fn level(&self, time: f64, playing: bool) -> f64 {
        if !playing
            || !self.duration.is_finite()
            || !(0.0..self.duration).contains(&time)
            || !(self.fps > 0. && self.fps <= 30.)
            || self.levels.is_empty()
        {
            return 0.;
        }
        let last = self.levels.len() - 1;
        let p = (time * self.fps).min(last as f64);
        let i = p as usize;
        let value = self.levels[i] as f64 * (1. - p.fract())
            + self.levels[(i + 1).min(last)] as f64 * p.fract();
        if value.is_finite() {
            value.clamp(0., 1.)
        } else {
            0.
        }
    }
    pub fn analyze(samples: &[f32], rate: f64, channels: usize) -> Option<Self> {
        if !(8000.0..=192000.0).contains(&rate)
            || !(1..=8).contains(&channels)
            || samples.is_empty()
            || !samples.len().is_multiple_of(channels)
        {
            return None;
        }
        let frames = samples.len() / channels;
        let duration = frames as f64 / rate;
        if duration > 1800. {
            return None;
        }
        let window = (rate / 20.).round() as usize;
        let low_alpha = 1. - (-TAU * 220. / rate).exp();
        let dc_alpha = 1. - (-TAU * 30. / rate).exp();
        let (mut low, mut dc, mut total) = (0., 0., 0.);
        let mut levels = Vec::new();
        for chunk in samples.chunks(window * channels) {
            let (mut sum, mut bass) = (0., 0.);
            for frame in chunk.chunks_exact(channels) {
                let (mut mean, mut power) = (0., 0.);
                for &x in frame {
                    if x.is_finite() {
                        mean += x as f64;
                        power += (x as f64).powi(2)
                    }
                }
                mean /= channels as f64;
                power /= channels as f64;
                dc += dc_alpha * (mean - dc);
                low += low_alpha * (mean - dc - low);
                sum += power;
                bass += low * low;
            }
            total += sum;
            let n = (chunk.len() / channels) as f64;
            levels.push(((sum / n).sqrt() * 0.7 + (bass / n).sqrt() * 3.8).min(1.) as f32)
        }
        Some(Self {
            fps: rate / window as f64,
            duration,
            levels,
            rms: Some((total / frames as f64).sqrt().min(1.) as f32),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RoomKind {
    #[default]
    Acoustic,
    Concert,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RoomMix {
    pub kind: RoomKind,
    pub depth: f64,
}

impl RoomMix {
    // Additional contour at render time only. Never write these offsets
    // into the user's five EQ bands or accumulate them between previews.
    pub fn stage_bands(self, mut bands: [f64; 5]) -> [f64; 5] {
        if self.kind == RoomKind::Concert && self.depth > 0. {
            let amount = self.depth.min(70.) / 60.;
            for (band, db) in bands.iter_mut().zip([0., -0.75, 1.1, -1.3, -4.9]) {
                *band = (*band + amount * db).clamp(-8., 8.);
            }
        }
        bands
    }

    // Reserve room for the native effects, including user EQ boosts.
    // Always calculate from the saved profile, never from the last preview.
    pub fn preamp_db(self, bands: [f64; 5]) -> f64 {
        if self.depth <= 0. {
            return 0.;
        }
        let boost = self.stage_bands(bands).into_iter().fold(0., f64::max);
        -boost - 0.05 * self.depth.min(70.)
    }

}

#[test]
fn stage_eq_is_only_applied_to_concert() {
    let source = [0., 1., 0., 0., 0.];
    let mut p = SoundProfile { enabled: true, ..Default::default() };
    p.select_room(Some(RoomKind::Concert));
    let stage = p.room_mix().stage_bands(source);
    assert!(p.room_mix().preamp_db(source) <= -4.);
    assert_eq!(p.room_mix().preamp_db([6., 0., 0., 0., 0.]), -9.);
    assert!(stage[0] == source[0] && stage[1] < source[1] && stage[2] > 1. && stage[3] < 0. && stage[4] < -4.);
    p.select_room(Some(RoomKind::Acoustic));
    assert_eq!(p.room_mix().stage_bands(source), source);
    assert!(p.room_mix().preamp_db(source) < -3.);
    p.select_room(None);
    assert_eq!(p.room_mix().preamp_db(source), 0.);
    assert_eq!(p.room_mix().stage_bands(source), source);
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy)]
#[serde(default)]
pub struct SoundProfile {
    pub beat_flash: bool,
    pub flash_mode: crate::beat::Mode,
    pub enabled: bool,
    pub bands: [f64; 5],
    pub speed: f64,
    pub pitch: f64,
    pub volume: f64,
    #[serde(rename = "acousticMix")]
    pub acoustic_mix: Option<f64>,
    #[serde(rename = "roomKind")]
    pub room_kind: RoomKind,
}
impl Default for SoundProfile {
    fn default() -> Self {
        Self {
            enabled: false,
            beat_flash: false,
            flash_mode: Default::default(),
            bands: [0.; 5],
            speed: 1.,
            pitch: 0.,
            volume: 1.,
            acoustic_mix: None,
            room_kind: RoomKind::Acoustic,
        }
    }
}
impl SoundProfile {
    pub fn room_mix(self) -> RoomMix {
        let p = self.safe();
        let depth = p.acoustic_mix.unwrap_or_default();
        if p.enabled && depth > 0. {
            RoomMix {
                kind: p.room_kind,
                depth,
            }
        } else {
            RoomMix::default()
        }
    }

    pub fn select_room(&mut self, kind: Option<RoomKind>) {
        self.room_kind = kind.unwrap_or_default();
        self.acoustic_mix = Some(match kind {
            None => 0.,
            Some(RoomKind::Acoustic) => 45.,
            Some(RoomKind::Concert) => 60.,
        });
    }

    pub fn safe(mut self) -> Self {
        fn clamp(n: f64, min: f64, max: f64, default: f64) -> f64 {
            if n.is_finite() {
                n.clamp(min, max)
            } else {
                default
            }
        }
        if self.acoustic_mix.is_none() && self.bands == [2., -1.5, 1., 2.5, 2.] {
            self.bands = [0.; 5];
            self.acoustic_mix = Some(45.)
        }
        self.bands = self.bands.map(|v| clamp(v, -6., 6., 0.));
        self.speed = clamp(self.speed, 0.5, 2., 1.);
        self.pitch = clamp(self.pitch, -12., 12., 0.);
        self.volume = clamp(self.volume, 0., 1., 1.);
        self.acoustic_mix = Some(clamp(self.acoustic_mix.unwrap_or_default(), 0., 70., 0.));
        self
    }
}

#[test]
fn room_selection_roundtrips_without_changing_transport_or_eq() {
    use RoomKind::*;
    let mut p: SoundProfile = serde_json::from_str(
        r#"{"enabled":true,"speed":1.1,"pitch":2,"bands":[1,0,0,0,0],"acousticMix":32}"#,
    )
    .unwrap();
    assert_eq!(
        p.room_mix(),
        RoomMix {
            kind: Acoustic,
            depth: 32.
        }
    );
    p.select_room(Some(Concert));
    assert_eq!(p.room_mix().kind, Concert);
    assert!(p.needs_engine());
    p.acoustic_mix = Some(63.);
    let mut saved: SoundProfile = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    assert_eq!(
        saved.room_mix(),
        RoomMix {
            kind: Concert,
            depth: 63.
        }
    );
    saved.enabled = false;
    assert_eq!(saved.room_mix(), RoomMix::default());
    saved.enabled = true;
    saved.select_room(None);
    assert_eq!(saved.room_mix(), RoomMix::default());
    assert_eq!(
        (saved.speed, saved.pitch, saved.bands),
        (1.1, 2., [1., 0., 0., 0., 0.])
    );
}

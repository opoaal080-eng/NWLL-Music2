//! All delay memory is allocated during prepare.
mod spatial;
struct Line {
    history: Vec<f32>,
    at: usize,
    damp: f32,
}
impl Line {
    fn new(len: usize) -> Self {
        Self {
            history: vec![0.; len],
            at: 0,
            damp: 0.,
        }
    }
    fn read(&mut self, damping: f32) -> f32 {
        let old = self.history[self.at];
        self.damp += damping * (old - self.damp);
        old
    }
    fn write(&mut self, input: f32) {
        self.history[self.at] = input;
        self.at += 1;
        if self.at == self.history.len() {
            self.at = 0
        }
    }
}

// Short, decorrelated side returns put the midrange around the listener.
// The only excitation is the filtered track. No ambience or noise source.
// Each channel runs independently so planar and interleaved buffers agree.
struct Hall {
    stage: Line,
    arrivals: [usize; 8],
    spread: [Line; 2],
    scatter: [Line; 2],
    late: [Line; 8],
    feedback: [f32; 8],
    poles: [f32; 4],
    diffuse_send: f32,
    bass: f32,
    air: f32,
    wall: f32,
}
impl Hall {
    fn new(rate: f64, right: bool) -> Self {
        let samples = |ms: f64| (ms * rate / 1000.).round() as usize;
        let arrivals = if right {
            [7.8, 10.8, 14.0, 18.8, 24.7, 32.2, 47.6, 62.3]
        } else {
            [7.2, 9.6, 14.4, 17.4, 24.3, 36.1, 41.8, 57.7]
        }
        .map(samples);
        let times = if right {
            [31.3, 39.1, 47.9, 54.7, 65.3, 72.7, 84.1, 94.3]
        } else {
            [29.3, 37.7, 43.1, 56.9, 61.7, 76.1, 81.7, 97.1]
        };
        let spread = if right { [1.73, 4.13] } else { [1.37, 3.71] };
        let diffusion = if right { [7.3, 11.9] } else { [5.9, 13.7] };
        Self {
            stage: Line::new(arrivals[7] + 1),
            spread: spread.map(|ms| Line::new(samples(ms))),
            arrivals,
            scatter: diffusion.map(|ms| Line::new(samples(ms))),
            late: times.map(|ms| Line::new(samples(ms))),
            // 2.1 second nominal RT60, with HF losses on every bounce.
            feedback: times.map(|ms| 0.001f64.powf(ms / 2100.) as f32),
            diffuse_send: 0.,
            poles: [310., 3150., 4300., 2600.]
                .map(|hz| (1. - (-std::f64::consts::TAU * hz / rate).exp()) as f32),
            bass: 0.,
            air: 0.,
            wall: 0.,
        }
    }
    fn render(&mut self, x: f32, send: f32, amount: f32) -> f32 {
        let [body, air, bounce, absorb] = self.poles;
        self.bass += body * (x - self.bass);
        self.air += air * (x - self.air);
        // Preserve the centered low end. Shift midrange energy from the
        // direct sound to short lateral returns, keeping the long tail dark.
        let pa = 0.09 * x + 0.54 * self.air + 0.37 * self.bass;
        self.wall += bounce * (send - self.wall);
        let buf = &self.stage.history;
        let pos = self.stage.at;
        let [first, near, side, balcony, ceiling, rear, far, back] = self.arrivals.map(|n| {
            buf[if pos >= n {
                pos - n
            } else {
                pos + buf.len() - n
            }]
        });
        self.stage.write(self.wall);
        let reflections = 0.34 * first - 0.28 * near + 0.36 * side + 0.29 * balcony
            - 0.26 * ceiling
            + 0.32 * rear
            - 0.22 * far
            + 0.16 * back;
        let early = Self::diffuse(&mut self.spread, reflections);
        self.diffuse_send += absorb * (rear + 0.35 * back - self.diffuse_send);
        let feed = Self::diffuse(&mut self.scatter, self.diffuse_send);
        let mut sum = 0.;
        let mut tail = 0.;
        for (line, sign) in self
            .late
            .iter_mut()
            .zip([1., -1., 1., 1., -1., 1., -1., -1.])
        {
            tail += sign * line.read(absorb);
            sum += line.damp;
        }
        // Orthogonal Householder matrix. Signed sends and returns avoid a
        // single dominant repeating echo and keep feedback energy bounded.
        for ((line, g), sign) in self
            .late
            .iter_mut()
            .zip(self.feedback)
            .zip([1., 1., -1., 1., 1., -1., -1., 1.])
        {
            line.write(0.18 * sign * feed + g * (line.damp - 0.25 * sum));
        }
        x + amount * (0.72 * pa - x + 1.36 * early + 0.64 * tail)
    }

    fn diffuse(lines: &mut [Line; 2], mut feed: f32) -> f32 {
        for line in lines {
            let delayed = line.history[line.at];
            let out = delayed - 0.62 * feed;
            line.write(feed + 0.62 * out);
            feed = out;
        }
        feed
    }
}

// A pair of second-order Butterworth high passes (Linkwitz-Riley) isolates
// the reverb send. The full-band direct path never passes through the filter.
struct SendFilter {
    gain: f64,
    a1: f64,
    a2: f64,
    state: [[f64; 2]; 2],
}
impl SendFilter {
    fn new(rate: f64, cutoff: f64) -> Self {
        let k = (std::f64::consts::PI * cutoff / rate).tan();
        let d = std::f64::consts::SQRT_2 * k;
        let gain = 1. / (1. + d + k * k);
        Self {
            gain,
            a1: 2. * (k * k - 1.) * gain,
            a2: (1. - d + k * k) * gain,
            state: [[0.; 2]; 2],
        }
    }
    fn process(&mut self, input: f32) -> f32 {
        let mut x = input as f64;
        for state in &mut self.state {
            let b = x * self.gain;
            let y = b + state[0];
            state[0] = state[1] - 2. * b - self.a1 * y;
            state[1] = b - self.a2 * y;
            x = y;
        }
        x as f32
    }
}

// Hold across bass cycles. A memoryless saturator would reshape every
// loud waveform, generating harmonics even below digital full scale.
struct PeakGuard {
    gain: f32,
    hold: usize,
    duration: usize,
    release: f32,
}
impl PeakGuard {
    fn new(rate: f64) -> Self {
        Self {
            gain: 1.,
            hold: 0,
            duration: (rate * 0.04) as usize,
            release: (1. - (-1. / (rate * 0.18)).exp()) as f32,
        }
    }
    fn process(&mut self, x: f32) -> f32 {
        if self.hold > 0 {
            self.hold -= 1;
        } else {
            self.gain += (1. - self.gain) * self.release;
        }
        if x.abs() * self.gain >= 0.97 {
            self.gain = 0.97 / x.abs();
            self.hold = self.duration;
        }
        x * self.gain
    }
}

struct Path {
    room: Channel,
    filter: SendFilter,
    guard: PeakGuard,
}
enum Channel {
    Acoustic([Line; 4]),
    Concert(Box<Hall>),
}
pub struct Room {
    lines: Vec<Path>,
}
impl Room {
    pub fn new(rate: f64, channels: usize, concert: bool) -> Option<Self> {
        if !(8000.0..=192000.0).contains(&rate) || !(1..=8).contains(&channels) {
            return None;
        }
        let lines = (0..channels)
            .map(|ch| {
                if concert {
                    Channel::Concert(Box::new(Hall::new(rate, ch % 2 == 1)))
                } else {
                    Channel::Acoustic([0.071, 0.089, 0.113, 0.139].map(|s| {
                        Line::new(((s + 0.009 * (ch % 2) as f64) * rate).round() as usize)
                    }))
                }
            })
            .map(|room| Path {
                room,
                filter: SendFilter::new(rate, if concert { 285. } else { 190. }),
                guard: PeakGuard::new(rate),
            })
            .collect();
        Some(Self { lines })
    }
    fn sample(&mut self, ch: usize, input: f32, wet: f32) -> f32 {
        let dry = if input.is_finite() { input } else { 0. };
        let path = &mut self.lines[ch];
        let send = path.filter.process(dry);
        let mixed = match &mut path.room {
            Channel::Concert(hall) => hall.render(dry, send, wet),
            Channel::Acoustic(lines) => {
                let reflected: f32 = lines
                    .iter_mut()
                    .map(|line| {
                        let old = line.read(0.35);
                        line.write(send * 0.25 + line.damp * 0.78);
                        old
                    })
                    .sum();
                dry * (1. - wet * 0.45) + reflected * wet
            }
        };
        path.guard.process(mixed)
    }
}
#[no_mangle]
pub extern "C" fn nw_room_create(rate: f64, channels: u32, concert: bool) -> *mut Room {
    Room::new(rate, channels as usize, concert)
        .map_or(std::ptr::null_mut(), |r| Box::into_raw(Box::new(r)))
}
/// # Safety
/// Called once on unprepare/finalize with the handle returned by nw_room_create.
#[no_mangle]
pub unsafe extern "C" fn nw_room_drop(ptr: *mut Room) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr))
    }
}
/// # Safety
/// MediaToolbox owns the writable, aligned PCM span for the duration of this
/// call. Each prepared tap owns a separate handle and serializes its callbacks.
#[no_mangle]
pub unsafe extern "C" fn nw_room_render(
    ptr: *mut Room,
    data: *mut std::ffi::c_void,
    frames: u32,
    first: u32,
    channels: u32,
    bits: u32,
    depth: f32,
) -> bool {
    let Some(room) = ptr.as_mut() else {
        return false;
    };
    if data.is_null()
        || !(1..=65536).contains(&frames)
        || channels == 0
        || first.saturating_add(channels) > room.lines.len() as u32
        || !depth.is_finite()
    {
        return false;
    }
    let wet = depth.clamp(0., 70.) * 0.01;
    if wet == 0. {
        return true;
    }
    let len = frames as usize * channels as usize;
    match bits {
        32 if data.cast::<f32>().is_aligned() => {
            for (i, x) in std::slice::from_raw_parts_mut(data.cast::<f32>(), len)
                .iter_mut()
                .enumerate()
            {
                *x = room.sample(first as usize + i % channels as usize, *x, wet)
            }
        }
        16 if data.cast::<i16>().is_aligned() => {
            for (i, x) in std::slice::from_raw_parts_mut(data.cast::<i16>(), len)
                .iter_mut()
                .enumerate()
            {
                *x = (room.sample(
                    first as usize + i % channels as usize,
                    *x as f32 / 32768.,
                    wet,
                ) * 32768.)
                    .round() as i16
            }
        }
        _ => return false,
    }
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concert_has_stereo_early_reflections_and_a_decaying_tail() {
        for rate in [44100, 48000, 96000] {
            let mut hall = Room::new(rate as f64, 2, true).unwrap();
            let mut energy = [0f64; 3];
            let mut first = [None; 2];
            for i in 0..3 * rate {
                for (ch, at) in first.iter_mut().enumerate() {
                    let y = hall.sample(ch, if i == 0 { 1. } else { 0. }, 0.52);
                    assert!(y.is_finite() && y.abs() <= 1.);
                    if i > rate / 200 && y.abs() > 1e-4 {
                        at.get_or_insert(i);
                    }
                    if i > rate / 200 {
                        energy[i / rate] += f64::from(y).powi(2);
                    }
                }
            }
            assert_eq!(
                first,
                [0.0072, 0.0078].map(|s| Some((s * rate as f64).round() as usize))
            );
            assert!(energy[0] * rate as f64 > 2000. && energy[1] > 1e-7);
            assert!(energy[1] < energy[0] * 0.02 && energy[2] < energy[1] * 0.02);
        }
    }

    #[test]
    fn concert_is_silent_without_signal_and_does_not_sustain_room_noise() {
        let mut hall = Room::new(48000., 2, true).unwrap();
        for ch in 0..2 {
            for _ in 0..48000 {
                assert_eq!(hall.sample(ch, 0., 0.7), 0.);
            }
            hall.sample(ch, 0.9, 0.7);
            for _ in 0..144000 {
                hall.sample(ch, 0., 0.7);
            }
            for _ in 0..48000 {
                assert!(hall.sample(ch, 0., 0.7).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn concert_preserves_headroom_and_returns_a_wide_diffuse_field() {
        let mut hall = Room::new(48000., 2, true).unwrap();
        let mut seed = 41_u32;
        let mut total = 0.;
        let mut side = 0.;
        let mut tail = 0;
        for i in 0..96000 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let mono = if i < 48000 {
                seed as i32 as f32 / i32::MAX as f32
            } else {
                0.
            };
            let l = hall.sample(0, mono, 0.70);
            let r = hall.sample(1, mono, 0.70);
            assert!(l.abs() < 1. && r.abs() < 1.);
            if i < 48000 {
                total += l * l + r * r;
                side += (l - r) * (l - r);
            } else if i > 60000 && l.abs() > 0.0001 {
                tail += 1;
            }
        }
        assert!(side > total * 0.05 && side < total * 0.8);
        assert!(tail > 32000);
    }

    #[test]
    fn concert_keeps_low_notes_centered_and_spreads_the_midrange() {
        // Compare stereo side/mid power from the same mono impulse.
        // Sum several frequencies to average over the individual room modes.
        let rate = 48000;
        let mut hall = Room::new(rate as f64, 2, true).unwrap();
        let response: Vec<_> = (0..rate / 2)
            .map(|i| {
                let input = if i == 0 { 0.5 } else { 0. };
                let l = hall.sample(0, input, 0.60) as f64;
                let r = hall.sample(1, input, 0.60) as f64;
                [l + r, l - r]
            })
            .collect();
        let ratio = |freqs: &[usize]| {
            let mut energy = [0.; 2];
            for &hz in freqs {
                let mut re = [0.; 2];
                let mut im = [0.; 2];
                for (i, frame) in response.iter().enumerate() {
                    let (s, c) = (std::f64::consts::TAU * (i * hz) as f64 / rate as f64).sin_cos();
                    for k in 0..2 {
                        re[k] += frame[k] * c;
                        im[k] += frame[k] * s;
                    }
                }
                for k in 0..2 {
                    energy[k] += re[k] * re[k] + im[k] * im[k];
                }
            }
            energy[1] / energy[0]
        };
        let bass = ratio(&[38, 54, 72, 90, 116, 140]);
        let mids = ratio(&[
            420, 580, 740, 900, 1040, 1280, 1620, 1900, 2200, 2700, 3200, 3800,
        ]);
        assert!(bass < 0.01, "bass {bass}");
        assert!((0.20..0.85).contains(&mids), "midrange {mids}");
    }

    #[test]
    fn loud_bass_stays_linear_in_both_rooms() {
        // Sustained tones at previously resonant frequencies. The full-volume
        // response must track the quarter-volume response, not flatten peaks.
        for concert in [false, true] {
            for hz in [45., 90., 115.] {
                let mut room = Room::new(48000., 1, concert).unwrap();
                let mut quiet = Room::new(48000., 1, concert).unwrap();
                let mut peak = 0f32;
                for i in 0..72000 {
                    let x = 0.98 * (std::f64::consts::TAU * hz * i as f64 / 48000.).sin() as f32;
                    let actual = room.sample(0, x, 0.70);
                    let reference = quiet.sample(0, x * 0.25, 0.70) * 4.;
                    assert!((actual - reference).abs() < 0.001, "{concert} {hz}Hz {i}");
                    peak = peak.max(actual.abs());
                }
                assert!((0.55..0.97).contains(&peak));
            }
        }
    }

    #[test]
    fn overload_holds_across_bass_cycles_and_recovers() {
        let mut guard = PeakGuard::new(48000.);
        assert!(guard.process(-2.).abs() <= 0.971);
        for _ in 0..1600 {
            assert!(guard.process(0.5) < 0.25);
        }
        for _ in 0..48000 {
            guard.process(0.);
        }
        assert!(guard.process(0.5) > 0.49);
    }

    #[test]
    fn stereo_impulse_and_depth() {
        for rate in [44100., 48000.] {
            for depth in [0., 20., 45., 70.] {
                let mut samples = vec![0f32; 24000];
                samples[0] = 1.;
                let mut room = Room::new(rate, 2, false).unwrap();
                for chunk in samples.chunks_mut(1024) {
                    assert!(unsafe {
                        nw_room_render(
                            &mut room,
                            chunk.as_mut_ptr().cast(),
                            (chunk.len() / 2) as u32,
                            0,
                            2,
                            32,
                            depth,
                        )
                    });
                }
                assert!(samples.iter().skip(1).step_by(2).all(|v| *v == 0.));
                let at = (rate * 0.071).round() as usize * 2;
                let first = SendFilter::new(rate, 190.).process(1.);
                assert!((samples[at] - first * depth / 400.).abs() < 1e-6);
                assert!(samples[1..at].iter().all(|v| *v == 0.));
                assert_eq!(samples[0], 1. - depth * 0.01 * 0.45);
            }
        }
    }
    #[test]
    fn planar_int16_and_bad_formats() {
        let mut r = Room::new(48000., 2, false).unwrap();
        let mut b = [0i16; 4096];
        b[0] = 30000;
        unsafe {
            assert!(!nw_room_render(
                &mut r,
                b.as_mut_ptr().cast(),
                4096,
                2,
                1,
                16,
                45.
            ));
            assert!(nw_room_render(
                &mut r,
                b.as_mut_ptr().cast(),
                4096,
                1,
                1,
                16,
                45.
            ));
            assert!(b[3840] > 3000);
            b.fill(0);
            assert!(nw_room_render(
                &mut r,
                b.as_mut_ptr().cast(),
                4096,
                0,
                1,
                16,
                45.
            ));
            assert!(b.iter().all(|s| *s == 0));
        }
        assert!(Room::new(f64::NAN, 1, false).is_none());
    }
}

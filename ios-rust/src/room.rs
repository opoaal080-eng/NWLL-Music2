//! Acoustic keeps its four parallel delays. Concert diffuses reflections
//! between four delays per channel. All memory is allocated during prepare.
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

pub struct Room {
    lines: Vec<[Line; 4]>,
    concert: bool,
    damping: f32,
}
impl Room {
    pub fn new(rate: f64, channels: usize, concert: bool) -> Option<Self> {
        if !(8000.0..=192000.0).contains(&rate) || !(1..=8).contains(&channels) {
            return None;
        }
        let lines = (0..channels)
            .map(|ch| {
                let times = if concert {
                    if ch % 2 == 0 {
                        [0.0297, 0.0411, 0.0593, 0.0731]
                    } else {
                        [0.0331, 0.0467, 0.0541, 0.0797]
                    }
                } else {
                    [0.071, 0.089, 0.113, 0.139].map(|s| s + 0.009 * (ch % 2) as f64)
                };
                times.map(|s| Line::new((s * rate).round() as usize))
            })
            .collect();
        // Keep high-frequency absorption consistent across sample rates.
        let damping = (1. - (-std::f64::consts::TAU * 5400. / rate).exp()) as f32;
        Some(Self {
            lines,
            concert,
            damping,
        })
    }
    fn sample(&mut self, ch: usize, input: f32, wet: f32) -> f32 {
        let dry = if input.is_finite() { input } else { 0. };
        let lines = &mut self.lines[ch];
        let reflected = if self.concert {
            // Orthogonal Householder mixing scatters each reflection. At a mean
            // delay of 52 ms, gain 0.87 gives about 2.6 s of low-frequency decay.
            let mut half_sum = 0.;
            let mut early = 0.;
            for line in &mut *lines {
                early += line.read(self.damping);
                half_sum += 0.5 * line.damp;
            }
            for (line, send) in lines.iter_mut().zip([0.31, 0.26, -0.23, -0.19]) {
                line.write(dry * send + 0.87 * (line.damp - half_sum));
            }
            early
        } else {
            lines
                .iter_mut()
                .map(|line| {
                    let old = line.read(0.35);
                    line.write(dry * 0.25 + line.damp * 0.78);
                    old
                })
                .sum()
        };
        (dry * (1. - wet * 0.45) + reflected * wet).clamp(-1., 1.)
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
                    if i != 0 && y != 0. {
                        at.get_or_insert(i);
                        energy[i / rate] += f64::from(y).powi(2);
                    }
                }
            }
            assert_eq!(
                first,
                [0.0297, 0.0331].map(|s| Some((s * rate as f64).round() as usize))
            );
            assert!(energy[0] > 0.04 && energy[1] > 1e-6);
            assert!(energy[1] < energy[0] * 0.02 && energy[2] < energy[1] * 0.02);
        }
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
                assert!((samples[at] - depth / 400.).abs() < 1e-6);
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

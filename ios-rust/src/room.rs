//! Four damped delay lines per channel, with the same timings and gains
//! as Nightwell's original StreamRoomDSP. The audio callback never allocates.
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
    fn reflect(&mut self, dry: f32) -> f32 {
        let old = self.history[self.at];
        self.damp += 0.35 * (old - self.damp);
        self.history[self.at] = dry * 0.25 + self.damp * 0.78;
        self.at += 1;
        if self.at == self.history.len() {
            self.at = 0
        }
        old
    }
}
pub struct Room(Vec<[Line; 4]>);
impl Room {
    pub fn new(rate: f64, channels: usize) -> Option<Self> {
        if !(8000.0..=192000.0).contains(&rate) || !(1..=8).contains(&channels) {
            return None;
        }
        Some(Self(
            (0..channels)
                .map(|ch| {
                    [0.071, 0.089, 0.113, 0.139]
                        .map(|s| Line::new(((s + 0.009 * (ch % 2) as f64) * rate).round() as usize))
                })
                .collect(),
        ))
    }
    fn sample(&mut self, ch: usize, input: f32, wet: f32) -> f32 {
        let dry = if input.is_finite() { input } else { 0. };
        let reflected: f32 = self.0[ch].iter_mut().map(|line| line.reflect(dry)).sum();
        (dry * (1. - wet * 0.45) + reflected * wet).clamp(-1., 1.)
    }
}
#[no_mangle]
pub extern "C" fn nw_room_create(rate: f64, channels: u32) -> *mut Room {
    Room::new(rate, channels as usize).map_or(std::ptr::null_mut(), |r| Box::into_raw(Box::new(r)))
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
        || first.saturating_add(channels) > room.0.len() as u32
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
    fn stereo_impulse_and_depth() {
        for rate in [44100., 48000.] {
            for depth in [0., 20., 45., 70.] {
                let mut samples = vec![0f32; 24000];
                samples[0] = 1.;
                let mut room = Room::new(rate, 2).unwrap();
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
        let mut r = Room::new(48000., 2).unwrap();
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
        assert!(Room::new(f64::NAN, 1).is_none());
    }
}

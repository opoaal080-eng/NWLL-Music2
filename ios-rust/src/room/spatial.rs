//! Stereo stage before the output device or headphone renderer.
//! No feedback or synthetic ambience. All delay storage is per playback graph.
use super::{Line, PeakGuard, SendFilter};

pub struct Stage {
    middle: SendFilter,
    side: SendFilter,
    side_low: f32,
    crossover: f32,
    shadow: Line,
    left: Line,
    right: Line,
    back_left: Line,
    back_right: Line,
    pole: f32,
    peak: PeakGuard,
}
impl Stage {
    fn new(rate: f64) -> Self {
        let delay = |ms: f64| Line::new((rate * ms / 1000.).round() as usize);
        Self {
            middle: SendFilter::new(rate, 310.),
            side: SendFilter::new(rate, 250.),
            side_low: 0.,
            crossover: (1. - (-std::f64::consts::TAU * 280. / rate).exp()) as f32,
            shadow: delay(0.33),
            left: delay(6.7),
            right: delay(10.9),
            back_left: delay(15.1),
            back_right: delay(19.7),
            pole: (1. - (-std::f64::consts::TAU * 4100. / rate).exp()) as f32,
            peak: PeakGuard::new(rate),
        }
    }

    fn pair(&mut self, l: f32, r: f32) -> (f32, f32) {
        let clean = |x: f32| if x.is_finite() { x.clamp(-8., 8.) } else { 0. };
        let (l, r) = (clean(l), clean(r));
        let m = self.middle.process(0.5 * (l + r));
        let side = 0.5 * (l - r);
        let s = self.side.process(side);
        // Keep the dry width shelf phase coherent. A steep high-pass on
        // the direct side component used to cancel part of the low mids.
        self.side_low += self.crossover * (side - self.side_low);
        let width = side - self.side_low;
        // Line::read returns the unfiltered sample and updates damp.
        // Use the damped returns to keep sibilants from splashing sideways.
        let reflect = |line: &mut Line, input| {
            line.read(self.pole);
            line.write(input);
            line.damp
        };
        let far = reflect(&mut self.shadow, s);
        let a = reflect(&mut self.left, m + s);
        let b = reflect(&mut self.right, m - s);
        let c = reflect(&mut self.back_left, m - s);
        let d = reflect(&mut self.back_right, m + s);
        // Equal and opposite returns cancel cleanly on a mono output.
        let wider = 0.55 * width - 0.17 * far + 0.32 * a - 0.30 * b + 0.16 * c - 0.14 * d;
        let (l, r) = (0.92 * (l + wider), 0.92 * (r - wider));
        self.peak.process(l.abs().max(r.abs()));
        (l * self.peak.gain, r * self.peak.gain)
    }
}

#[no_mangle]
pub extern "C" fn nw_stage_create(rate: f64) -> *mut Stage {
    if !(8000.0..=192000.0).contains(&rate) {
        return std::ptr::null_mut();
    }
    Box::into_raw(Box::new(Stage::new(rate)))
}

/// # Safety
/// Called once after the tap or audio unit has stopped rendering.
#[no_mangle]
pub unsafe extern "C" fn nw_stage_drop(ptr: *mut Stage) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr));
    }
}

/// # Safety
/// A single render thread owns this stage. Buffers contain the checked number
/// of writable stereo frames, interleaved when the second pointer is null.
#[no_mangle]
pub unsafe extern "C" fn nw_stage_render(
    ptr: *mut Stage,
    left: *mut std::ffi::c_void,
    right: *mut std::ffi::c_void,
    frames: u32,
    bits: u32,
) {
    let Some(stage) = ptr.as_mut() else { return };
    if left.is_null() || left == right || !(1..=65536).contains(&frames) {
        return;
    }
    let stride = if right.is_null() { 2 } else { 1 };
    macro_rules! process {
        ($sample:ty,$read:expr,$write:expr) => {{
            let l = left.cast::<$sample>();
            let r = if right.is_null() {
                l.add(1)
            } else {
                right.cast::<$sample>()
            };
            if !l.is_aligned() || !r.is_aligned() {
                return;
            }
            for i in 0..frames as usize {
                let (l, r) = (l.add(i * stride), r.add(i * stride));
                let (x, y) = stage.pair(($read)(*l), ($read)(*r));
                *l = ($write)(x);
                *r = ($write)(y);
            }
        }};
    }
    match bits {
        32 => process!(f32, |x| x, |x| x),
        16 => process!(i16, |x| x as f32 / 32768., |x: f32| (x * 32768.).round()
            as i16),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spatial_adds_audible_width_without_moving_the_center() {
        for rate in [44100., 48000., 96000.] {
            let mut stage = Stage::new(rate);
            let mut center = 0.;
            let mut spread = 0.;
            for i in 0..rate as usize {
                let t = std::f32::consts::TAU * i as f32 / rate as f32;
                let x = 0.1 * ((t * 591.).sin() + (t * 1367.).sin() + (t * 2753.).sin());
                let (l, r) = stage.pair(x, x);
                assert!((l + r - 1.84 * x).abs() < 1e-6);
                center += (l + r).powi(2);
                spread += (l - r).powi(2);
            }
            let db = 10. * (spread / center).log10();
            assert!((-13.0..-3.0).contains(&db), "side/mid at {rate} Hz: {db} dB");
        }
    }

    #[test]
    fn spatial_center_and_silence_survive_speaker_fold_down() {
        for rate in [44100., 48000., 96000.] {
            let mut s = Stage::new(rate);
            let mut side = 0f32;
            for i in 0..(rate as usize / 4) {
                let x = if i == 0 { 0.5 } else { 0. };
                let (l, r) = s.pair(x, x);
                assert!((l + r - 1.84 * x).abs() < 1e-6);
                if i > rate as usize / 8 {
                    assert!(l.abs() + r.abs() < 1e-6)
                }
                side += (l - r).abs();
            }
            assert!(side > 0.15);
            for i in 0..rate as usize {
                let x = (std::f32::consts::TAU * 60. * i as f32 / rate as f32).sin();
                let (l, r) = s.pair(x, x);
                if i > rate as usize / 8 {
                    assert!((l - r).abs() < 0.002);
                }
            }
        }
    }
    #[test]
    fn spatial_layouts_match_and_loud_material_is_bounded() {
        let mut a = Stage::new(48000.);
        let mut b = Stage::new(48000.);
        let mut l = [i16::MAX; 1024];
        let mut r = [i16::MIN; 1024];
        let mut stereo = [0i16; 2048];
        for pair in stereo.chunks_exact_mut(2) {
            pair.copy_from_slice(&[l[0], r[0]]);
        }
        unsafe {
            nw_stage_render(
                &mut a,
                l.as_mut_ptr().cast(),
                r.as_mut_ptr().cast(),
                1024,
                16,
            );
            nw_stage_render(
                &mut b,
                stereo.as_mut_ptr().cast(),
                std::ptr::null_mut(),
                1024,
                16,
            );
        }
        for i in 0..1024 {
            assert_eq!([l[i], r[i]], stereo[2 * i..2 * i + 2]);
            assert!(l[i].abs() < 32000 && r[i].abs() < 32000);
        }
        assert!(nw_stage_create(f64::NAN).is_null());
        let mut samples = [f32::NAN, 0.2];
        unsafe {
            nw_stage_render(
                &mut a,
                samples.as_mut_ptr().cast(),
                std::ptr::null_mut(),
                1,
                32,
            );
        }
        assert!(samples.iter().all(|v| v.is_finite() && v.abs() <= 0.971));
    }
}

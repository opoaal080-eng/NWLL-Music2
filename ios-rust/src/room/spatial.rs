//! Small virtual stereo stage for routes without Apple's headphone renderer.
//! No feedback or synthetic ambience. All delay storage is per playback graph.
use super::{Line, PeakGuard, SendFilter};

pub struct Stage {
    middle: SendFilter,
    side: SendFilter,
    shadow: Line,
    left: Line,
    right: Line,
    pole: f32,
    peak: PeakGuard,
}
impl Stage {
    fn new(rate: f64) -> Self {
        let delay = |ms: f64| Line::new((rate * ms / 1000.).round() as usize);
        Self {
            middle: SendFilter::new(rate, 310.),
            side: SendFilter::new(rate, 205.),
            shadow: delay(0.33),
            left: delay(6.7),
            right: delay(10.9),
            pole: (1. - (-std::f64::consts::TAU * 4100. / rate).exp()) as f32,
            peak: PeakGuard::new(rate),
        }
    }

    fn pair(&mut self, l: f32, r: f32) -> (f32, f32) {
        let clean = |x: f32| if x.is_finite() { x.clamp(-8., 8.) } else { 0. };
        let (l, r) = (clean(l), clean(r));
        let m = self.middle.process(0.5 * (l + r));
        let s = self.side.process(0.5 * (l - r));
        // A short, low-passed opposite-ear arrival plus asymmetric first
        // reflections. Add only to the difference channel to keep the center
        // stable when speakers sum to mono. Leave the low end alone.
        let far = self.shadow.read(self.pole);
        let a = self.left.read(self.pole);
        let b = self.right.read(self.pole);
        self.shadow.write(s);
        self.left.write(m + s);
        self.right.write(m - s);
        let wider = 0.25 * s - 0.16 * far + 0.17 * a - 0.15 * b;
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

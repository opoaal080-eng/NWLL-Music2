//! Onset detection only. The detector stores running energies, never audio.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Standard,
    Active,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Стандартный",
            Self::Active => "Активный",
        }
    }
    pub fn pulse_ms(self) -> u64 {
        match self {
            Self::Standard => 78,
            Self::Active => 48,
        }
    }
    fn interval_ms(self) -> u128 {
        match self {
            Self::Standard => 520,
            Self::Active => 360,
        }
    }
}

#[derive(Default)]
pub struct Onset {
    average: f32,
    previous: f32,
    age: f32,
}
impl Onset {
    // Each input is a short window of low-frequency power with a small
    // broadband contribution. Compare to both the floor and the last window.
    pub fn hit(&mut self, power: f32, seconds: f32, mode: Mode) -> bool {
        if !power.is_finite() || !(0.0..=1.0).contains(&seconds) {
            return false;
        }
        let power = power.max(0.);
        // Keep the silence floor in both modes. Active also catches
        // percussion between kick drums, but never pulses on a timer.
        let (floor, rise) = match mode {
            Mode::Standard => (1.85, 1.45),
            Mode::Active => (1.35, 1.22),
        };
        let hit = self.age >= 0.1
            && power > 0.00006
            && power > self.average * floor
            && power > self.previous * rise;
        if self.age == 0. {
            self.average = power;
        } else {
            self.average += (power - self.average) * (seconds * 3.2).min(1.);
        }
        self.age = (self.age + seconds).min(1.);
        self.previous = power;
        hit
    }
}

// One gate per physical lamp, shared across tracks, seeks and playback graphs.
#[derive(Default)]
pub struct Gate(Option<std::time::Instant>);
impl Gate {
    pub fn allow(&mut self, now: std::time::Instant, mode: Mode) -> bool {
        if self.0.is_some_and(|last| {
            now.saturating_duration_since(last).as_millis() < mode.interval_ms()
        }) {
            return false;
        }
        self.0 = Some(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quiet_and_sustained_audio_do_not_flash() {
        let mut d = Onset::default();
        for _ in 0..200 {
            assert!(!d.hit(0., 0.02, Mode::Standard));
        }
        assert!(d.hit(0.1, 0.02, Mode::Standard));
        for _ in 0..200 {
            assert!(!d.hit(0.1, 0.02, Mode::Standard));
        }
        assert!(!d.hit(f32::NAN, 0.02, Mode::Standard));
        for _ in 0..200 {
            assert!(!d.hit(0., 0.02, Mode::Standard));
        }
        assert!(d.hit(0.08, 0.02, Mode::Standard));
    }
    #[test]
    fn rapid_hits_are_rate_limited_by_wall_time() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let mut gate = Gate::default();
        let hits = (0..1000)
            .filter(|ms| gate.allow(now + Duration::from_millis(*ms), Mode::Standard))
            .count();
        assert_eq!(hits, 2);
    }

    #[test]
    fn active_catches_secondary_accents_but_ignores_silence_and_sustained_notes() {
        for mode in [Mode::Standard, Mode::Active] {
            let mut onset = Onset::default();
            for level in [0., 0.00002] {
                for _ in 0..50 {
                    assert!(!onset.hit(level, 0.02, mode));
                }
            }
            assert!(onset.hit(0.1, 0.02, mode));
            for _ in 0..100 {
                assert!(!onset.hit(0.1, 0.02, mode));
            }
            assert_eq!(onset.hit(0.15, 0.02, mode), mode == Mode::Active);
        }
    }

    #[test]
    fn active_tracks_fast_beats_without_bypassing_the_shared_limit() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let mut gate = Gate::default();
        for ms in 0..3000 {
            let mode = if ms == 0 {
                Mode::Standard
            } else {
                Mode::Active
            };
            assert_eq!(
                gate.allow(now + Duration::from_millis(ms), mode),
                ms % 360 == 0
            );
        }
        assert!(Mode::Active.pulse_ms() < Mode::Standard.pulse_ms());
    }
}

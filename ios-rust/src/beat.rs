//! Onset detection only. The detector stores running energies, never audio.
#[derive(Default)]
pub struct Onset {
    average: f32,
    previous: f32,
    age: f32,
}
impl Onset {
    // Each input is a short window of low-frequency power with a small
    // broadband contribution. Compare to both the floor and the last window.
    pub fn hit(&mut self, power: f32, seconds: f32) -> bool {
        if !power.is_finite() || !(0.0..=1.0).contains(&seconds) {
            return false;
        }
        let power = power.max(0.);
        let hit = self.age >= 0.1
            && power > 0.00006
            && power > self.average * 1.85
            && power > self.previous * 1.45;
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
    pub fn allow(&mut self, now: std::time::Instant) -> bool {
        if self
            .0
            .is_some_and(|last| now.saturating_duration_since(last).as_millis() < 520)
        {
            return false;
        }
        self.0 = Some(now);
        true
    }
}
pub const PULSE_MS: u64 = 78;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quiet_and_sustained_audio_do_not_flash() {
        let mut d = Onset::default();
        for _ in 0..200 {
            assert!(!d.hit(0., 0.02));
        }
        assert!(d.hit(0.1, 0.02));
        for _ in 0..200 {
            assert!(!d.hit(0.1, 0.02));
        }
        assert!(!d.hit(f32::NAN, 0.02));
        for _ in 0..200 {
            assert!(!d.hit(0., 0.02));
        }
        assert!(d.hit(0.08, 0.02));
    }
    #[test]
    fn rapid_hits_are_rate_limited_by_wall_time() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let mut gate = Gate::default();
        let hits = (0..1000)
            .filter(|ms| gate.allow(now + Duration::from_millis(*ms)))
            .count();
        assert_eq!(hits, 2);
    }
}

//! Android may initially expose the duration of a single fragment. Use
//! seconds throughout, including the value used by the lock-screen player.
use music::library::Track;

use std::time::Instant;

/// A stream can start with a non-zero presentation timestamp. Learn an
/// origin only at a fresh start, never from time spent loading or seeking.
#[derive(Default)]
pub struct Clock {
    started: Option<Instant>,
    origin: f64,
}

impl Clock {
    pub fn start(position: f64, now: Instant) -> Self {
        Self {
            started: (position == 0.).then_some(now),
            origin: 0.,
        }
    }

    pub fn sample(&mut self, raw: f64, now: Instant) -> f64 {
        if let Some(started) = self.started {
            let elapsed = now.saturating_duration_since(started).as_secs_f64();
            // The first polls can be zero while the decoder is buffering.
            // A timestamp well ahead of all possible audible time is not
            // progress. Use that first frame as the stream's zero.
            if raw > elapsed + 2. {
                self.origin = raw;
                self.started = None;
            } else if raw >= 1. {
                self.started = None;
            }
        }
        // Some devices report one stale timestamp before settling at zero.
        if raw < self.origin - 0.5 {
            self.origin = 0.;
        }
        (raw - self.origin).max(0.)
    }

    pub fn seek(&mut self, seconds: f64) -> i32 {
        self.started = None;
        ((seconds + self.origin) * 1000.).round() as i32
    }

    pub fn length(&self, measured: f64, catalog: f64) -> f64 {
        // Only subtract a PTS offset from an absolute end timestamp when
        // the catalogue independently confirms the resulting length.
        if self.origin > 0. && catalog > 0. && (measured - self.origin - catalog).abs() < 1. {
            catalog
        } else {
            measured
        }
    }
}

pub fn catalog(track: Option<&Track>) -> f64 {
    let Some(t) = track else { return 0. };
    let seconds = ["duration_ms", "durationMs"]
        .iter()
        .find_map(|k| {
            t.metadata
                .get(*k)?
                .as_f64()
                .filter(|n| n.is_finite() && *n > 0.)
        })
        .map(|ms| ms / 1000.)
        .or(t.duration)
        .filter(|n| n.is_finite() && *n > 0.)
        .unwrap_or_default();
    // Some upstream track records carry milliseconds in the duration field.
    if seconds >= 86400. {
        seconds / 1000.
    } else {
        seconds
    }
}

// Ignore normal differences between encoders and rounded catalogue times.
// A genuine short song is fine; only compare estimates for the same track.
pub fn fragment(seconds: f64, expected: f64) -> bool {
    seconds > 0. && expected - seconds >= 6. && seconds < expected * 0.8
}

pub fn duration(measured: f64, expected: f64, position: f64) -> f64 {
    let usable = |n: f64| n.is_finite() && n > 0. && position <= n + 0.5;
    if usable(measured) && !fragment(measured, expected) {
        measured
    } else if usable(expected) {
        expected
    } else {
        0.
    }
}

pub fn remaining(duration: f64, position: f64) -> String {
    if duration <= 0. {
        return "–:––".into();
    }
    let seconds = (duration - position).ceil();
    if seconds <= 0. {
        "0:00".into()
    } else {
        format!("−{}", music::playback::clock(seconds))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn decoder_start_timestamp_is_not_played_time() {
        let start = Instant::now();
        let mut clock = Clock::start(0., start);
        assert_eq!(clock.sample(0., start), 0.);
        assert_eq!(clock.sample(10., start + Duration::from_millis(250)), 0.);
        assert_eq!(clock.sample(17., start + Duration::from_secs(7)), 7.);
        assert_eq!(clock.length(190., 180.), 180.);
        assert_eq!(clock.length(180., 180.), 180.);
        assert_eq!(clock.seek(35.), 45000);
        assert_eq!(clock.sample(45.25, start + Duration::from_secs(8)), 35.25);
        assert_eq!(clock.seek(0.), 10000);
    }

    #[test]
    fn real_seeks_late_polls_and_transient_offsets_are_not_rebased() {
        let t = Instant::now();
        let mut clock = Clock::start(0., t);
        assert_eq!(clock.seek(10.), 10000);
        assert_eq!(clock.sample(10., t), 10.);
        assert_eq!(Clock::start(10., t).sample(10., t), 10.);
        assert_eq!(
            Clock::start(0., t).sample(10., t + Duration::from_secs(10)),
            10.
        );
        let mut clock = Clock::start(0., t);
        assert_eq!(clock.sample(10., t), 0.);
        assert_eq!(clock.sample(0.25, t + Duration::from_millis(250)), 0.25);
        assert_eq!(clock.seek(12.), 12000);
    }

    #[test]
    fn fragment_does_not_finish_the_clock_or_trigger_a_fade() {
        for t in [0., 16., 17., 18., 88.] {
            assert_eq!(duration(17., 185., t), 185.);
        }
        let d = duration(17., 185., 17.);
        assert_eq!(remaining(d, 17.), "−2:48");
        assert!(music::playback::fraction(17., d) < 0.1);
        assert_eq!(duration(185.4, 185., 18.), 185.4);
        assert!(fragment(17., 185.));
        assert!(!fragment(16.99, 17.));
        assert!(!fragment(0., 185.));
    }
    #[test]
    fn short_songs_and_unknown_lengths_are_not_fabricated() {
        assert_eq!(duration(17., 17., 16.8), 17.);
        assert_eq!(remaining(17., 16.9), "−0:01");
        assert_eq!(remaining(17., 17.), "0:00");
        assert_eq!(duration(17., 0., 18.), 0.);
        assert_eq!(remaining(0., 18.), "–:––");
        assert_eq!(duration(0., 213., 15.), 213.);
        assert_eq!(duration(176., 17., 15.), 176.);
        assert_eq!(duration(f64::NAN, 0., 0.), 0.);
    }
    #[test]
    fn reads_millisecond_metadata_in_seconds() {
        let t = Track {
            metadata: serde_json::from_value(serde_json::json!({"duration_ms":185400})).unwrap(),
            ..Default::default()
        };
        assert_eq!(catalog(Some(&t)), 185.4);
        assert_eq!(
            catalog(Some(&Track {
                duration: Some(185400.),
                ..Default::default()
            })),
            185.4
        );
    }
}

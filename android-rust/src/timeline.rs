//! Android may initially expose the duration of a single fragment. Use
//! seconds throughout, including the value used by the lock-screen player.
use music::library::Track;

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

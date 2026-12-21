//! Apply the same queue rules for preloading and for the final switch.
use music::playback::Queue;

// Early preparation follows Next, including during repeat-one. Only the
// automatic transition window may arm a repeat of the current song.
pub fn target(q: &Queue, seed: usize, automatic: bool) -> Option<&str> {
    if automatic && (q.remaining > 1 || (q.repeat == 2 && !q.wave)) {
        q.current()
    } else {
        q.next_index(seed)
            .and_then(|i| q.ids.get(i))
            .map(String::as_str)
    }
}

pub fn ready_for_skip(
    position: f64,
    duration: f64,
    fraction: f64,
    waiting: bool,
    buffer: u8,
) -> bool {
    if waiting || position <= 0. || !position.is_finite() {
        return false;
    }
    if fraction >= 1. {
        return true;
    }
    // MediaPlayer may omit buffering callbacks. Wait for steady progress
    // instead of competing with the very first packets of the current song.
    if fraction <= 0. || duration <= 0. {
        return position >= 1.;
    }
    music::stream::can_prepare(fraction * duration - position, duration - position, buffer)
}

pub fn gains(seconds: f64, duration: f64) -> (f32, f32) {
    let fraction = if duration <= 0. {
        1.
    } else {
        (seconds / duration).clamp(0., 1.) as f32
    };
    (1. - fraction, fraction)
}

pub fn buffer_fraction(percent: i32) -> f64 {
    percent.clamp(0, 100) as f64 / 100.
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefetch_matches_actual_next_even_after_edits() {
        let mut q = Queue::default();
        q.start(&["a".into(), "b".into(), "c".into()], 1, false);
        for mode in 0..7 {
            let mut queue = q.clone();
            match mode {
                0 => queue.repeat = 2,
                1 => queue.set_count(3),
                2 => queue.cycle_shuffle(),
                3 => {
                    queue.cycle_shuffle();
                    queue.cycle_shuffle();
                }
                4 => {
                    queue.select(2);
                    queue.repeat = 1;
                }
                5 => {
                    queue.insert("manual", true);
                }
                _ => queue.select(2),
            }
            for seed in 0..8 {
                let mut actual = queue.clone();
                let next = actual
                    .advance(true, seed)
                    .then(|| actual.current().unwrap());
                assert_eq!(target(&queue, seed, true), next);
                let mut manual = queue.clone();
                let skip = manual
                    .advance(false, seed)
                    .then(|| manual.current().unwrap());
                assert_eq!(target(&queue, seed, false), skip);
            }
        }
    }
    #[test]
    fn prepare_early_but_never_compete_with_an_empty_or_stalled_buffer() {
        assert!(ready_for_skip(0.25, 300., 0.12, false, 0));
        assert!(ready_for_skip(1., 300., 0., false, 0));
        assert!(!ready_for_skip(0.25, 300., 0., false, 0));
        assert!(!ready_for_skip(1., 300., 0.01, false, 0));
        assert!(!ready_for_skip(1., 300., 1., true, 0));
    }
    #[test]
    fn fade_has_stable_endpoints_and_no_volume_jump() {
        assert_eq!(gains(0., 0.), (0., 1.));
        assert_eq!(gains(0., 5.), (1., 0.));
        assert_eq!(gains(2.5, 5.), (0.5, 0.5));
        assert_eq!(gains(6., 5.), (0., 1.));
    }
    #[test]
    fn buffering_respects_playhead_and_bounds() {
        use music::stream::BufferDisplay;
        let display = |p, n| BufferDisplay::new(p, 200., buffer_fraction(n) * 200., true);
        assert!(display(90., 30).show_shimmer());
        assert_eq!(display(50., 40).fraction, 0.4);
        assert_eq!(display(5., 114).fraction, 1.);
        assert_eq!(display(1., -5).fraction, 0.);
    }
}

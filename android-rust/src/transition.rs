//! Apply the same queue rules for preloading and for the final switch.
use music::playback::Queue;

pub fn upcoming(q: &Queue, seed: usize) -> Option<&str> {
    if q.remaining > 1 || (q.repeat == 2 && !q.wave) {
        q.current()
    } else {
        q.next_index(seed)
            .and_then(|i| q.ids.get(i))
            .map(String::as_str)
    }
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
                assert_eq!(upcoming(&queue, seed), next);
            }
        }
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

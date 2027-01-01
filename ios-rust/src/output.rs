//! A stopped playhead with playable data is different from an empty network buffer.
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    Keep,
    Pause,
    Reconnect,
}

// AVPlayerItem audio taps can stall on a Bluetooth route. Render all
// requested effects in the file graph instead, even for room-only mixes.
pub fn file_effects(bluetooth: bool, tap_unavailable: bool) -> bool {
    bluetooth || tap_unavailable
}

pub fn route_change(reason: usize, was_bluetooth: bool, bluetooth: bool) -> Change {
    // AVAudioSessionRouteChangeReasonOldDeviceUnavailable can also arrive
    // during a handoff, after iOS has already selected the next speaker.
    if reason == 2 && !bluetooth {
        Change::Pause
    } else if bluetooth && (!was_bluetooth || matches!(reason, 1 | 2 | 4)) {
        Change::Reconnect
    } else {
        Change::Keep
    }
}

#[derive(Default)]
pub struct BluetoothWatch {
    since: Option<Instant>,
    attempts: u8,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Wait,
    Resume,
    Rebuild,
    Stop,
}

impl BluetoothWatch {
    pub fn poll(&mut self, now: Instant, advancing: bool, playable: bool) -> Step {
        if advancing {
            *self = Self::default();
            return Step::Wait;
        }
        if !playable {
            // Let the normal stream monitor handle loading, including the
            // initial wait on a replacement item. Don't refund attempts.
            self.since = None;
            return Step::Wait;
        }
        let since = *self.since.get_or_insert(now);
        let delay = if self.attempts == 0 { 2 } else { 4 };
        if now.saturating_duration_since(since) < Duration::from_secs(delay) {
            return Step::Wait;
        }
        self.since = Some(now);
        self.attempts = self.attempts.saturating_add(1);
        match self.attempts {
            1 => Step::Resume,
            2 => Step::Rebuild,
            _ => Step::Stop,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bluetooth_uses_the_graph_before_the_first_sample_and_after_handoff() {
        assert!(file_effects(true, false));
        assert!(file_effects(true, true));
        assert!(!file_effects(false, false));
        assert!(file_effects(false, true));
    }
    #[test]
    fn handoff_does_not_pause_or_loop_on_session_notifications() {
        assert_eq!(route_change(2, false, true), Change::Reconnect);
        assert_eq!(route_change(1, true, true), Change::Reconnect);
        assert_eq!(route_change(8, false, true), Change::Reconnect);
        assert_eq!(route_change(3, true, true), Change::Keep);
        assert_eq!(route_change(8, true, true), Change::Keep);
        assert_eq!(route_change(2, true, false), Change::Pause);
        assert_eq!(route_change(2, false, false), Change::Pause);
    }
    #[test]
    fn loaded_stall_tries_resume_before_one_rebuild() {
        let start = Instant::now();
        let mut b = BluetoothWatch::default();
        let mut tick =
            |seconds, playing, data| b.poll(start + Duration::from_secs(seconds), playing, data);
        assert_eq!(tick(0, false, true), Step::Wait);
        assert_eq!(tick(1, false, true), Step::Wait);
        assert_eq!(tick(2, false, true), Step::Resume);
        assert_eq!(tick(5, false, true), Step::Wait);
        assert_eq!(tick(6, false, true), Step::Rebuild);
        assert_eq!(tick(7, false, false), Step::Wait);
        assert_eq!(tick(12, false, true), Step::Wait);
        assert_eq!(tick(16, false, true), Step::Stop);
    }
    #[test]
    fn empty_buffer_never_triggers_output_recovery_and_progress_rearms_it() {
        let t = Instant::now();
        let mut b = BluetoothWatch::default();
        for n in 0..60 {
            assert_eq!(b.poll(t + Duration::from_secs(n), false, false), Step::Wait);
        }
        for n in [60, 65] {
            let at = t + Duration::from_secs(n);
            assert_eq!(b.poll(at, false, true), Step::Wait);
            assert_eq!(
                b.poll(at + Duration::from_secs(2), false, true),
                Step::Resume
            );
            assert_eq!(b.poll(at + Duration::from_secs(3), true, true), Step::Wait);
        }
    }
}

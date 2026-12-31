//! MediaPlayer exposes one auxiliary bus per audio session. Use short
//! reflections for normal tracks even when a vendor virtualizer reports
//! success. A custom track room keeps that bus and its own decay.
use music::dsp::{RoomKind, RoomMix};

#[derive(Clone, Copy, PartialEq, Default)]
pub(crate) struct Stage {
    pub enabled: bool,
    pub virtualized: bool,
}

impl Stage {
    pub fn short(self, room: RoomMix) -> bool {
        self.enabled && room.depth == 0.
    }

    pub fn send(self, room: RoomMix) -> f32 {
        if self.short(room) {
            return if self.virtualized { 0.46 } else { 0.64 };
        }
        let base = room.depth as f32
            * match room.kind {
                RoomKind::Acoustic => 0.0075,
                RoomKind::Concert => 0.0095,
            };
        // A speaker route may reject Virtualizer. Make the switch audible
        // through the existing room, without stacking two reverbs.
        if self.enabled && !self.virtualized {
            (base * 1.28).min(0.78)
        } else {
            base
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spatial_returns_are_present_with_or_without_a_vendor_insert() {
        let off = Stage::default();
        let speaker = Stage {
            enabled: true,
            virtualized: false,
        };
        let phones = Stage {
            enabled: true,
            virtualized: true,
        };
        let dry = RoomMix::default();
        assert_eq!(off.send(dry), 0.);
        assert!(phones.short(dry) && speaker.short(dry));
        assert!(speaker.send(dry) > phones.send(dry) && phones.send(dry) > 0.4);
        for kind in [RoomKind::Acoustic, RoomKind::Concert] {
            for depth in [1., 45., 60., 70.] {
                let room = RoomMix { kind, depth };
                assert!(!phones.short(room) && !speaker.short(room));
                assert_eq!(phones.send(room), off.send(room));
                assert!(speaker.send(room) > off.send(room));
                assert!(speaker.send(room) <= 0.78);
            }
        }
    }
}

// Visualizer packs real and imaginary values in signed byte pairs.
// Skip the DC and Nyquist pair and weight the kick range most heavily.
pub(crate) fn beat_power(data: &[i8; 1024], rate: f32) -> f32 {
    if !(8000.0..=192000.0).contains(&rate) {
        return 0.;
    }
    let mut power = 0.;
    for (bin, pair) in data.chunks_exact(2).enumerate().skip(1) {
        let hz = bin as f32 * rate / 1024.;
        if hz > 2600. {
            break;
        }
        if hz < 25. {
            continue;
        }
        let weight = if hz <= 205. { 1. } else { 0.08 };
        power += weight * ((pair[0] as f32).powi(2) + (pair[1] as f32).powi(2));
    }
    power / (128. * 128.)
}

#[test]
fn meter_rejects_dc_and_detects_bass_hits() {
    let mut fft = [0; 1024];
    fft[0] = 100;
    fft[1] = -80;
    let mut d = music::beat::Onset::default();
    for _ in 0..15 {
        assert!(!d.hit(beat_power(&fft, 48000.), 0.032, music::beat::Mode::Standard));
    }
    fft[4] = 18;
    assert!(d.hit(beat_power(&fft, 48000.), 0.032, music::beat::Mode::Standard));
    assert!(!d.hit(beat_power(&fft, 48000.), 0.032, music::beat::Mode::Standard));
}

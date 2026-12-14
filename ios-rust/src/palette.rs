//! NightwellArtworkPalette and NightwellArtworkEdgeGlow. Components are sRGB.
pub const SIDE: usize = 72;
pub type Rgb = [f64; 3];
pub type Palette = [Rgb; 2];
pub const FALLBACK: Palette = [[0.48, 0.24, 0.53], [0.19, 0.38, 0.54]];
#[derive(Default, Clone, Copy)]
struct Bucket {
    weight: f64,
    sum: Rgb,
}
impl Bucket {
    fn add(&mut self, rgb: Rgb, weight: f64) {
        self.weight += weight;
        for (sum, component) in self.sum.iter_mut().zip(rgb) {
            *sum += weight * component
        }
    }
    fn usable(self) -> Rgb {
        let avg = self.sum.map(|c| c / self.weight.max(0.00001));
        let peak = avg.into_iter().fold(0., f64::max);
        if peak < 0.0001 {
            return [0.16; 3];
        }
        avg.map(|c| c * peak.clamp(0.25, 0.86) / peak)
    }
}
pub fn extract(pixels: &[u8]) -> Option<Palette> {
    if pixels.len() != SIDE * SIDE * 4 {
        return None;
    }
    const N: usize = 48;
    let mut bins = [Bucket::default(); N];
    let mut neutral = Bucket::default();
    for (i, p) in pixels.as_chunks::<4>().0.iter().enumerate() {
        if p[3] < 179 {
            continue;
        }
        let rgb = [p[0], p[1], p[2]].map(|v| f64::from(v) / 255.);
        let [r, g, b] = rgb;
        let high = r.max(g).max(b);
        let chroma = high - r.min(g).min(b);
        let delta = |x: usize| (x as f64 + 0.5) / SIDE as f64 - 0.5;
        let weight = 1.12 - 0.16 * (delta(i % SIDE).hypot(delta(i / SIDE)) / 0.7072).min(1.);
        neutral.add(
            rgb,
            weight * if high > 0.06 && high < 0.96 { 1. } else { 0.3 },
        );
        if high <= 0.11 || high >= 0.96 || chroma <= 0.045 || chroma / high <= 0.13 {
            continue;
        }
        let hue = if high == r {
            (g - b) / chroma
        } else if high == g {
            (b - r) / chroma + 2.
        } else {
            (r - g) / chroma + 4.
        };
        let index = ((hue / 6.).rem_euclid(1.) * N as f64) as usize;
        bins[index.min(N - 1)].add(
            rgb,
            weight * (0.72 + 0.55 * chroma / high) * (1. - 0.32 * (high - 0.58).abs()),
        );
    }
    if neutral.weight == 0. {
        return None;
    }
    let mut clusters = std::array::from_fn::<_, N, _>(|i| {
        let mut group = bins[i];
        for other in [bins[(i + N - 1) % N], bins[(i + 1) % N]] {
            group.weight += 0.82 * other.weight;
            for (s, c) in group.sum.iter_mut().zip(other.sum) {
                *s += 0.82 * c
            }
        }
        (i, group)
    });
    clusters.sort_by(|a, b| b.1.weight.total_cmp(&a.1.weight));
    let (index, best) = clusters[0];
    if best.weight == 0. {
        let p = neutral.usable();
        return Some([p, p.map(|c| c * 0.68)]);
    }
    let p = best.usable();
    let second = clusters
        .iter()
        .find(|(j, b)| {
            let d = index.abs_diff(*j);
            d.min(N - d) >= 5 && b.weight >= best.weight * 0.16
        })
        .map_or_else(|| p.map(|c| c * 0.66), |(_, b)| b.usable());
    Some([p, second])
}

/// One monotonic clock for all six lights, independent of track and playback state.
#[derive(Default)]
pub struct OrbitClock {
    start: Option<std::time::Instant>,
    paused: Option<std::time::Instant>,
}
impl OrbitClock {
    pub const PERIOD: f64 = 1. / 0.085;
    pub fn phase(&mut self, now: std::time::Instant) -> f64 {
        let time = self.paused.unwrap_or(now);
        let start = *self.start.get_or_insert(time);
        (time.duration_since(start).as_secs_f64() / Self::PERIOD).fract()
    }
    pub fn pause(&mut self, now: std::time::Instant) {
        self.paused.get_or_insert(now);
    }
    pub fn resume(&mut self, now: std::time::Instant) -> bool {
        let Some(paused) = self.paused.take() else {
            return false;
        };
        if let Some(start) = &mut self.start {
            *start += now.duration_since(paused);
        }
        true
    }
    pub fn paused(&self) -> bool {
        self.paused.is_some()
    }
}

/// A missing animation can be restored immediately. Allow two consecutive
/// stationary samples before treating an installed animation as stalled.
#[derive(Default)]
pub struct OrbitProbe {
    last: Option<[f64; 2]>,
    stationary: bool,
}
impl OrbitProbe {
    pub fn needs_restart(&mut self, installed: bool, position: Option<[f64; 2]>) -> bool {
        let unchanged = position == self.last;
        let restart = !installed || (unchanged && self.stationary);
        self.last = if restart { None } else { position };
        self.stationary = !restart && unchanged;
        restart
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Perimeter,
    Top,
    Bottom,
}
pub struct Light {
    pub center: [f64; 2],
    pub radius: f64,
    pub opacity: f64,
    pub tint: usize,
}
impl Placement {
    pub fn animated(self, reduced: bool) -> bool {
        self == Self::Perimeter && !reduced
    }

    pub fn count(self) -> usize {
        if self == Self::Perimeter {
            8
        } else {
            4
        }
    }
    pub fn light(self, i: usize, w: f64, h: f64, phase: f64, reduced: bool) -> Light {
        let short = w.min(h);
        if self == Self::Perimeter {
            if i >= 6 {
                return Light {
                    center: [if i == 6 { 0. } else { w }, h * 0.5],
                    radius: short * 0.78,
                    opacity: 0.19,
                    tint: 0,
                };
            }
            let phase = if reduced { 0. } else { phase };
            let d = (phase + i as f64 / 6.).rem_euclid(1.) * 2. * (w + h);
            let center = if d < w {
                [d, 0.]
            } else if d < w + h {
                [w, d - w]
            } else if d < 2. * w + h {
                [2. * w + h - d, h]
            } else {
                [0., 2. * (w + h) - d]
            };
            return Light {
                center,
                radius: short * 0.96,
                opacity: 0.46,
                tint: i % 2,
            };
        }
        // The static edge lights stay in the same place across redraws and track changes.
        let (y, inner) = if self == Self::Top {
            (0., h * 0.12)
        } else {
            (h, h * 0.88)
        };
        let (center, radius, opacity) = match i {
            0 => ([w * 0.5, y], w.max(h) * 0.55, 0.30),
            1 => ([short * 0.12, inner], short * 0.72, 0.57),
            2 => ([w - short * 0.12, inner], short * 0.72, 0.48),
            _ => ([w * 0.5, y], short * 0.64, 0.42),
        };
        Light {
            center,
            radius,
            opacity,
            tint: usize::from(i == 2),
        }
    }
}

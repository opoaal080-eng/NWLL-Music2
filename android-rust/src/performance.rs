//! Scheduling and artwork policy, independent of the Android looper.
pub fn interval_ms(
    visible: bool,
    touch: bool,
    transition: bool,
    loading: bool,
    playing: bool,
) -> i64 {
    match () {
        _ if visible && touch => 16,
        _ if transition => 33,
        _ if visible && loading => 66,
        _ if visible => 125,
        _ if playing || loading => 250,
        _ => 1000,
    }
}

pub const SMALL: i32 = 184;
pub const SHELF: i32 = 384;
pub const LARGE: i32 = 960;
pub fn cover_size(width: f64, current: bool) -> i32 {
    if current || width > 195. {
        LARGE
    } else if width > 72. {
        SHELF
    } else {
        SMALL
    }
}

pub fn art_palette(argb: &[i32]) -> Option<music::palette::Palette> {
    let rgba: Vec<_> = argb
        .iter()
        .flat_map(|x| x.rotate_left(8).to_be_bytes())
        .collect();
    music::palette::extract(&rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_background_has_no_frame_timer() {
        assert_eq!(interval_ms(false, false, false, false, false), 1000);
        assert_eq!(interval_ms(false, false, false, false, true), 250);
        assert_eq!(interval_ms(false, false, true, false, true), 33);
        assert_eq!(interval_ms(true, true, false, false, true), 16);
    }
    #[test]
    fn artwork_drives_both_lights_without_metadata() {
        let n = music::palette::SIDE.pow(2);
        let gold = art_palette(&vec![0xffca862du32 as i32; n]).unwrap();
        let green = art_palette(&vec![0xff20b86eu32 as i32; n]).unwrap();
        assert!(gold.iter().all(|[r, g, b]| r > g && g > b));
        assert!(green.iter().all(|[r, g, b]| g > r && g > b));
        assert_eq!(art_palette(&vec![0; n]), None);
    }
    #[test]
    fn grid_uses_thumbnails_and_player_gets_full_resolution() {
        assert_eq!(cover_size(44., false), SMALL);
        assert_eq!(cover_size(145., false), SHELF);
        assert_eq!(cover_size(44., true), LARGE);
    }
}

use music::palette::Palette;

/// Start a new fade at the visible colour, even when skipping rapidly.
#[derive(Default)]
pub struct PaletteBlend(Option<(Palette, Palette, std::time::Instant)>);
impl PaletteBlend {
    /// Keep requesting frames until the final colour has actually been painted,
    /// including when artwork arrives after playback was paused.
    pub fn changing(&self) -> bool {
        self.0.is_some_and(|(from, to, _)| from != to)
    }

    pub fn sample(&mut self, next: Palette, now: std::time::Instant) -> Palette {
        let (from, to, start) = *self.0.get_or_insert((next, next, now));
        let t = (now.saturating_duration_since(start).as_secs_f64() / 0.55).min(1.);
        if t >= 1. {
            self.0 = Some((to, next, now));
            return to;
        }
        let t = t * t * (3. - 2. * t);
        let visible = std::array::from_fn(|i| {
            std::array::from_fn(|j| from[i][j] + (to[i][j] - from[i][j]) * t)
        });
        if next != to {
            self.0 = Some((visible, next, now));
        }
        visible
    }
}
#[test]
fn paused_home_only_needs_frames_until_the_cover_fades_in() {
    let start = std::time::Instant::now();
    let mut blend = PaletteBlend::default();
    let cover = [[0.35, 0.1, 0.4]; 2];
    blend.sample([[1.; 3]; 2], start);
    assert!(!blend.changing());
    blend.sample(cover, start);
    assert!(blend.changing());
    let end = start + std::time::Duration::from_millis(560);
    assert_eq!(blend.sample(cover, end), cover);
    assert!(!blend.changing());
    assert_eq!(interval_ms(true, false, blend.changing(), false, false), 125);
}
#[test]
fn rapid_skips_do_not_jump_to_a_new_palette() {
    let now = std::time::Instant::now();
    let mut blend = PaletteBlend::default();
    let dark = [[0.; 3]; 2];
    let white = [[1.; 3]; 2];
    assert_eq!(blend.sample(dark, now), dark);
    assert_eq!(blend.sample(white, now), dark);
    assert_eq!(
        blend.sample(dark, now + std::time::Duration::from_millis(275)),
        [[0.5; 3]; 2]
    );
    assert_eq!(
        blend.sample(dark, now + std::time::Duration::from_secs(1)),
        dark
    );
}

use std::{
    collections::HashMap,
    sync::{Arc, Weak},
    time::Instant,
};

/// Ease to the chosen home boundary without rounding to a display frame.
pub fn home_snap(from: f64, target: f64, seconds: f64) -> f64 {
    let t = (seconds / 0.26).clamp(0., 1.);
    target + (from - target) * (1. - t).powi(3)
}

#[test]
fn home_snap_arrives_without_overshooting() {
    for (from, target) in [(380., 0.), (132., 720.)] {
        assert_eq!(home_snap(from, target, 0.), from);
        let half = home_snap(from, target, 0.13);
        assert!(half > from.min(target) && half < from.max(target));
        assert_eq!(home_snap(from, target, 0.26), target);
        assert_eq!(home_snap(from, target, 1.), target);
    }
}

/// Only the art and lyric move. Changing direction mid-animation starts at
/// the current visual size, and a new song gets its own initial layout.
#[derive(Default)]
pub struct CoverMotion {
    generation: Option<u64>,
    transition: Option<(Instant, f64)>,
    target: f64,
}
impl CoverMotion {
    pub fn moving(&self) -> bool {
        self.transition.is_some()
    }
    pub fn update(&mut self, generation: u64, show: bool, at: Instant) -> f64 {
        let target = if show { 1. } else { 0. };
        if self.generation != Some(generation) {
            self.generation = Some(generation);
            self.transition = None;
            self.target = target;
        }
        let mut current = self.target;
        if let Some((start, from)) = self.transition {
            let t = at.saturating_duration_since(start).as_secs_f64() / 0.26;
            if t >= 1. {
                self.transition = None;
            } else {
                current = from + (self.target - from) * t * t * (3. - 2. * t);
            }
        }
        if target != self.target {
            self.transition = Some((at, current));
            self.target = target;
        }
        current
    }
}
pub fn cover_frame(art: music::ui::PlayerArt, progress: f64) -> [f64; 4] {
    std::array::from_fn(|i| art.large[i] + (art.small[i] - art.large[i]) * progress)
}
#[test]
fn lyric_cover_reverses_without_jumping_or_touching_controls() {
    use std::time::Duration;
    let art = music::ui::PlayerArt::new([12., 0., 330., 400.]);
    let mut motion = CoverMotion::default();
    let t = Instant::now();
    assert_eq!(cover_frame(art, motion.update(3, false, t)), art.large);
    assert_eq!(motion.update(3, true, t), 0.);
    let mid = t + Duration::from_millis(130);
    assert_eq!(motion.update(3, true, mid), 0.5);
    assert_eq!(motion.update(3, false, mid), 0.5);
    assert_eq!(
        motion.update(3, false, mid + Duration::from_millis(300)),
        0.
    );
    assert!(!motion.moving());
    assert_eq!(motion.update(4, true, mid), 1.);
    assert!(art.small[1] + art.small[3] < art.line[1]);
}

struct Entry<T> {
    serial: u64,
    image: Option<T>,
    palette: Option<Palette>,
    size: i32,
    used: Instant,
    failed: Option<Instant>,
    metadata: bool,
}
struct Pending {
    serial: u64,
    size: i32,
    metadata: bool,
    visible: bool,
    lease: Arc<()>,
}
pub struct Artwork<T> {
    cache: HashMap<String, Entry<T>>,
    requests: HashMap<String, Pending>,
    serial: u64,
}
impl<T> Default for Artwork<T> {
    fn default() -> Self {
        Self {
            cache: HashMap::new(),
            requests: HashMap::new(),
            serial: 0,
        }
    }
}
impl<T> Artwork<T> {
    pub fn image_version(&self, id: &str) -> Option<u64> {
        self.cache
            .get(id)
            .filter(|entry| entry.image.is_some())
            .map(|entry| entry.serial)
    }
    pub fn get(&self, id: &str) -> Option<&T> {
        self.cache.get(id)?.image.as_ref()
    }
    pub fn palette(&self, id: &str) -> Option<Palette> {
        self.cache.get(id)?.palette
    }
    pub fn invalidate(&mut self, id: &str) {
        self.cache.remove(id);
        self.requests.remove(id);
    }
    pub fn request(&mut self, id: &str, size: i32, metadata: bool) -> Option<u64> {
        if id.is_empty() {
            return None;
        }
        if let Some(req) = self.requests.get_mut(id) {
            req.visible = true;
            return None;
        }
        if let Some(entry) = self.cache.get_mut(id) {
            entry.used = Instant::now();
            if entry.image.is_some() && entry.size >= size {
                return None;
            }
            if entry.failed.is_some_and(|at| at.elapsed().as_secs() < 30)
                && (!metadata || entry.metadata)
            {
                return None;
            }
        }
        // Reserve room for now-playing artwork even during fast scrolling.
        if self.requests.len() >= if size == LARGE { 14 } else { 12 } {
            return None;
        }
        self.serial = self.serial.wrapping_add(1);
        self.requests.insert(
            id.into(),
            Pending {
                serial: self.serial,
                size,
                metadata,
                visible: true,
                lease: Arc::new(()),
            },
        );
        Some(self.serial)
    }
    pub fn lease(&self, id: &str) -> Weak<()> {
        Arc::downgrade(&self.requests[id].lease)
    }
    // A worker upgrades its weak lease before opening the file or URL. Once a
    // fetch has started let it finish, so scrolling back cannot race its write.
    pub fn begin_frame(&mut self) {
        for req in self.requests.values_mut() {
            req.visible = false;
        }
    }
    pub fn end_frame(&mut self, current: Option<&str>) -> bool {
        let saturated = self.requests.len() >= 12;
        self.requests.retain(|id, r| {
            r.visible || Some(id.as_str()) == current || Arc::strong_count(&r.lease) > 1
        });
        saturated && self.requests.len() < 12
    }
    pub fn finish(
        &mut self,
        id: String,
        serial: u64,
        image: Option<T>,
        palette: Option<Palette>,
        current: Option<&str>,
    ) -> bool {
        if !self.requests.get(&id).is_some_and(|r| r.serial == serial) {
            return false;
        }
        // An offscreen response can populate the cache without rebuilding the
        // visible screen. A full request queue still needs to drain.
        let saturated = self.requests.len() >= 12;
        let Pending {
            size,
            metadata,
            visible,
            ..
        } = self.requests.remove(&id).unwrap();
        let repaint = saturated || (image.is_some() && (visible || current == Some(&id)));
        let now = Instant::now();
        if image.is_none() {
            if let Some(old) = self.cache.get_mut(&id) {
                old.failed = Some(now);
                old.metadata = metadata;
                return repaint;
            }
        }
        let failed = image.is_none().then_some(now);
        self.cache.insert(
            id,
            Entry {
                serial,
                image,
                palette,
                size,
                used: now,
                failed,
                metadata,
            },
        );
        // Account for 4 bytes per pixel, retaining a thumbnail while it is upgraded.
        let mut pixels: i32 = self
            .cache
            .values()
            .filter(|e| e.image.is_some())
            .map(|e| e.size * e.size)
            .sum();
        while pixels > 6 * 1024 * 1024 || self.cache.len() > 96 {
            let victim = self
                .cache
                .iter()
                .filter(|(k, _)| Some(k.as_str()) != current)
                .min_by_key(|(_, v)| v.used)
                .map(|(k, _)| k.clone());
            let Some(key) = victim else { break };
            if let Some(entry) = self.cache.remove(&key) {
                if entry.image.is_some() {
                    pixels -= entry.size * entry.size;
                }
            }
        }
        repaint
    }
}

#[cfg(test)]
mod art_tests {
    use super::*;
    #[test]
    fn only_visible_art_invalidates_the_screen() {
        let mut a = Artwork::<usize>::default();
        let t = a.request("past", SMALL, true).unwrap();
        let _worker = a.lease("past").upgrade().unwrap();
        a.begin_frame();
        a.end_frame(None);
        assert!(!a.finish("past".into(), t, Some(1), None, None));
        assert_eq!(a.get("past"), Some(&1));
        let t = a.request("here", SMALL, true).unwrap();
        assert!(a.finish("here".into(), t, Some(2), None, None));
        let t = a.request("missing", SMALL, true).unwrap();
        assert!(!a.finish("missing".into(), t, None, None, None));
    }
    #[test]
    fn scrolling_cancels_only_queued_offscreen_images() {
        let mut a = Artwork::<usize>::default();
        for n in 0..12 {
            assert!(a.request(&n.to_string(), SMALL, true).is_some());
        }
        let obsolete = a.lease("0");
        let running = a.lease("1").upgrade().unwrap();
        let retained = a.lease("2");
        let current = a.lease("3");
        a.begin_frame();
        assert!(a.request("2", SMALL, true).is_none());
        assert!(a.end_frame(Some("3")));
        assert!(obsolete.upgrade().is_none());
        assert!(current.upgrade().is_some() && retained.upgrade().is_some());
        assert!(a.request("0", SMALL, true).is_some());
        assert!(a.request("1", SMALL, true).is_none());
        drop(running);
    }
    #[test]
    fn recorded_rows_repaint_only_on_an_actual_image_change() {
        let mut art = Artwork::default();
        let first = art.request("a", SMALL, true).unwrap();
        assert_eq!(art.image_version("a"), None);
        art.finish("a".into(), first, Some(1), None, None);
        assert_eq!(art.image_version("a"), Some(first));
        let upgrade = art.request("a", LARGE, true).unwrap();
        art.finish("a".into(), upgrade, None, None, None);
        assert_eq!(art.image_version("a"), Some(first));
        art.invalidate("a");
        assert_eq!(art.image_version("a"), None);
    }
    #[test]
    fn current_art_survives_eviction_upgrades_and_late_replies() {
        let mut a = Artwork::default();
        let ticket = a.request("current", SMALL, false).unwrap();
        let warm = [[0.8, 0.3, 0.1]; 2];
        a.finish("current".into(), ticket, Some(1), Some(warm), None);
        let upgrade = a.request("current", LARGE, true).unwrap();
        assert_eq!(a.get("current"), Some(&1));
        a.finish("current".into(), upgrade, Some(2), Some(warm), None);
        for n in 1..160 {
            let k = n.to_string();
            let t = a.request(&k, LARGE, true).unwrap();
            a.finish(k, t, Some(n), None, Some("current"));
        }
        assert!(a.cache.len() <= 7);
        assert_eq!(a.palette("current"), Some(warm));
        assert_eq!(a.get("current"), Some(&2));
        a.invalidate("current");
        a.finish("current".into(), ticket, Some(1), Some(warm), None);
        assert!(a.get("current").is_none());
    }
}

// Match the five opacity stops of the iPhone CAGradientLayer.
fn intensity(distance: f32) -> f32 {
    const STOPS: [(f32, f32); 5] = [
        (0., 1.),
        (0.24, 0.62),
        (0.60, 0.19),
        (0.86, 0.025),
        (1., 0.),
    ];
    for pair in STOPS.windows(2) {
        let [(x, a), (y, b)] = [pair[0], pair[1]];
        if distance < y {
            return a + (b - a) * ((distance - x) / (y - x));
        }
    }
    0.
}

pub fn glow(
    pixels: &mut [i32],
    width: usize,
    palette: Palette,
    position: music::palette::Placement,
    phase: f64,
) {
    // Index by squared radius to avoid a square root and four gradient
    // segment checks per light per pixel. The table occupies 16 KiB.
    static FALL_OFF: std::sync::OnceLock<Box<[f32]>> = std::sync::OnceLock::new();
    let falloff = FALL_OFF.get_or_init(|| {
        (0..=4096)
            .map(|i| intensity((i as f32 / 4096.).sqrt()))
            .collect()
    });
    let h = pixels.len() / width;
    let lights: Vec<_> = (0..position.count())
        .map(|i| {
            let l = position.light(i, width as f64, h as f64, phase, false);
            let rgb = palette[l.tint].map(|v| (v * 255.) as f32);
            (
                l.center.map(|v| v as f32),
                1. / (std::f32::consts::SQRT_2 * l.radius as f32),
                l.opacity as f32,
                rgb,
            )
        })
        .collect();
    for (y, row) in pixels.chunks_exact_mut(width).enumerate() {
        for (x, pixel) in row.iter_mut().enumerate() {
            let mut out = [8f32, 8., 12.];
            for &([cx, cy], scale, opacity, rgb) in &lights {
                let dx = (x as f32 + 0.5 - cx) * scale;
                let dy = (y as f32 + 0.5 - cy) * scale;
                let d = dx * dx + dy * dy;
                if d >= 1. {
                    continue;
                }
                let alpha = opacity * falloff[(d * 4096. + 0.5) as usize];
                for i in 0..3 {
                    out[i] += (rgb[i] - out[i]) * alpha;
                }
            }
            let [r, g, b] = out.map(|x| x.round() as u8);
            *pixel = i32::from_be_bytes([255, r, g, b]);
        }
    }
}

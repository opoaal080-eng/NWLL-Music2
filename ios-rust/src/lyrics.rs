//! Karaoke cues use absolute media time and UTF-16 offsets for UIKit.
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Serialize, Deserialize, Default)]
pub struct Lyrics {
    pub plain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synced: Option<bool>,
    #[serde(default, deserialize_with = "lines")]
    pub lines: Option<Vec<Line>>,
}
fn lines<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<Line>>, D::Error> {
    let mut rows = Option::<Vec<Line>>::deserialize(d)?.unwrap_or_default();
    rows.retain(|l| l.time.is_finite() && l.time >= 0.);
    rows.sort_by(|a, b| a.time.total_cmp(&b.time));
    Ok((!rows.is_empty()).then_some(rows))
}
#[derive(Serialize, Deserialize)]
pub struct Line {
    pub time: f64,
    pub text: String,
    #[serde(
        default,
        deserialize_with = "words",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub words: Vec<Word>,
}
fn words<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Word>, D::Error> {
    // A provider with malformed optional timing must not invalidate the song or cache.
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}
#[derive(Serialize, Deserialize)]
pub struct Word {
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    start: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    time: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_ms: Option<f64>,
}
#[derive(Default, Debug)]
pub struct Cues {
    pub exact: bool,
    stops: Vec<(f64, usize)>,
}
/// Active line entrance shared by the home, inline and full lyric views.
pub const GLOW_SECONDS: f64 = 0.36;
// Opaque neutral greys keep the same contrast over warm and cool artwork.
pub const UPCOMING_COLOR: u32 = 0x505050ff;
pub const SUNG_COLOR: u32 = 0xa6a6a6ff;
pub const GLOW_COLOR: u32 = 0xffffffff;

/// Quantized to the lyric timer. Ranges stay on whole UTF-16 word
/// boundaries, including after a seek or when timings were estimated.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct WordGlow {
    previous: usize,
    pub start: usize,
    pub end: usize,
    step: u8,
}

impl WordGlow {
    pub fn spans(self) -> [(usize, usize, u32); 3] {
        let t = self.step as f64 / 8.;
        let t = t * t * (3. - 2. * t);
        let fade = |a: u32, b: u32| {
            let from = a.to_be_bytes();
            let to = b.to_be_bytes();
            u32::from_be_bytes(std::array::from_fn(|i| {
                (from[i] as f64 * (1. - t) + to[i] as f64 * t).round() as u8
            }))
        };
        [
            (0, self.previous, SUNG_COLOR),
            (self.previous, self.start, fade(0xffffffff, SUNG_COLOR)),
            (self.start, self.end, fade(UPCOMING_COLOR, 0xffffffff)),
        ]
    }
}

impl Cues {
    pub fn glow(&self, pos: f64) -> WordGlow {
        let n = self.stops.partition_point(|(start, _)| *start <= pos);
        if n == 0 {
            return WordGlow::default();
        }
        let (at, end) = self.stops[n - 1];
        // Shorten the crossfade for rapid passages so the syllable reaches
        // full brightness before the next one starts.
        let duration = self
            .stops
            .get(n)
            .map_or(0.26, |next| ((next.0 - at) * 0.72).clamp(0.025, 0.26));
        WordGlow {
            previous: if n > 2 { self.stops[n - 3].1 } else { 0 },
            start: if n > 1 { self.stops[n - 2].1 } else { 0 },
            end,
            step: (((pos - at) / duration).clamp(0., 1.) * 8.).round() as u8,
        }
    }

    pub fn highlighted(&self, pos: f64) -> usize {
        let i = self.stops.partition_point(|(start, _)| *start <= pos);
        if i == 0 {
            0
        } else {
            self.stops[i - 1].1
        }
    }
}
impl Lyrics {
    pub fn timed(&self) -> &[Line] {
        self.lines.as_deref().unwrap_or_default()
    }
    pub fn active(&self, seconds: f64) -> Option<usize> {
        self.timed()
            .partition_point(|l| l.time <= seconds)
            .checked_sub(1)
    }
    /// Older caches only carry timestamps. Respect an explicit unsynced flag.
    pub fn inline_visible(&self, seconds: f64, playing: bool) -> bool {
        playing
            && seconds.is_finite()
            && self.synced != Some(false)
            && self
                .current(seconds)
                .is_some_and(|text| !text.trim().is_empty())
    }
    pub fn current(&self, seconds: f64) -> Option<&str> {
        Some(&self.timed().get(self.active(seconds)?)?.text)
    }
    pub fn cues(&self, index: usize, duration: f64) -> Cues {
        let lines = self.timed();
        let Some(row) = lines.get(index) else {
            return Cues::default();
        };
        let end = lines
            .get(index + 1)
            .map(|l| l.time)
            .or_else(|| (duration > row.time).then_some(duration));
        if let Some(stops) = row.exact(end.unwrap_or(f64::INFINITY)) {
            return Cues { exact: true, stops };
        }
        let mut tokens = Vec::new();
        let mut sum = 0.;
        let mut rest = row.text.as_str();
        let mut offset = 0;
        for token in row.text.split_whitespace() {
            let skipped = rest.len() - rest.trim_start().len();
            let consumed = skipped + token.len();
            offset += rest[..consumed].encode_utf16().count();
            rest = &rest[consumed..];
            tokens.push((sum, offset));
            sum += weight(token);
        }
        let window = (end.unwrap_or(f64::INFINITY) - row.time)
            .max(0.3)
            .min((tokens.len() as f64 * 1.45).max(1.1));
        for (start, _) in &mut tokens {
            *start = row.time + *start / sum * window
        }
        Cues {
            exact: false,
            stops: tokens,
        }
    }
}
impl Line {
    fn exact(&self, end: f64) -> Option<Vec<(f64, usize)>> {
        let mut stops = Vec::new();
        let mut previous = self.time - 0.25;
        let mut offset = 0;
        let mut rest = self.text.as_str();
        for word in &self.words {
            let part = word.text.trim();
            if part.is_empty() {
                continue;
            }
            let start = word
                .start
                .or(word.time)
                .or_else(|| word.start_ms.map(|s| s / 1000.))?;
            if !start.is_finite() || start < previous || start >= end + 0.5 {
                return None;
            }
            let next = rest.trim_start().strip_prefix(part)?;
            offset += rest[..rest.len() - next.len()].encode_utf16().count();
            rest = next;
            stops.push((start, offset));
            previous = start;
        }
        (!stops.is_empty() && rest.trim().is_empty()).then_some(stops)
    }
}
fn weight(word: &str) -> f64 {
    let letters = word.chars().filter(|c| c.is_alphabetic()).count().min(16);
    let vowels = word
        .chars()
        .filter(|&c| "aeiouyAEIOUYаеёиоуыэюяАЕЁИОУЫЭЮЯ".contains(c))
        .count()
        .min(8);
    0.55 + letters as f64 * 0.16
        + vowels as f64 * 0.18
        + if word.contains(|c: char| ",.!?:;".contains(c)) {
            0.2
        } else {
            0.
        }
}

#[test]
fn glow_follows_utf16_cues_after_seeking() {
    let lyrics: Lyrics = serde_json::from_str(
        r#"{"lines":[{"time":2,"text":"Снег 🌙 ночь","words":[{"text":"Снег","start":2},{"text":"🌙","start":3},{"text":"ночь","start":4}]}]}"#,
    ).unwrap();
    let cues = lyrics.cues(0, 7.);
    assert!(cues.exact);
    for (time, range) in [(1., 0..0), (5., 7..12), (3., 4..7), (2., 0..4)] {
        let cue = cues.glow(time);
        assert_eq!(cue.start..cue.end, range);
        assert_eq!(cue.end, cues.highlighted(time));
    }
    let a = cues.glow(3.).spans();
    let b = cues.glow(3.13).spans();
    let c = cues.glow(3.26).spans();
    assert!(a[1].2 > b[1].2 && b[1].2 > c[1].2);
    assert!(a[2].2 < b[2].2 && b[2].2 < c[2].2);
    assert_eq!(c[2].2, 0xffffffff);
    assert_eq!(c[1].2, SUNG_COLOR);
}

#[test]
fn glow_handles_fast_and_estimated_words() {
    let lyrics: Lyrics = serde_json::from_str(
        r#"{"lines":[{"time":0,"text":"раз два три"},{"time":0.6,"text":"ещё"}]}"#,
    )
    .unwrap();
    let cues = lyrics.cues(0, 3.);
    assert!(!cues.exact);
    assert_eq!(cues.glow(0.18).spans()[2].2, 0xffffffff);
    assert_eq!(cues.glow(0.59).end, 11);
    assert_eq!(cues.glow(0.01).start, 0);
}

#[test]
fn lyric_crossfade_is_neutral_over_any_artwork() {
    assert_eq!(GLOW_COLOR, 0xffffffff);
    // Compare settled neutral sRGB tones, excluding the moving crossfade.
    let luminance = |color: u32| {
        let gray = f64::from(color.to_be_bytes()[0]) / 255.;
        ((gray + 0.055) / 1.055).powf(2.4)
    };
    assert!((luminance(SUNG_COLOR) + 0.05) / (luminance(UPCOMING_COLOR) + 0.05) >= 3.);
    assert!(luminance(SUNG_COLOR) + 0.05 <= 1.05 / 2.);
    let cues = Cues {
        exact: true,
        stops: vec![(0., 1), (1., 2), (2., 3)],
    };
    let mut last = (GLOW_COLOR, UPCOMING_COLOR);
    for step in 0..=8 {
        let spans = cues.glow(2. + step as f64 * 0.26 / 8.).spans();
        for (_, _, color) in spans {
            let [r, g, b, a] = color.to_be_bytes();
            assert_eq!([r, g, b, a], [r, r, r, 255]);
        }
        assert!(spans[0].2 > UPCOMING_COLOR && spans[0].2 < GLOW_COLOR);
        assert!(spans[1].2 <= last.0 && spans[2].2 >= last.1);
        last = (spans[1].2, spans[2].2);
    }
    assert_eq!(last, (SUNG_COLOR, GLOW_COLOR));
}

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
impl Cues {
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

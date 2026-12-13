//! Shared controls and transient state for the native settings sheets.
use crate::{collections::Preferences, library::Library};
use std::collections::{HashMap, HashSet};
pub const VERSION: &str = "Nightwell Music 1.3.11 (117) · Rust";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slider {
    Fade,
    Buffer,
    Level,
    Band(usize),
}
impl Slider {
    pub fn range(self) -> (f32, f32) {
        match self {
            Self::Fade => (0., 10.),
            Self::Buffer => (0., 3.),
            Self::Level => (0., 100.),
            Self::Band(_) => (-6., 6.),
        }
    }
    pub fn read(self, p: &Preferences) -> f32 {
        match self {
            Self::Fade => p.fade.min(10) as f32,
            Self::Buffer => p.buffer.min(12) as f32 / 4.,
            Self::Level => p.leveling.min(100) as f32,
            Self::Band(i) => p.bands.get(i).copied().unwrap_or_default().clamp(-6, 6) as f32,
        }
    }
    pub fn set(self, p: &mut Preferences, value: f32) {
        if !value.is_finite() {
            return;
        }
        let (lo, hi) = self.range();
        let v = value.clamp(lo, hi).round();
        match self {
            Self::Fade => p.fade = v as u8,
            Self::Buffer => p.buffer = v as u8 * 4,
            Self::Level => p.leveling = v as u8,
            Self::Band(i) => {
                if let Some(b) = p.bands.get_mut(i) {
                    *b = v as i8
                }
            }
        }
    }
    pub fn label(self, p: &Preferences) -> String {
        let v = self.read(p) as i32;
        match self {
            Self::Fade if v == 0 => "Выкл.".into(),
            Self::Buffer if v == 0 => "Авто".into(),
            Self::Fade => format!("{v} с"),
            Self::Buffer => format!("{} с", 4 * v),
            Self::Level => format!("{v}%"),
            Self::Band(_) => format!("{v:+} дБ"),
        }
    }
}
#[derive(Default)]
pub struct Services {
    pub now: u64,
    pub expiry: String,
    pub renewal: Option<bool>,
    pub widget_message: String,
    pub widget_busy: bool,
    pub room: String,
    pub members: usize,
    pub playing: bool,
    pub room_busy: bool,
    pub last_poll: Option<std::time::Instant>,
    pub import_name: String,
    pub imported: Vec<String>,
    pub unmatched: usize,
    pub file_name: String,
}
pub fn widget_code(s: &str) -> Option<String> {
    let s = s.trim().replace(['-', ' '], "").to_ascii_uppercase();
    (s.len() == 16 && s.bytes().all(|c| c.is_ascii_hexdigit())).then_some(s)
}
pub fn room_code(raw: &str) -> Option<String> {
    let s = raw.trim();
    let code = if let Some(path) = s.strip_prefix("nightwell://together/") {
        path.trim_matches('/')
    } else if let Some(path) = s
        .strip_prefix(crate::api::ORIGIN)
        .filter(|p| p.starts_with('/') || p.starts_with('?'))
    {
        path.split_once('?')?
            .1
            .split('&')
            .find_map(|x| x.strip_prefix("together="))?
    } else {
        s
    };
    (code.len() == 24
        && code
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')))
    .then(|| code.to_owned())
}
pub fn room_position(v: &serde_json::Value) -> f64 {
    let ms = |key: &str| v[key].as_f64().unwrap_or_default();
    let lag = if v["playing"] == true {
        (ms("server_time_ms") - ms("updated_at_ms")).max(0.)
    } else {
        0.
    };
    ((ms("position_ms").max(0.) + lag) / 1000.).min(86400.)
}
// Only unambiguous exact matches are eligible for saving. Never upload the source document.
pub fn match_list(db: &Library, raw: &str) -> (Vec<String>, usize) {
    let key = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    let mut index = HashMap::new();
    for t in db.tracks.values().filter(|t| !crate::offline::local(&t.id)) {
        let a = key(&t.artist);
        let b = key(&t.title);
        if a.is_empty() || b.is_empty() {
            continue;
        }
        for name in [format!("{a}{b}"), format!("{b}{a}")] {
            index
                .entry(name)
                .and_modify(|id: &mut &str| {
                    if *id != t.id {
                        *id = ""
                    }
                })
                .or_insert(&t.id);
        }
    }
    let raw = raw.trim_start_matches('\u{feff}').trim();
    let rows = if raw.starts_with(['[', '{']) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
            return (vec![], 1);
        };
        let Some(items) = v.as_array().or_else(|| v["tracks"].as_array()) else {
            return (vec![], 1);
        };
        items
            .iter()
            .take(5000)
            .map(|row| {
                if let Some(s) = row.as_str() {
                    return key(s);
                }
                format!(
                    "{}{}",
                    key(row["artist"].as_str().unwrap_or("")),
                    key(row["title"].as_str().unwrap_or(""))
                )
            })
            .collect::<Vec<_>>()
    } else {
        raw.lines()
            .filter(|x| !x.trim().is_empty())
            .take(5000)
            .map(key)
            .filter(|s| {
                !matches!(
                    s.as_str(),
                    "artisttitle" | "titleartist" | "исполнительназвание" | "названиеисполнитель"
                )
            })
            .collect()
    };
    let mut seen = HashSet::new();
    let mut ids = vec![];
    let mut missing = 0;
    for name in rows {
        if let Some(&id) = index.get(&name).filter(|x| !x.is_empty()) {
            if seen.insert(id) {
                ids.push(id.to_owned())
            }
        } else {
            missing += 1
        }
    }
    (ids, missing)
}

pub fn gain(rms: f64, percent: u8) -> f64 {
    if !rms.is_finite() || rms <= 0.018 {
        return 1.;
    }
    let attenuation = (0.105 / rms.max(0.025)).clamp(0.48, 1.);
    1. - (1. - attenuation) * percent.min(100) as f64 / 100.
}
pub fn combined(
    mut profile: crate::dsp::SoundProfile,
    p: &Preferences,
) -> crate::dsp::SoundProfile {
    if !profile.enabled {
        profile = Default::default()
    }
    for (band, global) in profile.bands.iter_mut().zip(p.bands) {
        *band += global as f64;
        profile.enabled |= global != 0;
    }
    profile.safe()
}

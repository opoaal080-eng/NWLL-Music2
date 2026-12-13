//! Shared controls and transient state for the native settings sheets.
use crate::collections::Preferences;
pub const VERSION: &str = "Nightwell Music 1.3.11 (118) · Rust";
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
    pub nickname_draft: Option<String>,
    pub widget_draft: String,
    pub widget_message: String,
    pub widget_busy: bool,
    pub room: String,
    pub members: usize,
    pub playing: bool,
    pub room_busy: bool,
    pub last_poll: Option<std::time::Instant>,
    pub import: crate::transfer::Panel,
    pub imported: Vec<String>,
}
pub fn nickname_changed(saved: &str, input: &str) -> bool {
    let name = input.trim();
    name != saved && (2..=32).contains(&name.chars().count())
}

/// Widget URLs only navigate. The pairing POST requires a separate user action.
pub fn widget_destination(raw: &str, has_track: bool) -> Option<(crate::ui::Page, String)> {
    use crate::ui::Page::*;
    if raw.len() > 512 || !raw.is_ascii() || raw.contains('#') {
        return None;
    }
    let (path, query) = raw.split_once('?').unwrap_or((raw, ""));
    let mut draft = String::new();
    let page = match path.to_ascii_lowercase().as_str() {
        "nightwell://open/home" => Home,
        "nightwell://open/search" => Search,
        "nightwell://open/offline" => Downloads,
        "nightwell://open/likes" => Likes,
        "nightwell://open/player" if has_track => Full,
        "nightwell://open/player" => Home,
        "nightwell://open/widget-setup" => {
            if !query.is_empty() {
                let code = widget_code(query.strip_prefix("code=")?)?;
                draft = format!(
                    "{}-{}-{}-{}",
                    &code[..4],
                    &code[4..8],
                    &code[8..12],
                    &code[12..]
                );
            }
            Widgets
        }
        _ => return None,
    };
    (query.is_empty() || page == Widgets).then_some((page, draft))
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

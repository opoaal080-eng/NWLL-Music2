use crate::library::{Library, Track};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

pub fn key(name: &str) -> String {
    name.trim()
        .to_lowercase()
        .nfd()
        .filter(|&c| !is_combining_mark(c))
        .collect()
}
pub fn performers(raw: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    raw.replace(['(', '['], " ")
        .replace([')', ']'], "")
        .split_whitespace()
        .map(|word| match word.to_ascii_lowercase().as_str() {
            "feat" | "feat." | "ft" | "ft." | "featuring" | "&" | "×" | "x" => ",",
            _ => word,
        })
        .collect::<Vec<_>>()
        .join(" ")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty() && seen.insert(key(s)))
        .take(8)
        .map(String::from)
        .collect()
}
#[derive(Default, Serialize, Deserialize)]
pub struct Artists {
    pub names: Vec<String>,
    pub pending: Vec<(String, bool)>,
}
impl Artists {
    pub fn contains(&self, name: &str) -> bool {
        let k = key(name);
        self.names.iter().any(|a| key(a) == k)
    }
    pub fn toggle(&mut self, name: &str) -> bool {
        let k = key(name);
        let add = !self.contains(name);
        if k.is_empty() || add && self.names.len() >= 500 {
            return false;
        }
        self.names.retain(|a| key(a) != k);
        if add {
            self.names.insert(0, name.trim().into())
        }
        self.pending.retain(|(a, _)| key(a) != k);
        self.pending.push((name.trim().into(), add));
        true
    }
    pub fn sync(&mut self, owner: &str, sent: &[(String, bool)], data: &serde_json::Value) -> bool {
        #[derive(Deserialize)]
        struct Artist {
            name: String,
        }
        if data["account_id"] != owner {
            return false;
        }
        let Ok(rows) = serde_json::from_value::<Vec<Artist>>(data["artists"].clone()) else {
            return false;
        };
        self.pending.retain(|item| !sent.contains(item));
        let mut seen: HashSet<_> = self.pending.iter().map(|(n, _)| key(n)).collect();
        self.names = self
            .pending
            .iter()
            .rev()
            .filter(|(_, add)| *add)
            .map(|(n, _)| n.clone())
            .chain(
                rows.into_iter()
                    .map(|a| a.name)
                    .filter(|n| !n.trim().is_empty() && seen.insert(key(n))),
            )
            .take(500)
            .collect();
        true
    }
}
#[derive(Default, Serialize, Deserialize)]
pub struct Daily {
    pub date: String,
    pub playlists: Vec<Selection>,
}
#[derive(Serialize, Deserialize)]
pub struct Selection {
    pub id: String,
    pub name: String,
    pub ids: Vec<String>,
    pub saved: bool,
    pub saved_playlist_id: Option<String>,
}
#[derive(Deserialize)]
pub struct DailyReply {
    date: String,
    playlists: Vec<DailyRow>,
}
#[derive(Deserialize)]
struct DailyRow {
    id: String,
    name: String,
    tracks: Vec<Track>,
    saved: Option<bool>,
    saved_playlist_id: Option<String>,
}
impl Library {
    pub fn set_daily(&mut self, reply: DailyReply) {
        self.daily = Daily {
            date: reply.date,
            playlists: reply
                .playlists
                .into_iter()
                .filter(|p| !p.id.is_empty())
                .map(|p| Selection {
                    id: p.id,
                    name: p.name,
                    ids: self.merge(p.tracks),
                    saved: p.saved.unwrap_or(false),
                    saved_playlist_id: p.saved_playlist_id,
                })
                .collect(),
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub quality: usize,
    pub depth: bool,
    pub clean: bool,
    pub seamless: bool,
    pub spatial_audio: bool,
    pub fade: u8,
    pub leveling: u8,
    pub bands: [i8; 5],
    pub cards: bool,
    pub hide_home: bool,
    pub hide_inline: bool,
    pub static_text: bool,
    pub lyric_glow: bool,
    pub buffer: u8,
    pub auto_download: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            quality: 0,
            depth: false,
            clean: false,
            seamless: true,
            spatial_audio: false,
            fade: 0,
            leveling: 100,
            bands: [0; 5],
            cards: false,
            hide_home: false,
            hide_inline: false,
            static_text: false,
            lyric_glow: true,
            buffer: 0,
            auto_download: false,
        }
    }
}
#[derive(Default)]
pub struct SessionData {
    pub update: crate::updates::State,
    pub signature_expiry: Option<String>,
    pub home: crate::ui::HomeCache,
    pub home_filter: crate::ui::HomeFilter,
    pub home_offsets: HashMap<crate::ui::HomeSection, f64>,
    pub api_offline: bool,
    pub credits: crate::credits::Index,
    pub services: crate::preferences::Services,
    pub support: crate::support::Desk,
    pub replacement: crate::replacement::Session,
    pub editor: crate::personal::Editor,
    pub audio_status: Option<(String, String)>,
    pub transport: Option<String>,
    pub last_stream_failure: Option<String>,
    pub clip_label: Option<(String, String)>,
    pub identity: crate::identity::Identity,
    pub imports: crate::offline::Progress,
    pub browse: crate::browse::Session,
    pub timer_minutes: Option<u64>,
    pub quality_available: bool,
    pub access: crate::access::Access,
    pub smart: Vec<crate::library::Playlist>,
    pub smart_tracks: HashMap<String, Vec<String>>,
    pub loading_daily: bool,
    pub changing_daily: HashSet<String>,
    pub syncing_artists: bool,
    pub smart_kind: usize,
}

//! Track artwork. Public downloads never share a destination with Nightwell.
use crate::{
    api::{encode, ORIGIN},
    collections::performers,
    credits::song,
    library::{cover, normalized, Track},
    offline::local,
    ui::cover_url,
};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub fn external_file(dir: &Path, id: &str) -> PathBuf {
    cover(dir, id).with_extension("external-art")
}

pub fn displayed(dir: &Path, id: &str) -> PathBuf {
    let primary = cover(dir, id);
    if local(id) || id.starts_with("portrait:") || primary.is_file() {
        return primary;
    }
    external_file(dir, id)
}

pub fn server_url(track: &Track) -> Option<String> {
    cover_url(track.cover_url.as_deref()?).filter(|url| url.starts_with(&format!("{ORIGIN}/api/")))
}

pub fn direct_url(track: &Track) -> Option<String> {
    [
        track.cover_url.as_deref(),
        track.metadata.get("artwork_url").and_then(Value::as_str),
    ]
    .into_iter()
    .flatten()
    .filter_map(cover_url)
    .find(|url| !url.starts_with(&format!("{ORIGIN}/")))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fallback {
    Direct(String),
    Search(String),
    Album(String),
}
impl Fallback {
    pub fn url(&self) -> &str {
        match self {
            Self::Direct(url) | Self::Search(url) | Self::Album(url) => url,
        }
    }
}

fn credit(track: &Track) -> Option<(String, &str)> {
    let artist = performers(&track.artist).into_iter().next()?;
    let title = song(&track.title);
    if artist == "Исполнитель не указан"
        || normalized(&artist).is_empty()
        || normalized(title).is_empty()
    {
        return None;
    }
    Some((artist, title))
}

/// Advance only once per source. Never turn auth, rate limits or an outage
/// on the Nightwell API into lookups of the entire library.
pub fn next(
    track: &Track,
    previous: Option<&Fallback>,
    status: isize,
    json: &Value,
) -> Option<Fallback> {
    use Fallback::*;
    if local(&track.id) || track.id.starts_with("portrait:") {
        return None;
    }
    match previous {
        None => {
            if !matches!(status, 204 | 404 | 410 | 422) {
                return None;
            }
            if let Some(url) = direct_url(track) {
                return Some(Direct(url));
            }
        }
        Some(Direct(_)) if status != 200 && status != 429 => {}
        Some(Search(_)) if status == 200 => return album(track, json).map(Album),
        _ => return None,
    }
    let (artist, title) = credit(track)?;
    Some(Search(format!(
        "https://api.deezer.com/search?q={}&limit=12",
        encode(&format!("{artist} {title}"))
    )))
}

fn album(track: &Track, json: &Value) -> Option<String> {
    let (artist, title) = credit(track)?;
    let artist = normalized(&artist);
    let title = normalized(title);
    let album = track
        .album
        .as_deref()
        .map(normalized)
        .filter(|s| !s.is_empty());
    let mut best = None;
    for row in json["data"].as_array()?.iter().take(12) {
        if row["artist"]["name"].as_str().map(normalized).as_ref() != Some(&artist)
            || row["title"].as_str().map(normalized).as_ref() != Some(&title)
        {
            continue;
        }
        if let (Some(a), Some(b)) = (track.duration.filter(|d| *d > 0.), row["duration"].as_f64()) {
            if (a - b).abs() > 5. {
                continue;
            }
        }
        let record = &row["album"];
        let same_album = album.is_some() && record["title"].as_str().map(normalized) == album;
        if let Some(url) = ["cover_xl", "cover_big", "cover_medium", "cover"]
            .into_iter()
            .find_map(|k| deezer_cover(record[k].as_str()?))
        {
            if same_album {
                return Some(url);
            }
            best.get_or_insert(url);
        }
    }
    best
}

fn deezer_cover(raw: &str) -> Option<String> {
    let (host, path) = raw.strip_prefix("https://")?.split_once('/')?;
    if !(host == "dzcdn.net" || host.ends_with(".dzcdn.net")) {
        return None;
    }
    let hash = path.strip_prefix("images/cover/")?.split_once('/')?.0;
    if hash.len() != 32
        || !hash.bytes().all(|c| c.is_ascii_hexdigit())
        || hash.bytes().all(|c| c == b'0')
    {
        return None;
    }
    cover_url(raw)
}

#[cfg(any(test, target_os = "ios"))]
pub(crate) mod thumbnails;

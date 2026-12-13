//! Same artist selection rules as DeviceArtistPhotoDirectory in the Swift client.
use crate::{api::encode, collections::key};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lookup {
    Artists,
    Detail(u64),
    Tracks,
    TrackArtist(u64),
}
impl Lookup {
    pub fn url(self, name: &str) -> String {
        match self {
            Self::Artists => format!(
                "https://api.deezer.com/search/artist?q={}&limit=40",
                encode(name)
            ),
            Self::Tracks => format!("https://api.deezer.com/search?q={}&limit=40", encode(name)),
            Self::Detail(id) | Self::TrackArtist(id) => {
                format!("https://api.deezer.com/artist/{id}")
            }
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    Photo(String),
    Query(Lookup),
    End,
}
fn picture(artist: &Value) -> Option<String> {
    ["picture_xl", "picture_big", "picture_medium"]
        .into_iter()
        .find_map(|field| {
            let raw = artist[field].as_str()?;
            let (host, path) = raw.strip_prefix("https://")?.split_once('/')?;
            if host != "dzcdn.net" && !host.ends_with(".dzcdn.net") {
                return None;
            }
            let mut parts = path.split('?').next()?.split('/');
            parts.find(|s| *s == "artist")?;
            let hash = parts.next()?;
            if hash.len() != 32
                || !hash.bytes().all(|b| b.is_ascii_hexdigit())
                || hash.bytes().all(|b| b == b'0')
            {
                return None;
            }
            crate::ui::cover_url(raw)
        })
}
pub fn advance(stage: Lookup, name: &str, json: &Value) -> Next {
    use Lookup::*;
    use Next::*;
    let wanted = key(name);
    if wanted.is_empty() {
        return End;
    }
    let matches = |a: &Value| a["name"].as_str().is_some_and(|s| key(s) == wanted);
    let mut ids = HashSet::new();
    let rows = json["data"].as_array().into_iter().flatten().take(40);
    match stage {
        Artists => {
            let mut candidates: Vec<_> = rows
                .filter(|a| matches(a) && a["id"].as_u64().is_none_or(|id| ids.insert(id)))
                .collect();
            candidates.sort_by_key(|a| std::cmp::Reverse(a["nb_fan"].as_u64().unwrap_or_default()));
            let Some(best) = candidates.first() else {
                return Query(Tracks);
            };
            if let Some(second) = candidates.get(1) {
                let fans = best["nb_fan"].as_u64().unwrap_or_default();
                if fans < 1000
                    || second["nb_fan"]
                        .as_u64()
                        .is_none_or(|n| fans / 5 < n.max(1))
                {
                    return Query(Tracks);
                }
            }
            if let Some(url) = picture(best) {
                return Photo(url);
            }
            Query(best["id"].as_u64().map(Detail).unwrap_or(Tracks))
        }
        Tracks => {
            for row in rows {
                let a = &row["artist"];
                if matches(a) {
                    if let Some(id) = a["id"].as_u64() {
                        ids.insert(id);
                    }
                }
            }
            if ids.len() == 1 {
                Query(TrackArtist(ids.into_iter().next().unwrap()))
            } else {
                End
            }
        }
        Detail(id) | TrackArtist(id) => {
            if matches(json) && json["id"].as_u64() == Some(id) {
                if let Some(url) = picture(json) {
                    return Photo(url);
                }
            }
            if matches!(stage, Detail(_)) {
                Query(Tracks)
            } else {
                End
            }
        }
    }
}

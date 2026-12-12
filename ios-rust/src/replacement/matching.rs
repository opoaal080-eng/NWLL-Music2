//! Conservative matches for alternate recordings. Do not use fuzzy search
//! ranking here: different versions of the same title must remain distinct.
use crate::{library::Track, search::key};
use std::collections::HashSet;

fn isrc(t: &Track) -> Option<String> {
    let s = t.metadata.get("isrc")?.as_str()?;
    let code: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_ascii_uppercase();
    let b = code.as_bytes();
    (b.len() == 12
        && b[..2].iter().all(u8::is_ascii_alphabetic)
        && b[2..5].iter().all(u8::is_ascii_alphanumeric)
        && b[5..].iter().all(u8::is_ascii_digit))
    .then_some(code)
}

fn strip_extensions(mut s: &str) -> &str {
    while let Some((base, ext)) = s.rsplit_once('.') {
        if !matches!(
            ext.trim(),
            "mp3"
                | "m4a"
                | "flac"
                | "wav"
                | "ogg"
                | "opus"
                | "aac"
                | "aiff"
                | "alac"
                | "wma"
                | "mp4"
        ) {
            break;
        }
        s = base.trim_end()
    }
    s
}
fn credit(s: &str) -> bool {
    [
        "feat ",
        "ft ",
        "featuring ",
        "pri uch ",
        "pri uchast ",
        "pri uchastii ",
    ]
    .iter()
    .any(|prefix| s.starts_with(prefix))
}
fn clean(title: &str) -> String {
    let lower = title.to_lowercase();
    let mut remaining = strip_extensions(lower.trim());
    let mut kept = String::new();
    while let Some((head, tail)) = remaining.split_once(['(', '[', '【']) {
        let Some((note, rest)) = tail.split_once([')', ']', '】']) else {
            break;
        };
        kept.push_str(head);
        let tag = key(note);
        let version = tag.split_whitespace().any(|v| {
            matches!(
                v,
                "remix"
                    | "remiks"
                    | "live"
                    | "acoustic"
                    | "instrumental"
                    | "cover"
                    | "karaoke"
                    | "sped"
                    | "slowed"
                    | "reverb"
                    | "remaster"
                    | "remastered"
            )
        });
        let decoration = tag.split_whitespace().any(|v| {
            matches!(
                v,
                "official"
                    | "audio"
                    | "lyrics"
                    | "lyric"
                    | "visualizer"
                    | "visualiser"
                    | "videoklip"
                    | "hq"
                    | "hd"
                    | "4k"
            ) || v.starts_with("ofitsialn")
        }) || ["music video", "tekst pesni", "320kbps", "320 kbps"]
            .iter()
            .any(|s| tag.contains(s));
        if version || !(decoration || credit(&tag)) {
            kept.push(' ');
            kept.push_str(note)
        }
        kept.push(' ');
        remaining = rest;
    }
    kept.push_str(remaining);
    let mut name = key(strip_extensions(kept.trim()));
    for suffix in [
        " official music video",
        " official music audio",
        " official audio",
        " official video",
        " official",
        " lyric video",
        " lyrics video",
        " visualizer",
        " visualiser",
        " ofitsialnyy klip",
        " 320 kbps",
        " 320kbps",
        " hd",
        " hq",
        " 4k",
    ] {
        if let Some(base) = name.strip_suffix(suffix) {
            return base.to_owned();
        }
    }
    for (i, _) in name.match_indices(' ') {
        if credit(&name[i + 1..]) {
            name.truncate(i);
            break;
        }
    }
    name
}

pub struct Recording {
    id: String,
    artist: String,
    title: String,
    duration: Option<f64>,
    code: Option<String>,
}
impl From<&Track> for Recording {
    fn from(t: &Track) -> Self {
        Self {
            id: t.id.clone(),
            artist: t.artist.clone(),
            title: t.title.clone(),
            duration: t.duration.filter(|x| x.is_finite() && *x > 0.),
            code: isrc(t),
        }
    }
}
pub struct Matcher(Recording);
impl Matcher {
    pub fn new(t: &Track) -> Self {
        let mut r = Recording::from(t);
        r.title = clean(&r.title);
        r.artist = key(&r.artist);
        Self(r)
    }
    pub fn score(&self, c: &Recording) -> u8 {
        let t = &self.0;
        if t.id == c.id || c.id.is_empty() {
            return 0;
        }
        if t.code.is_some() && t.code == c.code {
            return 100;
        }
        if t.title.is_empty()
            || t.artist.is_empty()
            || t.artist != key(&c.artist)
            || t.title != clean(&c.title)
        {
            return 0;
        }
        match (t.duration, c.duration) {
            (Some(a), Some(b)) if (a - b).abs() <= 5f64.max(a * 0.035) => 90,
            (Some(_), Some(_)) => 0,
            _ => 65,
        }
    }
    pub fn ranked(&self, rows: impl IntoIterator<Item = Recording>) -> Vec<(u8, String)> {
        let mut found = Vec::new();
        for row in rows {
            let rank = self.score(&row);
            if rank > 0 {
                found.push((rank, row.id))
            }
        }
        limit(&mut found);
        found
    }
}
pub fn limit(rows: &mut Vec<(u8, String)>) {
    rows.sort_by_key(|v| std::cmp::Reverse(v.0));
    let mut seen = HashSet::new();
    rows.retain(|(_, id)| seen.insert(id.clone()));
    rows.truncate(12)
}

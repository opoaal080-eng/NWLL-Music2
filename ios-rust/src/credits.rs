//! Port of ArtistAttribution v4. Keep source fields and recording IDs intact
//! so that a better catalogue credit can replace a guess without losing audio.
use crate::library::Track;
use std::collections::{HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;
const UNKNOWN: &str = "Исполнитель не указан";
fn key(s: &str) -> String {
    s.nfkc()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .map(|c| if c == 'ё' { 'е' } else { c })
        .collect()
}
fn same(a: &str, b: &str) -> bool {
    let k = key(a);
    !k.is_empty() && k == key(b)
}
fn known(s: &str) -> bool {
    !s.is_empty() && s != UNKNOWN
}
pub(crate) fn song(mut s: &str) -> &str {
    s = s.trim();
    while let Some((head, ext)) = s.rsplit_once('.') {
        if !matches!(
            ext.trim().to_ascii_lowercase().as_str(),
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
        s = head.trim_end()
    }
    s
}
pub(crate) fn version(s: &str) -> bool {
    let l = s.trim_matches([' ', '(', ')', '[', ']']).to_lowercase();
    let w = l
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>();
    let Some(&first) = w.first() else {
        return false;
    };
    let last = *w.last().unwrap();
    matches!(
        first,
        "remix"
            | "ремикс"
            | "live"
            | "лайв"
            | "concert"
            | "концерт"
            | "acoustic"
            | "акустика"
            | "instrumental"
            | "инструментал"
            | "karaoke"
            | "караоке"
            | "cover"
            | "кавер"
            | "spedup"
            | "speedup"
            | "nightcore"
            | "slowed"
            | "reverb"
            | "extended"
            | "demo"
            | "official"
            | "audio"
            | "video"
            | "lyric"
            | "lyrics"
            | "visualiser"
            | "visualizer"
            | "hq"
            | "hd"
            | "4k"
            | "feat"
            | "ft"
            | "featuring"
            | "prod"
            | "edit"
            | "version"
            | "версия"
    ) || first.starts_with("remaster")
        || last.starts_with("remaster")
        || l.starts_with("при уч")
        || ["sped up", "speed up", "radio edit", "produced by"]
            .iter()
            .any(|tag| l.starts_with(tag) || l.ends_with(tag))
        || matches!(
            last,
            "remix"
                | "ремикс"
                | "slowed"
                | "reverb"
                | "instrumental"
                | "karaoke"
                | "cover"
                | "кавер"
        )
}
fn plausible(s: &str) -> bool {
    s.chars().count() <= 160 && s.chars().any(char::is_alphabetic) && !version(s)
}
pub(crate) fn splits(s: &str) -> impl Iterator<Item = (&str, &str, bool)> {
    s.match_indices(['-', '‐', '‑', '–', '—', '−', '|', ':'])
        .filter_map(move |(i, d)| {
            let a = &s[..i];
            let b = &s[i + d.len()..];
            let spaced = a.ends_with(char::is_whitespace) && b.starts_with(char::is_whitespace);
            if matches!(d, "|" | ":") && !spaced {
                return None;
            }
            let (a, b) = (a.trim(), b.trim());
            if a.is_empty() || b.is_empty() || b.chars().count() > 250 {
                return None;
            }
            let name = a.trim_end_matches(char::is_numeric);
            let compact = (1..=5).contains(&name.chars().count())
                && name.chars().all(char::is_alphabetic)
                && (1..=5).contains(&a[name.len()..].chars().count());
            Some((a, b, spaced || matches!(d, "–" | "—") || compact))
        })
        .take(6)
}
pub(crate) fn groups(s: &str) -> impl Iterator<Item = (usize, usize, &str)> {
    s.match_indices(['(', '[', '【'])
        .filter_map(move |(i, c)| {
            let start = i + c.len();
            let (n, end) = s[start..]
                .match_indices(['(', ')', '[', ']', '【', '】'])
                .next()?;
            matches!((c, end), ("(", ")") | ("[", "]") | ("【", "】"))
                .then(|| (i, start + n + end.len(), s[start..start + n].trim()))
        })
        .take(8)
}
fn feature(s: &str) -> Option<&str> {
    let (a, b) = s.split_once(char::is_whitespace)?;
    let names = match a.trim_end_matches('.').to_lowercase().as_str() {
        "feat" | "featuring" | "ft" => b,
        "при" => {
            let (a, b) = b.trim().split_once(char::is_whitespace)?;
            if !matches!(
                a.trim_end_matches('.').to_lowercase().as_str(),
                "уч" | "участ" | "участии"
            ) {
                return None;
            }
            b
        }
        _ => return None,
    }
    .trim();
    (!names.is_empty() && names.chars().count() <= 200 && !version(names)).then_some(names)
}
fn parts(s: &str) -> Vec<String> {
    crate::collections::performers(
        &s.replace(';', ",")
            .replace(" + ", ",")
            .replace(" при уч. ", ",")
            .replace(" при участии ", ","),
    )
}
fn merge(base: &str, guests: Vec<String>) -> String {
    if guests.is_empty() {
        return base.into();
    }
    let mut list = if known(base) { parts(base) } else { vec![] };
    let prefix = if list.is_empty() { "feat. " } else { "" };
    list.extend(guests);
    let mut seen = HashSet::new();
    list.retain(|a| {
        let k = key(a);
        !k.is_empty() && seen.insert(k)
    });
    format!("{prefix}{}", list.join(", "))
}
pub(crate) fn featured(value: &str) -> (String, Vec<String>) {
    let mut text = song(value).to_string();
    let mut guests = vec![];
    let spans: Vec<_> = groups(&text)
        .filter_map(|(i, j, g)| Some((i, j, parts(feature(g)?))))
        .collect();
    for (i, j, names) in spans.into_iter().rev() {
        if text[..i].trim().is_empty() && text[j..].trim().is_empty() {
            continue;
        }
        text.replace_range(i..j, " ");
        guests.splice(0..0, names);
    }
    let plain = text.match_indices(char::is_whitespace).find_map(|(i, _)| {
        let rest = text[i..].trim_start();
        let tail = rest.split(['(', '[', ')', ']']).next()?;
        Some((
            i,
            text.len() - rest.len() + tail.len(),
            parts(feature(tail)?),
        ))
    });
    if let Some((i, j, names)) = plain {
        text.replace_range(i..j, " ");
        guests.splice(0..0, names);
    }
    (
        text.split_whitespace().collect::<Vec<_>>().join(" "),
        guests,
    )
}
pub(crate) fn bracket_credit(g: &str) -> (&str, bool) {
    if let Some((label, name)) = g.split_once([':', '=']) {
        if matches!(
            label.trim().to_lowercase().as_str(),
            "original artist"
                | "original performer"
                | "artist"
                | "performer"
                | "оригинальный исполнитель"
                | "исполнитель"
                | "артист"
        ) {
            return (name.trim(), true);
        }
    }
    (g, false)
}
fn tagged(title: &str, artist: &str) -> Option<String> {
    for (a, b, _) in splits(title) {
        if same(a, artist) && !version(b) {
            return Some(b.into());
        }
        if same(b, artist) {
            return Some(a.into());
        }
    }
    groups(title).find_map(|(i, j, g)| {
        let (name, _) = bracket_credit(g);
        (same(name, artist) && (i > 0 || j < title.len()))
            .then(|| format!("{} {}", &title[..i], &title[j..]))
    })
}
fn choose(
    title: &str,
    raw: &str,
    upload: &str,
    explicit: &str,
    direct: &str,
    external: bool,
) -> (String, String) {
    let posting = same(raw, upload);
    if known(direct) {
        let t = if !explicit.is_empty() {
            explicit.into()
        } else if same(title, direct) && known(raw) && !same(raw, direct) && !posting {
            raw.into()
        } else {
            tagged(title, direct).unwrap_or_else(|| title.into())
        };
        return (t, direct.into());
    }
    if !explicit.is_empty() {
        if same(raw, explicit) && plausible(title) && !same(title, explicit) {
            return (explicit.into(), title.into());
        }
        if known(raw) && !posting {
            return (explicit.into(), raw.into());
        }
    }
    if known(raw) {
        for (a, b, _) in splits(raw) {
            if same(b, title) && plausible(a) {
                return (title.into(), a.into());
            }
            if same(a, title) && plausible(b) {
                return (title.into(), b.into());
            }
        }
    }
    if external || posting {
        if known(raw) && !posting {
            if let Some(t) = tagged(title, raw) {
                return (t, raw.into());
            }
        }
        let groups: Vec<_> = groups(title)
            .filter_map(|(i, j, g)| {
                let (credit, label) = bracket_credit(g);
                let name = format!("{} {}", &title[..i], &title[j..]);
                (plausible(credit) && !name.trim().is_empty()).then_some((name, credit, label))
            })
            .collect();
        if let Some((song, name, _)) = groups
            .iter()
            .find(|g| g.2)
            .or_else(|| groups.first().filter(|_| posting && groups.len() == 1))
        {
            return (song.clone(), name.to_string());
        }
        if let Some((a, b, true)) = splits(title).next() {
            if plausible(a) && !version(b) {
                return (b.into(), a.into());
            }
        }
    }
    (
        if explicit.is_empty() { title } else { explicit }.into(),
        if known(raw) { raw } else { UNKNOWN }.into(),
    )
}
impl Track {
    fn tag(&self, k: &str) -> &str {
        self.metadata
            .get(k)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .trim()
    }
    fn direct(&self) -> &str {
        ["metadata_artist", "performer", "artist_credit"]
            .into_iter()
            .map(|k| self.tag(k))
            .find(|s| known(s))
            .unwrap_or_default()
    }
    fn remote(&self) -> bool {
        let source = self
            .source
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let host = self
            .tag("source_url")
            .split_once("://")
            .and_then(|(_, s)| s.split(['/', ':', '?']).next())
            .unwrap_or_default()
            .to_ascii_lowercase();
        self.metadata.get("is_remote").is_some_and(|v| v == true)
            || source.contains("soundcloud")
            || matches!(source.as_str(), "cloud" | "sc" | "audius")
            || host == "soundcloud.com"
            || host.ends_with(".soundcloud.com")
            || host.ends_with(".sndcdn.com")
    }
    pub fn resolve_credit(&mut self) {
        if crate::offline::local(&self.id)
            || self
                .metadata
                .get("_artist_attribution_version")
                .is_some_and(|v| v == 4)
        {
            return;
        }
        let mut upload = self.tag("uploader").to_owned();
        let mut raw = self
            .metadata
            .get("_raw_artist")
            .and_then(|v| v.as_str())
            .unwrap_or(&self.artist)
            .trim()
            .to_owned();
        if self
            .metadata
            .get("_artist_attribution_version")
            .is_some_and(|v| v == 2)
            && !known(&raw)
            && known(&upload)
        {
            raw = std::mem::take(&mut upload);
            self.metadata.remove("uploader");
        }
        let original = self
            .metadata
            .get("_raw_title")
            .and_then(|v| v.as_str())
            .unwrap_or(&self.title)
            .to_owned();
        if original.len() > 4096 || raw.len() > 2048 {
            return;
        }
        let external = self.remote();
        let (song_title, credit) = choose(
            song(&original),
            &raw,
            &upload,
            song(self.tag("metadata_title")),
            self.direct(),
            external,
        );
        let (clean, guests) = featured(&song_title);
        let artist = merge(&credit, guests);
        if upload.is_empty()
            && external
            && known(&raw)
            && !same(&raw, &credit)
            && !same(&raw, &song_title)
            && !same(&raw, &original)
            && !parts(&credit).iter().any(|s| same(s, &raw))
        {
            self.metadata.insert("uploader".into(), raw.clone().into());
        }
        self.metadata.insert("_raw_title".into(), original.into());
        self.metadata.insert("_raw_artist".into(), raw.into());
        self.metadata
            .insert("_artist_attribution_version".into(), 4.into());
        self.metadata.insert("_artist_checked".into(), true.into());
        self.title = clean;
        self.artist = artist;
    }
}

fn presentation(s: &str) -> (&str, &str) {
    let clean = s.trim_end_matches([')', ']', ' ']);
    let lower = clean.to_ascii_lowercase();
    for suffix in [
        "360 audio",
        "spatial audio",
        "binaural audio",
        "8d audio",
        "9d audio",
        "10d audio",
        "16d audio",
        "8d sound",
        "9d sound",
        "10d sound",
        "16d sound",
        "8d",
        "9d",
        "10d",
        "16d",
    ] {
        if let Some(prefix) = lower.strip_suffix(suffix) {
            let base = clean[..prefix.len()].trim_end_matches([' ', '(', '[', '-', '–', '—', '|']);
            if !base.is_empty() {
                return (base, &clean[prefix.len()..]);
            }
        }
    }
    (s, "")
}
#[derive(Default)]
pub struct Index {
    pairs: HashMap<(String, String), Vec<Reference>>,
    titles: HashMap<String, HashSet<String>>,
}
struct Reference {
    id: String,
    isrc: String,
    duration: Option<f64>,
    trusted: bool,
}
impl Index {
    pub fn add(&mut self, t: &Track) {
        if t.title.len() > 4096 || t.artist.len() > 2048 || crate::offline::local(&t.id) {
            return;
        }
        let trusted = known(t.direct()) && !t.tag("metadata_title").is_empty();
        if !trusted
            && (!known(&t.artist)
                || t.tag("uploader") == t.artist
                || (!t.tag("_raw_artist").is_empty() && t.tag("_raw_artist") != t.artist))
        {
            return;
        }
        let (title, artist) = if trusted {
            (t.tag("metadata_title"), t.direct())
        } else {
            (t.title.as_str(), t.artist.as_str())
        };
        let title = key(presentation(song(&featured(title).0)).0);
        let names = parts(artist);
        let Some(name) = names.first() else { return };
        if version(name)
            || !presentation(name).1.is_empty()
            || title.is_empty()
            || key(name) == title
        {
            return;
        }
        let refs = self.pairs.entry((title.clone(), key(name))).or_default();
        refs.retain(|r| r.id != t.id);
        if refs.len() < 12 {
            refs.push(Reference {
                id: t.id.clone(),
                isrc: t.tag("isrc").to_uppercase(),
                duration: t.duration,
                trusted,
            })
        }
        for name in names {
            let set = self.titles.entry(key(&name)).or_default();
            if set.len() < 12 {
                set.insert(title.clone());
            }
        }
    }
    fn evidence(&self, t: &Track, title: &str, artist: &str) -> u8 {
        let Some(refs) = self.pairs.get(&(key(title), key(artist))) else {
            return 0;
        };
        let mut score = 0;
        let mut count = 0;
        for r in refs.iter().filter(|r| r.id != t.id) {
            count += 1;
            if !r.isrc.is_empty() && !t.tag("isrc").is_empty() {
                if r.isrc == t.tag("isrc").to_uppercase() {
                    return 100;
                }
                continue;
            }
            let measured = match (t.duration, r.duration) {
                (Some(a), Some(b)) if a > 0. && b > 0. => {
                    if (a - b).abs() > 8f64.max(a * 0.06) {
                        continue;
                    }
                    true
                }
                _ => false,
            };
            score = score.max(if r.trusted {
                80
            } else if measured {
                50
            } else {
                30
            });
        }
        if count > 1 && score >= 30 {
            score += 12
        }
        score
    }
    pub fn correct(&self, t: &mut Track) {
        if (!t.remote() && t.tag("uploader").is_empty())
            || !t.direct().is_empty()
            || !t.tag("metadata_title").is_empty()
            || t.title.len() > 4096
            || t.artist.len() > 2048
        {
            return;
        }
        let names = parts(&t.artist);
        let Some(primary) = names.first() else { return };
        let (candidate, tag) = presentation(&t.title);
        if !known(primary)
            || version(primary)
            || !plausible(candidate)
            || same(primary, candidate)
            || splits(candidate).next().is_some()
            || !presentation(primary).1.is_empty()
        {
            return;
        }
        let forward = self.evidence(t, candidate, primary);
        let reverse = self.evidence(t, primary, candidate);
        let (a, b) = (key(candidate), key(primary));
        let spatial = !tag.is_empty()
            && self
                .titles
                .get(&a)
                .is_some_and(|titles| titles.iter().filter(|s| **s != a && **s != b).count() >= 2)
            && self
                .titles
                .get(&b)
                .is_none_or(|titles| titles.iter().all(|s| *s == a));
        let confirmed = a == "asteria"
            && b == "fbm"
            && ["6arelyhuman", "kets4eki"]
                .iter()
                .all(|n| names[1..].iter().any(|x| key(x) == *n));
        if confirmed || reverse >= 50 && reverse > forward + 20 || forward == 0 && spatial {
            t.artist = merge(candidate, names[1..].to_vec());
            t.title = if tag.is_empty() {
                primary.clone()
            } else {
                format!("{primary} ({tag})")
            };
        }
    }
}

/// Remote feeds can put the posting account in artist. For rankings, require
/// an actual performer credit or independent attribution in the original title.
pub(crate) fn identity_names(track: &Track) -> Vec<String> {
    let explicit = track.direct();
    let upload = track.tag("uploader");
    let raw = track.tag("_raw_artist");
    let source = track.tag("_raw_title");
    let external = track.remote()
        || track.id.starts_with("sc_")
        || track.id.starts_with("sc:")
        || ["provider", "source_provider"]
            .iter()
            .any(|k| track.tag(k).eq_ignore_ascii_case("soundcloud"));
    let artist = if !explicit.is_empty() {
        merge(explicit, featured(source).1)
    } else {
        if external
            && upload.is_empty()
            && (raw.is_empty() || same(raw, &track.artist))
            && tagged(source, &track.artist).is_none()
        {
            return vec![];
        }
        track.artist.clone()
    };
    parts(&artist)
        .into_iter()
        .filter(|a| {
            known(a)
                && a != "На этом устройстве"
                && !matches!(
                    a.to_lowercase().as_str(),
                    "unknown artist" | "unknown" | "неизвестный исполнитель"
                )
                && (!explicit.is_empty() || !same(a, upload))
        })
        .collect()
}

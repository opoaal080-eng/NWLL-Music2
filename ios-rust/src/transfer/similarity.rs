use super::*;
use crate::{
    credits::{bracket_credit, featured, groups, song},
    search::{key, phonetic},
};
use std::collections::BTreeSet;

pub(super) fn artists(s: &str) -> Vec<String> {
    let mut out = vec![];
    for part in s.split([',', '&', ';', '/', '+']) {
        let mut words = vec![];
        let mut iter = part.split_whitespace().peekable();
        while let Some(w) = iter.next() {
            let token = w
                .trim_start_matches(['(', '[', '【'])
                .trim_end_matches('.')
                .to_lowercase();
            let ru = token == "при"
                && iter.peek().is_some_and(|x| {
                    matches!(
                        x.trim_end_matches('.').to_lowercase().as_str(),
                        "уч" | "участ" | "участии"
                    )
                });
            if !words.is_empty()
                && iter.peek().is_some()
                && (ru
                    || matches!(
                        token.as_str(),
                        "feat" | "ft" | "featuring" | "x" | "и" | "with"
                    ))
            {
                if ru {
                    iter.next();
                }
                out.push(words.join(" "));
                words.clear()
            } else {
                words.push(w)
            }
        }
        if !words.is_empty() {
            out.push(words.join(" "))
        }
    }
    out
}
fn markers(s: &str) -> BTreeSet<&'static str> {
    let mut tags = BTreeSet::new();
    for w in s.split_whitespace() {
        let name = match w {
            "remix" | "remiks" => "remix",
            "live" | "concert" => "live",
            "acoustic" => "acoustic",
            "instrumental" => "instrumental",
            "karaoke" => "karaoke",
            "cover" | "kaver" => "cover",
            "spedup" | "speedup" | "nightcore" => "sped",
            "slowed" => "slowed",
            "reverb" => "reverb",
            "extended" => "extended",
            "demo" => "demo",
            _ if w.starts_with("remaster") => "remaster",
            _ if w.starts_with("akust") => "acoustic",
            _ if w.starts_with("kontsert") => "live",
            _ if w.starts_with("zamedlen") => "slowed",
            _ => continue,
        };
        tags.insert(name);
    }
    for (label, name) in [
        ("radio edit", "radio"),
        ("clean version", "clean"),
        ("sped up", "sped"),
        ("speed up", "sped"),
    ] {
        if s.contains(label) {
            tags.insert(name);
        }
    }
    tags
}
fn promo(s: &str) -> bool {
    [
        "official",
        "music video",
        "audio",
        "lyric",
        "visualizer",
        "visualiser",
        "ofitsialn",
        "videoklip",
        "tekst pesni",
        "320 kbps",
        "320kbps",
        "hq",
        "hd",
        "4k",
    ]
    .iter()
    .any(|a| s.contains(a))
}
pub(super) fn clean(raw: &str) -> String {
    let mut s = song(raw).to_string();
    let ranges: Vec<_> = groups(&s)
        .filter(|(_, _, g)| {
            let k = key(g);
            markers(&k).is_empty() && promo(&k)
        })
        .map(|(i, j, _)| i..j)
        .collect();
    for r in ranges.into_iter().rev() {
        s.replace_range(r, " ")
    }
    let low = s.to_lowercase();
    for suffix in [
        "official music video",
        "official music audio",
        "official video",
        "official audio",
        "official",
        "lyrics video",
        "lyric video",
        "visualizer",
        "visualiser",
        "официальный клип",
        "320 kbps",
        "320kbps",
        "hq",
        "hd",
        "4k",
    ] {
        if low
            .strip_suffix(suffix)
            .is_some_and(|prefix| prefix.ends_with(char::is_whitespace))
        {
            s.truncate(
                s.char_indices()
                    .rev()
                    .nth(suffix.chars().count() - 1)
                    .unwrap()
                    .0,
            );
            break;
        }
    }
    let s = featured(&s).0;
    song(&s)
        .trim_matches(|c: char| c.is_whitespace() || "-–—|:".contains(c))
        .into()
}
fn year(s: &str) -> bool {
    s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit())
}
#[derive(Default)]
struct Title {
    core: String,
    versions: BTreeSet<&'static str>,
    detail: String,
}
fn title(raw: &str) -> Title {
    let mut s = clean(raw);
    let mut versions = BTreeSet::new();
    let mut details = vec![];
    let mut extract = |label: &str| {
        let k = key(label);
        let tags = markers(&k);
        if tags.is_empty() {
            return false;
        }
        if tags.contains("remix") {
            let detail = k
                .split_whitespace()
                .filter(|w| {
                    !year(w)
                        && !matches!(
                            *w,
                            "remix"
                                | "remiks"
                                | "version"
                                | "versiya"
                                | "mix"
                                | "official"
                                | "audio"
                                | "video"
                                | "hq"
                                | "hd"
                        )
                })
                .collect::<Vec<_>>()
                .join(" ");
            if !detail.is_empty() {
                details.push(detail)
            }
        }
        versions.extend(tags);
        true
    };
    if let Some((i, _)) = s
        .match_indices(['-', '–', '—', '|', ':'])
        .find(|(i, d)| s[..*i].ends_with(' ') && s[*i + d.len()..].starts_with(' '))
    {
        if extract(&s[i..]) {
            s.truncate(i)
        }
    }
    let ranges: Vec<_> = groups(&s)
        .filter(|(_, _, g)| extract(g))
        .map(|(i, j, _)| i..j)
        .collect();
    for r in ranges.into_iter().rev() {
        s.replace_range(r, "")
    }
    for (i, _) in s.match_indices(' ') {
        let tail = key(&s[i..]);
        if matches!(
            tail.as_str(),
            "remix"
                | "remiks"
                | "live"
                | "acoustic"
                | "instrumental"
                | "karaoke"
                | "cover"
                | "sped up"
                | "speed up"
                | "spedup"
                | "speedup"
                | "nightcore"
                | "slowed"
                | "slowed reverb"
                | "remaster"
                | "remastered"
                | "radio edit"
                | "extended"
                | "demo"
        ) || tail
            .split_once(' ')
            .is_some_and(|(x, y)| matches!(x, "remaster" | "remastered") && year(y))
        {
            extract(&s[i..]);
            s.truncate(i);
            break;
        }
    }
    details.sort();
    Title {
        core: key(&s),
        versions,
        detail: details.join(" "),
    }
}
pub(super) struct Variant {
    title: Title,
    pub artist: String,
    pub credits: Vec<String>,
    embedded: bool,
    loose: bool,
}
impl Variant {
    pub fn core(&self) -> &str {
        &self.title.core
    }
}
pub(super) struct Meta {
    pub id: String,
    pub variants: Vec<Variant>,
    pub isrc: Option<String>,
    pub duration: Option<f64>,
}
impl Meta {
    pub fn new(t: &Track) -> Self {
        let field = |k: &str| {
            t.metadata
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        let mut s = song(&t.title).to_owned();
        let v = field("version");
        if !v.is_empty() && !key(&s).contains(&key(v)) {
            s += &format!(" ({v})")
        }
        let mut variants = vec![];
        let mut seen = HashSet::new();
        let mut add = |name: &str, a: &str, embedded, loose| {
            let artist = key(a);
            if artist.is_empty() || artist == key("Исполнитель не указан") {
                return;
            }
            let title = title(name);
            if title.core.is_empty()
                || !seen.insert((title.core.clone(), artist.clone(), title.versions.clone()))
            {
                return;
            }
            let mut unique = HashSet::new();
            let credits = artists(a)
                .iter()
                .map(|x| key(x))
                .filter(|x| !x.is_empty() && unique.insert(x.clone()))
                .collect();
            variants.push(Variant {
                artist,
                title,
                credits,
                embedded,
                loose,
            })
        };
        for a in [
            t.artist.as_str(),
            field("performer"),
            field("artist_credit"),
            field("metadata_artist"),
        ] {
            add(&s, a, false, false)
        }
        for (i, d) in s
            .match_indices(['-', '‐', '‑', '–', '—', '−', '|', ':'])
            .take(6)
        {
            let (a, b) = (&s[..i], &s[i + d.len()..]);
            let loose = !a.ends_with(char::is_whitespace) || !b.starts_with(char::is_whitespace);
            if loose && matches!(d, "|" | ":") {
                continue;
            }
            add(b, a, true, loose);
            add(a, b, true, loose)
        }
        for (i, j, g) in groups(&s) {
            let a = bracket_credit(g).0;
            let k = key(a);
            if a.chars().count() > 160
                || year(a)
                || !markers(&k).is_empty()
                || promo(&k)
                || k.split_whitespace().any(|w| {
                    matches!(
                        w,
                        "video"
                            | "feat"
                            | "ft"
                            | "featuring"
                            | "prod"
                            | "produced"
                            | "edit"
                            | "version"
                            | "versiya"
                    )
                })
                || k.contains("pri uch")
            {
                continue;
            }
            add(&format!("{} {}", &s[..i], &s[j..]), a, true, true)
        }
        Self {
            id: t.id.clone(),
            variants,
            isrc: prepare::code(field("isrc")),
            duration: t.duration.filter(|x| *x > 0. && *x < 86400.),
        }
    }
}
pub(super) fn grams(s: &str) -> HashSet<String> {
    let cs: Vec<_> = s.chars().filter(|c| *c != ' ').take(96).collect();
    cs.windows(cs.len().clamp(1, 3))
        .map(|w| w.iter().collect())
        .collect()
}
fn sim(a: &str, b: &str) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.;
    }
    if a == b {
        return 1.;
    }
    let a: Vec<_> = a.chars().take(180).collect();
    let b: Vec<_> = b.chars().take(180).collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut older = prev.clone();
    let mut row = prev.clone();
    for i in 1..=a.len() {
        row[0] = i;
        for j in 1..=b.len() {
            row[j] = (row[j - 1] + 1)
                .min(prev[j] + 1)
                .min(prev[j - 1] + usize::from(a[i - 1] != b[j - 1]));
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                row[j] = row[j].min(older[j - 2] + 1)
            }
        }
        std::mem::swap(&mut older, &mut prev);
        std::mem::swap(&mut prev, &mut row)
    }
    1. - prev[b.len()] as f64 / a.len().max(b.len()) as f64
}
fn tokens(a: &str, b: &str) -> f64 {
    fn recall(a: &str, b: &str) -> f64 {
        a.split_whitespace()
            .map(|x| b.split_whitespace().map(|y| sim(x, y)).fold(0., f64::max))
            .sum::<f64>()
            / a.split_whitespace().count().max(1) as f64
    }
    recall(a, b).min(recall(b, a))
}
pub(super) struct Pair {
    pub f: [f64; 16],
    pub score: f64,
    pub version: bool,
}
fn flag(b: bool) -> f64 {
    u8::from(b) as f64
}
impl Meta {
    fn compare(&self, other: &Self) -> Option<Pair> {
        let mut best = None;
        let mut rank = f64::NEG_INFINITY;
        let mut duration = 0.5;
        if let (Some(a), Some(b)) = (self.duration, other.duration) {
            duration = (1. - (a - b).abs() / (a * 0.08).max(12.)).max(0.)
        }
        let known = self.duration.is_some() && other.duration.is_some();
        for a in &self.variants {
            for b in &other.variants {
                let (x, y) = (a.core(), b.core());
                let (cx, cy) = (x.replace(' ', ""), y.replace(' ', ""));
                if (a.loose || b.loose)
                    && ((a.artist != b.artist
                        && !(a.credits.len() == b.credits.len()
                            && a.credits.iter().all(|v| b.credits.contains(v))))
                        || cx != cy)
                {
                    continue;
                }
                let compact = sim(&cx, &cy);
                let token = tokens(x, y);
                let title = compact.max(sim(x, y)).max(0.99 * token);
                let at = tokens(&a.artist, &b.artist);
                let full = sim(&a.artist, &b.artist).max(at);
                let mut artist = full;
                let mut exact = a.artist == b.artist;
                let mut primary = 0.;
                for (i, u) in a.credits.iter().enumerate() {
                    for (j, v) in b.credits.iter().enumerate() {
                        if i == 0 || j == 0 {
                            let s = sim(u, v).max(sim(&phonetic(u), &phonetic(v)) * 0.99);
                            artist = artist.max(s);
                            exact |= u == v;
                            if i + j == 0 {
                                primary = s
                            }
                        }
                    }
                }
                let (ta, tb) = (&a.title, &b.title);
                let conflict = ta
                    .versions
                    .symmetric_difference(&tb.versions)
                    .any(|s| *s != "remaster")
                    || (!ta.detail.is_empty()
                        && !tb.detail.is_empty()
                        && sim(&ta.detail, &tb.detail) < 0.92);
                let score =
                    0.64 * title + 0.30 * artist + 0.06 * if known { duration } else { 0.8 };
                if score - flag(conflict) > rank {
                    rank = score - flag(conflict);
                    let (g, h) = (grams(x), grams(y));
                    let dice = 2. * g.intersection(&h).count() as f64 / (g.len() + h.len()) as f64;
                    best = Some(Pair {
                        score,
                        version: conflict,
                        f: [
                            title,
                            compact,
                            token,
                            dice,
                            artist,
                            full,
                            at,
                            duration,
                            flag(known),
                            flag(cx == cy),
                            flag(exact),
                            primary,
                            flag(ta.versions == tb.versions && !conflict),
                            flag(b.embedded),
                            flag(self.isrc.is_some() && self.isrc == other.isrc),
                            (cx.chars().count() as f64 / 16.).min(1.),
                        ],
                    })
                }
            }
        }
        best
    }
    pub fn valid(&self, b: &Self) -> Option<Pair> {
        if self.isrc.is_some() && b.isrc.is_some() && self.isrc != b.isrc {
            return None;
        }
        if let (Some(x), Some(y)) = (self.duration, b.duration) {
            if (x - y).abs() > 15f64.max(x * 0.12) {
                return None;
            }
        }
        self.compare(b).filter(|p| !p.version)
    }
    pub fn same(&self, b: &Self) -> bool {
        if self.isrc.is_some() && b.isrc.is_some() {
            return self.isrc == b.isrc;
        }
        if let (Some(x), Some(y)) = (self.duration, b.duration) {
            if (x - y).abs() > 3f64.max(x.min(y) * 0.02) {
                return false;
            }
        }
        self.compare(b)
            .is_some_and(|p| !p.version && p.f[9] == 1. && p.f[10] == 1.)
    }
}

use crate::{library::Library, ui::track_names};
use serde::Deserialize;
use std::{
    cell::{OnceCell, RefCell},
    collections::HashMap,
    sync::Arc,
};

struct CachedSummary {
    since: u64,
    now: u64,
    until: u64,
    days: [u64; 7],
    revision: u64,
    totals: Arc<Summary>,
}

#[derive(Default)]
pub struct Identity {
    pub account: bool,
    pub window: usize,
    pub story_period: usize,
    pub selected: u8,
    pub clock: Calendar,
    pub remote: Remote,
    pub refresh_due: bool,
    catalogue: OnceCell<HashMap<String, String>>,
    summary: RefCell<Option<CachedSummary>>,
}
#[derive(Default)]
pub enum Remote {
    #[default]
    Idle,
    Checking(u8),
    Loading,
    Locked,
    Failed,
    Ready(Statistics),
}
impl Remote {
    pub fn pending(&self) -> bool {
        matches!(self, Self::Checking(_) | Self::Loading)
    }
    pub fn checked(&mut self, family: bool, allowed: bool) -> bool {
        if let Self::Checking(mask) = self {
            *mask |= if family { 2 } else { 1 };
            if *mask == 3 {
                if allowed {
                    *self = Self::Loading;
                    return true;
                }
                *self = Self::Locked;
            }
        }
        false
    }
}
#[derive(Deserialize)]
pub struct Statistics {
    pub seconds: f64,
    pub sessions: usize,
    pub months: Vec<Row>,
    pub artists: Vec<Row>,
    pub tracks: Vec<Row>,
}
#[derive(Deserialize)]
#[serde(from = "SourceRow")]
pub struct Row {
    pub name: String,
    pub seconds: f64,
}
#[derive(Deserialize)]
struct SourceRow {
    month: Option<String>,
    artist: Option<String>,
    title: Option<String>,
    seconds: f64,
}
impl From<SourceRow> for Row {
    fn from(r: SourceRow) -> Self {
        Self {
            name: r
                .title
                .or(r.artist)
                .or(r.month)
                .unwrap_or_else(|| "Без названия".into()),
            seconds: r.seconds,
        }
    }
}
/// Calendar boundaries are provided by iOS, including daylight saving transitions.
#[derive(Default)]
pub struct Calendar {
    pub now: u64,
    pub month: u64,
    pub year: u64,
    pub days: [u64; 7],
    pub first_weekday: usize,
    pub thirty: u64,
    pub annual: u64,
}
#[derive(Default)]
pub struct Summary {
    pub seconds: f64,
    pub plays: usize,
    pub week: [f64; 7],
    pub artists: Vec<(String, f64)>,
    pub tracks: Vec<(String, f64)>,
}
fn sorted(values: HashMap<&str, f64>) -> Vec<(String, f64)> {
    let mut list: Vec<_> = values
        .into_iter()
        .map(|(s, n)| (s.into(), n))
        .collect::<Vec<(String, f64)>>();
    list.sort_by(|(a, x), (b, y)| y.total_cmp(x).then(a.cmp(b)));
    list
}
pub fn hours(secs: f64) -> String {
    format!("{:.1} ч", secs.max(0.) / 3600.).replace('.', ",")
}
pub fn minutes(secs: f64) -> String {
    if 0. < secs && secs < 60. {
        "< 1 мин".into()
    } else {
        format!("{} мин", (secs / 60.) as u64)
    }
}
#[derive(Debug, Clone)]
pub struct Card {
    pub title: &'static str,
    pub value: String,
    pub icon: &'static str,
    pub tint: u32,
    pub period: &'static str,
}
impl Library {
    pub fn summary(&self, since: u64) -> Summary {
        self.summary_window(since).0
    }

    fn summary_window(&self, since: u64) -> (Summary, u64) {
        let mut until = u64::MAX;
        let mut stats = Summary::default();
        let clock = &self.session.identity.clock;
        let mut tracks = HashMap::new();
        let mut artists = HashMap::new();
        for (id, at, secs) in self.browse.sessions() {
            if at > clock.now {
                until = until.min(at);
                continue;
            }
            if at < since || !secs.is_finite() || secs <= 0. {
                continue;
            }
            stats.seconds += secs;
            stats.plays += 1;
            *tracks.entry(id).or_default() += secs;
            if let Some(day) = clock.days.iter().rposition(|d| *d <= at) {
                stats.week[day] += secs
            }
        }
        // Resolve once per recording, not once for every play.
        for (id, seconds) in &tracks {
            if let Some(t) = self.tracks.get(*id) {
                for name in crate::credits::identity_names(t) {
                    let k = crate::collections::key(&name);
                    artists.entry(k).or_insert((name, 0.)).1 += *seconds;
                }
            }
        }
        stats.artists = artists.into_values().collect();
        stats
            .artists
            .sort_by(|(a, x), (b, y)| y.total_cmp(x).then(a.cmp(b)));
        stats.tracks = sorted(tracks);
        (stats, until)
    }
    // Retain just the visible period. Calendar changes and live listening
    // must be reflected even if the user never leaves this screen.
    pub(crate) fn ui_summary(&self, since: u64) -> Arc<Summary> {
        let identity = &self.session.identity;
        let clock = &identity.clock;
        let mut slot = identity.summary.borrow_mut();
        let revision = self.browse.revision;
        if let Some(c) = slot.as_ref() {
            if c.since == since
                && c.days == clock.days
                && (c.now..c.until).contains(&clock.now)
                && c.revision == revision
            {
                return Arc::clone(&c.totals);
            }
        }
        let (totals, until) = self.summary_window(since);
        let totals = Arc::new(totals);
        *slot = Some(CachedSummary {
            since,
            days: clock.days,
            now: clock.now,
            until,
            revision,
            totals: Arc::clone(&totals),
        });
        totals
    }

    pub fn stories(&self) -> [Card; 4] {
        let s = &self.session.identity;
        let (period, since) = match s.story_period {
            1 => ("Месяц", s.clock.thirty),
            2 => ("Год", s.clock.annual),
            _ => ("Неделя", s.clock.days[0]),
        };
        let totals = self.ui_summary(since);
        let empty = "Пока нет данных";
        let artist = totals
            .artists
            .first()
            .map_or_else(|| empty.into(), |(a, _)| a.clone());
        let track = totals
            .tracks
            .first()
            .map_or_else(|| empty.into(), |(id, _)| track_names(self, id).0);
        [
            Card {
                title: "Время с музыкой",
                value: hours(totals.seconds),
                icon: "waveform",
                tint: 0x9b48eaff,
                period,
            },
            Card {
                title: "Твой исполнитель",
                value: artist,
                icon: "person.crop.circle",
                tint: 0x277bfaff,
                period,
            },
            Card {
                title: "Твой трек",
                value: track,
                icon: "music.note",
                tint: 0xec407fff,
                period,
            },
            Card {
                title: "Твой музыкальный мир",
                value: crate::ui::track_count(totals.tracks.len()),
                icon: "sparkles",
                tint: 0x5945dcff,
                period,
            },
        ]
    }
}

impl Library {
    /// An aggregate artist label alone may be an uploader. Trust catalogue
    /// credits, not arbitrary channel names from the statistics endpoint.
    pub fn account_statistics(&self, value: serde_json::Value) -> Remote {
        use crate::collections::{key, performers};
        use crate::credits::identity_names;
        let catalogue = self.session.identity.catalogue.get_or_init(|| {
            let mut verified = HashMap::new();
            for t in self
                .tracks
                .values()
                .filter(|t| !crate::offline::local(&t.id))
            {
                for name in identity_names(t) {
                    verified.entry(key(&name)).or_insert(name);
                }
            }
            verified
        });
        // Credits supplied by this response must never vouch for a later response.
        let mut verified = HashMap::new();
        let mut identified = HashMap::<String, (String, f64)>::new();
        for row in value["tracks"].as_array().into_iter().flatten() {
            let id = row["track_id"]
                .as_str()
                .or_else(|| row["id"].as_str())
                .unwrap_or_default();
            let names = if let Some(t) = self.tracks.get(id) {
                identity_names(t)
            } else {
                // A statistics row with only artist/title has no provenance.
                // Use explicit credits or extract a performer from the upload title.
                let mut t = crate::library::Track {
                    id: id.to_owned(),
                    source: Some("cloud".into()),
                    title: row["title"].as_str().unwrap_or_default().into(),
                    artist: row["artist"].as_str().unwrap_or_default().into(),
                    metadata: row.as_object().cloned().unwrap_or_default(),
                    ..Default::default()
                };
                t.resolve_credit();
                identity_names(&t)
            };
            for name in names {
                verified.entry(key(&name)).or_insert_with(|| name.clone());
                let seconds = row["seconds"].as_f64().unwrap_or(0.);
                if seconds > 0. {
                    identified.entry(key(&name)).or_insert((name, 0.)).1 += seconds;
                }
            }
        }
        let Ok(mut stats) = serde_json::from_value::<Statistics>(value) else {
            return Remote::Failed;
        };
        let mut totals = HashMap::<String, (String, f64)>::new();
        for row in stats.artists {
            if row.seconds <= 0. {
                continue;
            }
            for artist in performers(&row.name) {
                let k = key(&artist);
                if let Some(name) = catalogue.get(&k).or_else(|| verified.get(&k)) {
                    totals.entry(k).or_insert_with(|| (name.clone(), 0.)).1 += row.seconds;
                }
            }
        }
        // Top tracks overlap with the aggregate. Never add the same seconds twice.
        for (k, (name, seconds)) in identified {
            let entry = totals.entry(k).or_insert((name, 0.));
            entry.1 = entry.1.max(seconds);
        }
        stats.artists = totals
            .into_values()
            .map(|(name, seconds)| Row { name, seconds })
            .collect();
        stats
            .artists
            .sort_by(|a, b| b.seconds.total_cmp(&a.seconds).then(a.name.cmp(&b.name)));
        Remote::Ready(stats)
    }
}

impl Identity {
    pub(crate) fn invalidate_tracks(&mut self) {
        self.catalogue.take();
        self.summary.get_mut().take();
    }

    /// If a snapshot completes while the account view is fetching, refresh
    /// after the older GET so its response cannot overwrite newer totals.
    pub fn refresh_after_sync(&mut self, synced: bool) -> bool {
        if !self.account {
            return false;
        }
        self.refresh_due |= synced;
        if self.refresh_due && matches!(self.remote, Remote::Ready(_)) {
            self.refresh_due = false;
            return true;
        }
        false
    }
}

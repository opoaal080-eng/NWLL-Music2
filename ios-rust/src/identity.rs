use crate::{library::Library, ui::track_names};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Default)]
pub struct Identity {
    pub account: bool,
    pub window: usize,
    pub story_period: usize,
    pub selected: u8,
    pub clock: Calendar,
    pub remote: Remote,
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
        let mut stats = Summary::default();
        let clock = &self.session.identity.clock;
        let mut tracks = HashMap::new();
        let mut artists = HashMap::new();
        for (id, at, secs) in self.browse.sessions() {
            if at < since || at > clock.now || !secs.is_finite() || secs <= 0. {
                continue;
            }
            stats.seconds += secs;
            stats.plays += 1;
            *tracks.entry(id).or_default() += secs;
            if let Some(t) = self
                .tracks
                .get(id)
                .filter(|t| !t.artist.trim().is_empty() && t.artist != "На этом устройстве")
            {
                *artists.entry(t.artist.trim()).or_default() += secs;
            }
            if let Some(day) = clock.days.iter().rposition(|d| *d <= at) {
                stats.week[day] += secs
            }
        }
        stats.artists = sorted(artists);
        stats.tracks = sorted(tracks);
        stats
    }
    pub fn stories(&self) -> [Card; 4] {
        let s = &self.session.identity;
        let (period, since) = match s.story_period {
            1 => ("Месяц", s.clock.thirty),
            2 => ("Год", s.clock.annual),
            _ => ("Неделя", s.clock.days[0]),
        };
        let totals = self.summary(since);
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

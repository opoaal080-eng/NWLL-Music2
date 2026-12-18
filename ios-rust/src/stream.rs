//! Playback policy shared by the native player and deterministic tests.
use crate::{
    api::{encode, ORIGIN},
    library::Track,
    offline::local,
    playback::Queue,
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    Economy,
    High,
    File,
    Hls,
    Legacy,
}
impl Route {
    pub fn first(track: Option<&Track>, quality: usize, available: bool) -> Self {
        let eligible = track.is_some_and(|t| {
            t.source
                .as_deref()
                .is_some_and(|s| s.to_lowercase().contains("soundcloud"))
                || t.metadata
                    .get("source_url")
                    .and_then(|v| v.as_str())
                    .is_some_and(|u| u.to_lowercase().contains("soundcloud.com/"))
        });
        match quality {
            1 if eligible && available => Self::Economy,
            2 | 3 if eligible && available => Self::High,
            _ => Self::File,
        }
    }
    pub fn fallback(self) -> Option<Self> {
        match self {
            Self::Economy | Self::High => Some(Self::File),
            Self::File => Some(Self::Hls),
            Self::Hls => Some(Self::Legacy),
            Self::Legacy => None,
        }
    }
    pub fn url(self, id: &str) -> Option<String> {
        if id.is_empty() || local(id) {
            return None;
        }
        let id = encode(id);
        let base = format!("{ORIGIN}/api/stream/{id}?cache=1");
        Some(match self {
            Self::File => format!("{base}&format=file"),
            Self::Hls => format!("{base}&format=hls"),
            Self::Legacy => base,
            Self::Economy | Self::High => {
                let quality = if self == Self::High {
                    "high"
                } else {
                    "economy"
                };
                format!("{ORIGIN}/api/audio-quality/stream/{id}?quality={quality}&format=hls")
            }
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::High => "HLS · Высокое",
            Self::Economy => "HLS · Экономное",
            Self::File => "Файловый поток",
            Self::Hls => "HLS",
            Self::Legacy => "Резервный поток",
        }
    }
}

pub fn transient(domain: &str, code: isize) -> bool {
    domain == "NSURLErrorDomain"
        && matches!(
            code,
            -1001 | -1003 | -1004 | -1005 | -1006 | -1009 | -1018 | -1020
        )
}

pub fn target_buffer(setting: u8, stalled: bool, observed: f64, indicated: f64) -> u8 {
    if setting > 0 {
        return setting;
    }
    if stalled {
        return 8;
    }
    if !observed.is_finite() || !indicated.is_finite() || observed <= 0. || indicated <= 0. {
        return 0;
    }
    let ratio = observed / indicated;
    if ratio >= 4. {
        4
    } else if ratio >= 2. {
        6
    } else {
        8
    }
}

/// A future range after a gap does not help the current playback position.
pub fn ahead(position: f64, start: f64, length: f64) -> f64 {
    let end = start + length;
    if !position.is_finite()
        || !start.is_finite()
        || !end.is_finite()
        || length <= 0.
        || start > position + 0.25
        || end < position
    {
        0.
    } else {
        end - position
    }
}

#[derive(Default)]
pub struct Monitor {
    waiting: Option<Instant>,
    check: u64,
    buffered: f64,
    started: bool,
    pub stalled: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub enum State {
    Playing,
    Loading,
    Buffering,
    Timeout,
}
impl Monitor {
    pub fn reset_wait(&mut self) {
        self.waiting = None;
        self.buffered = 0.;
        self.check = 30;
    }
    /// The caller suspends observation during pauses, explicit seeks and retries.
    pub fn poll(&mut self, now: Instant, advancing: bool, buffer: f64) -> State {
        if advancing {
            self.started = true;
            self.reset_wait();
            return State::Playing;
        }
        if self.waiting.is_none() {
            self.waiting = Some(now);
            self.check = 30;
        }
        let elapsed = now
            .saturating_duration_since(self.waiting.unwrap())
            .as_secs();
        if self.started && elapsed >= 2 {
            self.stalled = true;
        }
        if elapsed >= self.check {
            if self.started || elapsed >= 60 || !buffer.is_finite() || buffer <= self.buffered + 0.2
            {
                return State::Timeout;
            }
            self.buffered = buffer;
            self.check = (elapsed + 10).min(60);
        }
        if elapsed >= 2 {
            State::Buffering
        } else {
            State::Loading
        }
    }
}

/// A prepared player must match the exact URL, account session and playback options.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preparation {
    pub epoch: u64,
    pub url: String,
    pub buffer: u8,
}
impl Preparation {
    pub fn reusable(&self, desired: &Self, age: Duration) -> bool {
        self == desired && age < Duration::from_secs(45)
    }
}
pub fn upcoming(queue: &Queue, seed: usize, duration: f64) -> Option<&str> {
    let left = duration - queue.position;
    if queue.remaining > 1
        || (queue.repeat == 2 && !queue.wave)
        || !left.is_finite()
        || !(0.0..=30.).contains(&left)
        || queue.position < 1.
        || duration <= 0.
    {
        return None;
    }
    let id = queue.ids.get(queue.next_index(seed)?)?;
    (!id.is_empty() && !local(id) && Some(id.as_str()) != queue.current()).then_some(id)
}

/// Prefer the current track. Short user buffers and a fully buffered ending
/// can never reach the usual eight-second threshold.
pub fn can_prepare(ahead: f64, remaining: f64, target: u8) -> bool {
    let required = if target == 0 {
        8.
    } else {
        f64::from(target.min(8))
    };
    remaining.is_finite() && remaining > 0. && ahead > 0. && ahead + 0.25 >= required.min(remaining)
}

pub fn reached(position: f64, requested: f64, duration: f64) -> bool {
    let goal = if duration.is_finite() && duration > 0. {
        requested.min(duration)
    } else {
        requested
    };
    position.is_finite() && position >= 0. && position + 0.25 >= goal
}

/// Only show structured codes. Descriptions and URLs can contain signed links.
#[derive(Default)]
pub struct Diagnostics {
    failures: Vec<(Route, String)>,
}
impl Diagnostics {
    pub fn record(&mut self, route: Route, http: isize, domain: &str, code: isize) {
        let detail = if (400..=599).contains(&http) {
            format!("HTTP {http}")
        } else if domain == "timeout" {
            "Время ожидания истекло".into()
        } else if code == 0 {
            "Код недоступен".into()
        } else {
            let kind = match domain {
                "AVFoundationErrorDomain"
                | "NSURLErrorDomain"
                | "CoreMediaErrorDomain"
                | "NSOSStatusErrorDomain" => domain,
                _ => "iOS",
            };
            format!("{kind} {code}")
        };
        if let Some((_, previous)) = self.failures.iter_mut().find(|(r, _)| *r == route) {
            *previous = detail
        } else {
            self.failures.push((route, detail))
        }
    }
    pub fn summary(&self) -> Option<String> {
        (!self.failures.is_empty()).then(|| {
            self.failures
                .iter()
                .map(|(r, message)| format!("{} · {message}", r.name()))
                .collect::<Vec<_>>()
                .join("\n")
        })
    }
}

/// Only the contiguous range containing the live playhead counts, even when
/// the user drags the thumb across a gap to preview a different time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BufferDisplay {
    pub fraction: f64,
    pub seconds: f64,
    pub preparing: bool,
}
impl BufferDisplay {
    pub fn new(position: f64, duration: f64, end: f64, preparing: bool) -> Self {
        let until = if duration.is_finite() && duration > 0. {
            end.min(duration)
        } else {
            end
        };
        if !position.is_finite() || position < 0. || !end.is_finite() || until <= position {
            return Self {
                preparing,
                ..Default::default()
            };
        }
        Self {
            fraction: crate::playback::fraction(until, duration),
            seconds: until - position,
            preparing,
        }
    }
    pub fn caption(self) -> String {
        if self.seconds > 0. {
            format!("Буфер · {:.1} с", self.seconds)
        } else if self.preparing {
            "Загрузка…".into()
        } else {
            String::new()
        }
    }
}

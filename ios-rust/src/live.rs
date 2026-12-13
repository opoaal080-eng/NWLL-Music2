//! Nightwell playback snapshots. The same decoder is used for SSE and GET.
//! Only a local Play can take ownership. Mirroring never starts audio.
use crate::{offline::local, playback::Queue};
use serde::{Deserialize, Serialize};
use serde_json::Value;

// Display-only metadata. Never use a name to establish playback ownership.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaybackDevice {
    pub name: String,
    pub output: String,
}

fn clean(raw: &str) -> String {
    raw.chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(64)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

impl PlaybackDevice {
    pub fn new(name: &str, output: &str) -> Self {
        let name = clean(name);
        let mut output = clean(output);
        if output == name {
            output.clear()
        }
        Self { name, output }
    }
    pub fn local_label(&self) -> &str {
        if self.output.is_empty() {
            &self.name
        } else {
            &self.output
        }
    }
    pub fn headers(&self) -> [(&'static str, String); 2] {
        // Keep the original /state body compatible with strict validators.
        [
            ("X-NW-Playback-Name", crate::api::encode(&self.name)),
            ("X-NW-Playback-Output", crate::api::encode(&self.output)),
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteDevice {
    pub id: String,
    pub device: PlaybackDevice,
}
impl RemoteDevice {
    pub fn label(&self, registry: Option<&crate::access::Registry>) -> String {
        let name = if !self.device.name.is_empty() {
            self.device.name.clone()
        } else {
            registry
                .and_then(|r| {
                    r.devices
                        .iter()
                        .find(|d| d.id == self.id && !d.blocked && !d.current)
                })
                .map(|d| clean(&d.name))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| {
                    match self.id.split_once('_').map(|(prefix, _)| prefix) {
                        Some("ios") => "iPhone / iPad",
                        Some("android") => "Android",
                        Some("win" | "windows") => "Windows",
                        Some("web") => "Браузер",
                        _ => "Другое устройство",
                    }
                    .into()
                })
        };
        if self.device.output.is_empty() || self.device.output == name {
            name
        } else {
            format!("{name} · {}", self.device.output)
        }
    }
}

pub const MAX_EVENT: usize = 1024 * 1024;
#[derive(Default)]
pub struct Events {
    line: Vec<u8>,
    data: Vec<u8>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct InvalidEvent;
impl Events {
    /// Network callbacks can split a UTF-8 scalar or contain several events.
    pub fn push(&mut self, chunk: &[u8]) -> Result<Option<Snapshot>, InvalidEvent> {
        let mut latest: Option<Snapshot> = None;
        for &b in chunk {
            if b != b'\n' {
                if self.line.len() + self.data.len() >= MAX_EVENT + 16 {
                    return Err(InvalidEvent);
                }
                self.line.push(b);
                continue;
            }
            if self.line.last() == Some(&b'\r') {
                self.line.pop();
            }
            if self.line.is_empty() && !self.data.is_empty() {
                let incoming =
                    Snapshot::parse(serde_json::from_slice(&self.data).map_err(|_| InvalidEvent)?)
                        .ok_or(InvalidEvent)?;
                self.data.clear();
                if latest
                    .as_ref()
                    .is_none_or(|s| incoming.revision >= s.revision)
                {
                    latest = Some(incoming)
                }
            } else if let Some(line) = self.line.strip_prefix(b"data:") {
                if !self.data.is_empty() {
                    self.data.push(b'\n')
                }
                self.data
                    .extend_from_slice(line.strip_prefix(b" ").unwrap_or(line));
                if self.data.len() > MAX_EVENT {
                    return Err(InvalidEvent);
                }
            }
            self.line.clear();
        }
        Ok(latest)
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Snapshot {
    pub revision: u64,
    #[serde(default)]
    pub device_id: String,
    #[serde(default, skip_serializing)]
    pub device_name: Option<String>,
    #[serde(default, skip_serializing)]
    pub output_name: Option<String>,
    #[serde(default)]
    pub track_id: String,
    #[serde(default)]
    pub queue: Vec<String>,
    #[serde(default)]
    pub position: f64,
    #[serde(default)]
    pub playing: bool,
    #[serde(default)]
    pub repeat: u8,
    #[serde(default)]
    pub shuffle: bool,
    #[serde(default)]
    pub wave: bool,
    #[serde(default)]
    pub holiday_wave: bool,
}
impl Snapshot {
    pub fn parse(v: Value) -> Option<Self> {
        if v["ok"] == false {
            return None;
        }
        let mut v = v;
        // A malformed optional label must never interrupt audio synchronization.
        for key in ["device_name", "output_name"] {
            if let Some(value) = v.get_mut(key) {
                *value = Value::String(clean(value.as_str().unwrap_or_default()));
            }
        }
        let state: Self = serde_json::from_value(v).ok()?;
        if state.track_id.is_empty() {
            return (state.queue.is_empty() && !state.playing).then_some(state);
        }
        (!state.device_id.is_empty()
            && state.repeat <= 2
            && (0.0..=86400.).contains(&state.position)
            && state.queue.contains(&state.track_id)
            && state.queue.iter().all(|id| !id.is_empty() && !local(id)))
        .then_some(state)
    }
    pub fn local_state(q: &Queue, device: &str, playing: bool, revision: u64) -> Option<Self> {
        let id = q.current().filter(|id| !local(id) && !id.is_empty())?;
        // The server accepts at most 950 IDs. Keep the playing item even in
        // a long playlist, without shortening the actual local queue.
        let mut queue: Vec<_> = q.ids[..q.index]
            .iter()
            .rev()
            .filter(|id| !local(id))
            .take(949)
            .cloned()
            .collect();
        queue.reverse();
        queue.extend(
            q.ids[q.index..]
                .iter()
                .filter(|id| !local(id))
                .take(950)
                .cloned(),
        );
        let trim = queue.len().saturating_sub(950);
        queue.drain(..trim);
        Some(Self {
            revision,
            device_id: device.into(),
            device_name: None,
            output_name: None,
            track_id: id.into(),
            queue,
            playing,
            position: if q.position.is_finite() {
                q.position.clamp(0., 86400.)
            } else {
                0.
            },
            repeat: q.repeat.min(2),
            shuffle: q.shuffle,
            wave: q.wave,
            holiday_wave: false,
        })
    }
    pub fn mirror(&self, q: &mut Queue) -> bool {
        let Some(index) = self.queue.iter().position(|v| *v == self.track_id) else {
            return false;
        };
        let changed =
            q.ids != self.queue || q.current() != Some(&self.track_id) || q.wave != self.wave;
        let redraw = changed
            || q.shuffle != self.shuffle
            || q.repeat != self.repeat
            || q.smart_shuffle
            || q.remaining != 0;
        if changed {
            q.start(&self.queue, index, self.wave)
        }
        q.position = self.position;
        q.shuffle = self.shuffle;
        q.smart_shuffle = false;
        q.repeat = self.repeat;
        q.remaining = 0;
        q.manual.clear();
        redraw
    }
}
#[derive(Default)]
pub struct Replica {
    remote: Option<RemoteDevice>,
    revision: Option<u64>,
    owner: bool,
    claim: bool,
    pending: bool,
    dirty: bool,
    refresh: bool,
}
impl Replica {
    pub fn remote(&self) -> Option<&RemoteDevice> {
        self.remote.as_ref()
    }
    pub fn play(&mut self) {
        self.remote = None;
        if !self.owner {
            self.claim = true
        }
        self.dirty = true;
    }
    pub fn changed(&mut self) {
        self.dirty = true
    }
    pub fn needs_read(&self) -> bool {
        self.refresh
    }
    pub fn publishing(&self) -> bool {
        self.owner || self.claim
    }
    pub fn observe(&mut self, s: &Snapshot, device: &str) -> bool {
        if self.revision.is_some_and(|r| s.revision < r) {
            return false;
        }
        let labels = || {
            PlaybackDevice::new(
                s.device_name.as_deref().unwrap_or_default(),
                s.output_name.as_deref().unwrap_or_default(),
            )
        };
        if self.revision == Some(s.revision) && !self.refresh {
            // A plain GET can win the race with a richer SSE snapshot. Update
            // only its label, without rewinding the clock or replaying audio.
            if let Some(remote) = &mut self.remote {
                if remote.id == s.device_id && s.playing && s.device_name.is_some() {
                    let richer = labels();
                    if !richer.name.is_empty() {
                        remote.device = richer
                    }
                }
            }
            return false;
        }
        self.revision = Some(s.revision);
        self.refresh = false;
        if s.device_id == device {
            self.remote = None;
            // A restored queue on cold launch must not overwrite live state.
            if self.claim && self.pending {
                self.owner = true;
                self.claim = false
            }
            return false;
        }
        if self.claim && !self.pending {
            return false;
        }
        self.remote = s.playing.then(|| RemoteDevice {
            id: s.device_id.clone(),
            device: labels(),
        });
        self.owner = false;
        self.claim = false;
        self.dirty = false;
        true
    }
    pub fn write(
        &mut self,
        q: &Queue,
        device: &str,
        playing: bool,
        periodic: bool,
    ) -> Option<Value> {
        if self.pending
            || self.refresh
            || !self.publishing()
            || !(self.dirty || periodic && playing)
        {
            return None;
        }
        let snapshot = Snapshot::local_state(q, device, playing, self.revision?)?;
        let mut v = serde_json::to_value(snapshot).ok()?;
        v["takeover"] = self.claim.into();
        self.pending = true;
        self.dirty = false;
        Some(v)
    }
    pub fn complete(&mut self, status: isize, revision: Option<u64>) {
        if !std::mem::take(&mut self.pending) {
            return;
        }
        if let Some(r) = revision.filter(|_| (200..300).contains(&status)) {
            if self.revision.is_none_or(|current| r >= current) && self.publishing() {
                self.revision = Some(r);
                self.owner = true;
                self.claim = false
            }
        } else {
            if status == 409 {
                self.owner = false;
                self.claim = false
            }
            self.dirty = true;
            self.refresh = true;
        }
    }
}

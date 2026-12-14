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
    clean_label(raw, 64)
}
fn clean_label(raw: &str, limit: usize) -> String {
    raw.chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(limit)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn source_header(queue: &Queue) -> String {
    crate::api::encode(&clean_label(queue.source_name(), 80))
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
    pub track_id: String,
    pub device: PlaybackDevice,
    pub source: String,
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
    #[serde(default, skip_serializing)]
    pub playback_source: Option<String>,
    #[serde(default)]
    pub track_id: String,
    #[serde(default)]
    pub playing: bool,
    #[serde(default, skip_serializing)]
    pub compact: bool,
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
        if let Some(value) = v.get_mut("playback_source") {
            *value = Value::String(clean_label(value.as_str().unwrap_or_default(), 80));
        }
        let state: Self = serde_json::from_value(v).ok()?;
        if state.track_id.is_empty() {
            return (!state.playing).then_some(state);
        }
        (!state.device_id.is_empty() && !local(&state.track_id)).then_some(state)
    }
    pub fn local_state(q: &Queue, device: &str, playing: bool, revision: u64) -> Option<Self> {
        let id = q.current().filter(|id| !local(id) && !id.is_empty())?;
        Some(Self {
            revision,
            device_id: device.into(),
            device_name: None,
            output_name: None,
            playback_source: None,
            track_id: id.into(),
            playing,
            compact: true,
        })
    }
    pub fn mirror(&self, q: &mut Queue) -> bool {
        if self.track_id.is_empty() || q.current() == Some(&self.track_id) {
            return false;
        }
        // Only the selection is shared. Never replace the listener's queue,
        // playback modes or pending manual requests with another device's.
        q.generation = q.generation.wrapping_add(1);
        q.index = q
            .ids
            .iter()
            .position(|v| v == &self.track_id)
            .unwrap_or_else(|| {
                let at = q.index.saturating_add(1).min(q.ids.len());
                q.ids.insert(at, self.track_id.clone());
                at
            });
        q.position = 0.;
        q.remaining = 0;
        q.manual.remove(&self.track_id);
        true
    }
}
#[derive(Default)]
pub struct Replica {
    compact: bool,
    last: Option<(String, bool, String)>,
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
    pub fn source_caption(&self, queue: &Queue, playing: bool) -> Option<String> {
        let source = match self.remote() {
            Some(remote) => &remote.source,
            None if playing && queue.current().is_some() => queue.source_name(),
            None => return None,
        };
        let source = clean_label(source, 80);
        (!source.is_empty()).then(|| format!("Играет {source}"))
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
    pub fn output_changed(&mut self) {
        self.last = None;
        self.dirty = true;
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
        self.compact = s.compact;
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
                if remote.id == s.device_id && s.playing {
                    if let Some(source) = s.playback_source.as_ref().filter(|v| !v.is_empty()) {
                        remote.source.clone_from(source);
                    }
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
        self.last = None;
        self.remote = s.playing.then(|| RemoteDevice {
            id: s.device_id.clone(),
            track_id: s.track_id.clone(),
            device: labels(),
            source: s.playback_source.clone().unwrap_or_default(),
        });
        self.owner = false;
        self.claim = false;
        self.dirty = false;
        true
    }
    pub fn write(&mut self, q: &Queue, device: &str, playing: bool) -> Option<Value> {
        if self.pending || self.refresh || !self.publishing() || !self.dirty {
            return None;
        }
        let snapshot = Snapshot::local_state(q, device, playing, self.revision?)?;
        let key = (
            snapshot.track_id.clone(),
            playing,
            q.source_name().to_owned(),
        );
        self.dirty = false;
        if !self.claim && self.last.as_ref() == Some(&key) {
            return None;
        }
        self.last = Some(key);
        let mut v = serde_json::to_value(&snapshot).ok()?;
        if !self.compact {
            // Old live_sync validates membership. Never send the actual queue.
            v["queue"] = serde_json::json!([snapshot.track_id]);
            v["position"] = 0.into();
            v["repeat"] = 0.into();
            for key in ["shuffle", "wave", "holiday_wave"] {
                v[key] = false.into()
            }
        }
        v["takeover"] = self.claim.into();
        self.pending = true;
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
            self.last = None;
            if status == 409 {
                self.owner = false;
                self.claim = false
            }
            self.dirty = true;
            self.refresh = true;
        }
    }
}

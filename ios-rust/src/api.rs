use serde_json::{json, Value};
pub const ORIGIN: &str = "https://music.nightwell.fun";
pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_~".contains(&b) {
            out.push(b as char)
        } else {
            out.push_str(&format!("%{b:02X}"))
        }
    }
    out
}
#[derive(Clone, PartialEq, Eq)]
pub enum Job {
    Support(u64, crate::support::Task),
    Premium,
    Renewal,
    ReadPlayback(u64),
    PlaybackDevices(u64),
    PublishPlayback(u64),
    Refill(u64, String),
    Widget(bool),
    WidgetState,
    Together(String, &'static str),
    Statistics,
    Access,
    Rename(String),
    DeleteList(String),
    LoadList(String),
    Import(u64, crate::transfer::Task),
    Transfer(u64, crate::batch::Step),
    ShareLink(u64),
    CopySource(String),
    CopyCreate,
    CopyAdd(String, String),
    CopyVerify(String),
    Seeded(u64, String),

    Me,
    Auth(bool),
    Register,
    Logout,
    Tracks,
    Artists(Vec<(String, bool)>),
    Artist(String),
    Daily,
    SaveDaily(String, Option<String>),
    Smart,
    SmartTracks(String),
    CreateSmart,
    Profile,
    Nickname,
    Avatar,
    UploadAvatar,
    Devices(u64),
    Manage(u64, crate::access::Change),
    Quality,
    Portrait(String),
    PhotoSearch(String, crate::portrait::Lookup),
    Family(u64),
    Likes,
    Lists,
    Playlist(String),
    Create,
    Edit(String),
    Like(String, bool),
    Wave(crate::wave::Settings),
    Search(String),
    Provider {
        generation: u64,
        priority: usize,
        query: String,
        provider: &'static str,
    },
    Lyrics(String),
    Cover(String),
    PublicArt(String, crate::covers::Fallback),
    Metadata(String),
    Download(String),
    Effects(String, String),
    Alternatives(u64, String),
    CheckList(u64, String),
    Replace(crate::replacement::Change),
    Report,
}
impl Job {
    /// Extract only track-list replies. Other endpoints (e.g. transfers)
    /// interpret their own "tracks" field and must keep the original JSON.
    pub fn take_tracks(&self, value: &mut Value) -> Option<Vec<crate::library::Track>> {
        use Job::*;
        if !matches!(
            self,
            Tracks
                | Artist(_)
                | SmartTracks(_)
                | Playlist(_)
                | LoadList(_)
                | CopySource(_)
                | CopyVerify(_)
                | Search(_)
                | Provider { .. }
                | Metadata(_)
                | Refill(..)
                | Wave(_)
        ) {
            return None;
        }
        let mut rows: Vec<crate::library::Track> =
            serde_json::from_value(value.get_mut("tracks")?.take()).ok()?;
        for track in &mut rows {
            track.resolve_credit();
        }
        Some(rows)
    }
}
pub struct Request {
    pub job: Job,
    pub path: String,
    pub method: &'static str,
    pub body: Value,
}
impl Request {
    pub fn new(job: Job, body: Value) -> Self {
        use Job::*;
        let (method, path) = match &job {
            Support(_, task) => task.endpoint(),
            Statistics => ("GET", "premium/statistics".into()),
            ReadPlayback(_) => ("GET", "playback/state".into()),
            PublishPlayback(_) => ("PUT", "playback/state".into()),
            Renewal => ("GET", "premium/lava/renewal".into()),
            WidgetState => ("POST", "widgets/state".into()),
            Widget(revoke) => (
                "POST",
                if *revoke {
                    "widgets/revoke-all"
                } else {
                    "widgets/device/claim"
                }
                .into(),
            ),
            Together(code, task) => match *task {
                "create" => ("POST", "together/rooms".into()),
                "read" => ("GET", format!("together/rooms/{}", encode(code))),
                action => ("POST", format!("together/rooms/{}/{action}", encode(code))),
            },
            Premium => ("GET", "premium/me".into()),
            Access => ("GET", "account/access".into()),
            Rename(id) => ("PATCH", format!("playlists/{}", encode(id))),
            DeleteList(id) => ("DELETE", format!("playlists/{}", encode(id))),
            Alternatives(_, q) => ("GET", format!("tracks?q={}", encode(q))),
            Replace(c) => c.endpoint(),
            CheckList(_, id) | LoadList(id) | CopySource(id) | CopyVerify(id) => {
                ("GET", format!("playlists/{}/tracks", encode(id)))
            }
            Import(_, task) => task.endpoint(),
            Transfer(_, step) => step.endpoint(),
            ShareLink(_) => ("POST", "shares".into()),
            CopyCreate => ("POST", "playlists".into()),
            CopyAdd(id, track) => (
                "POST",
                format!("playlists/{}/tracks/{}", encode(id), encode(track)),
            ),
            Refill(_, query) | Seeded(_, query) => ("GET", format!("wave?{query}")),
            Me => ("GET", "me".into()),
            Auth(reg) => ("POST", if *reg { "register" } else { "login" }.into()),
            Register => ("POST", "devices/register".into()),
            Logout => ("POST", "logout".into()),
            Artists(batch) if batch.is_empty() => ("GET", "v2/artists/favorites".into()),
            Artists(_) => ("POST", "v2/artists/sync".into()),
            Artist(name) => ("GET", format!("artists/profile?name={}", encode(name))),
            Daily => ("GET", "daily-public-playlists".into()),
            SaveDaily(id, None) => (
                "POST",
                format!("daily-public-playlists/{}/save", encode(id)),
            ),
            SaveDaily(_, Some(saved)) => ("DELETE", format!("playlists/{}", encode(saved))),
            Smart => ("GET", "premium/smart-playlists".into()),
            CreateSmart => ("POST", "premium/smart-playlists".into()),
            SmartTracks(id) => (
                "GET",
                format!("premium/smart-playlists/{}/tracks", encode(id)),
            ),
            Profile => ("GET", "profile/me".into()),
            Nickname => ("PUT", "profile/me".into()),
            Avatar => ("GET", "profile/avatar".into()),
            UploadAvatar => ("POST", "profile/avatar".into()),
            Quality => ("GET", "audio-quality/options".into()),
            PublicArt(_, step) => {
                return Self {
                    path: step.url().to_owned(),
                    method: "GET",
                    body: Value::Null,
                    job,
                }
            }
            PhotoSearch(name, stage) => {
                return Self {
                    path: stage.url(name),
                    method: "GET",
                    body: Value::Null,
                    job,
                }
            }
            Portrait(name) => ("GET", format!("artists/avatar?name={}", encode(name))),
            Manage(_, change) => change.endpoint(),
            Devices(_) | PlaybackDevices(_) => ("GET", "devices".into()),
            Family(_) => ("GET", "family".into()),
            Tracks => ("GET", "tracks".into()),
            Likes => ("GET", "likes".into()),
            Lists => ("GET", "playlists".into()),
            Playlist(id) => ("GET", format!("playlists/{}/tracks", encode(id))),
            Create => ("POST", "playlists".into()),
            Edit(id) => (
                if body["add"] == true {
                    "POST"
                } else {
                    "DELETE"
                },
                format!(
                    "playlists/{}/tracks/{}?snapshot=1",
                    encode(id),
                    encode(body["track"].as_str().unwrap_or(""))
                ),
            ),
            Like(id, yes) => (
                if *yes { "POST" } else { "DELETE" },
                format!("likes/{}", encode(id)),
            ),
            Wave(settings) => ("GET", format!("wave?{}", settings.query())),
            Provider {
                query, provider, ..
            } => (
                "GET",
                format!("tracks?q={}&provider={provider}", encode(query)),
            ),
            Search(q) => ("GET", format!("search/fast?q={}", encode(q))),
            Metadata(id) => ("GET", format!("shared-track/{}", encode(id))),
            Cover(id) => ("GET", format!("covers/{}", encode(id))),
            Lyrics(id) => ("GET", format!("lyrics/{}", encode(id))),
            Download(id) | Effects(id, _) => (
                "GET",
                format!("offline-export/{}?download=true&wait=true", encode(id)),
            ),
            Report => ("POST", "listening".into()),
        };
        let body = if let Transfer(_, step) = &job {
            step.body()
        } else if matches!(job, Edit(_) | Like(..) | Logout) {
            json!({})
        } else {
            body
        };
        Self {
            job,
            method,
            path: format!("{ORIGIN}/api/{path}"),
            body,
        }
    }
    pub fn retry(&self, status: isize, attempt: u8) -> bool {
        self.method == "GET"
            && attempt < 2
            && matches!(
                status,
                408 | 500 | 502 | 503 | 504 | -1001 | -1003 | -1004 | -1005 | -1006
            )
    }
}
pub fn delay(attempt: u8, retry_after: f64, preparing: bool) -> f64 {
    let base = if preparing { 3.0 } else { 5.0 };
    let wait = base * (1 << attempt.saturating_sub(1).min(5)) as f64;
    wait.min(60.).max(if retry_after.is_finite() {
        retry_after.clamp(0., 300.)
    } else {
        0.
    })
}

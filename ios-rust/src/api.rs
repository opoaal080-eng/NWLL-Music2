use serde_json::{json, Value};
pub const ORIGIN: &str = "https://music.nightwell.fun";
/// Accept only server-owned HTTPS URLs; reject ambiguous URL forms.
pub fn collection_link(raw: &str) -> Option<String> {
    let p = raw.trim();
    if p.is_empty() || p.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\') {
        return None;
    }
    if p.starts_with('/') && !p.starts_with("//") {
        Some(format!("{ORIGIN}{p}"))
    } else if p.strip_prefix(ORIGIN).is_some_and(|s| s.starts_with('/') && !s.starts_with("//")) {
        Some(p.to_owned())
    } else {
        None
    }
}
#[cfg(test)]
mod share_tests {
    use super::*;
    #[test]
    fn only_nightwell_collection_links() {
        assert_eq!(collection_link("/share/abc"), Some(format!("{ORIGIN}/share/abc")));
        assert!(collection_link("https://music.nightwell.fun/share/abc").is_some());
        for v in ["//evil.test/x", "https://music.nightwell.fun.evil.test/x", "/\\evil.test/x", "javascript:alert(1)", "/a\nb", ""] {
            assert_eq!(collection_link(v), None);
        }
    }
    #[test]
    fn share_request_uses_existing_api() {
        let request = Request::new(Job::ShareCollection("fallback".into()), json!({"kind":"likes","playlist_id":""}));
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, format!("{ORIGIN}/api/shares"));
        assert_eq!(request.body["kind"], "likes");
    }
}
/// Unknown or current devices must never be offered for disconnection.
pub fn removable_device(device: &Value) -> Option<&str> {
    let id = device["id"].as_str()?;
    (device["current"].as_bool() == Some(false) && !id.is_empty()).then_some(id)
}
#[cfg(test)]
mod device_tests {
    use super::*;
    #[test]
    fn only_other_devices_can_be_removed() {
        assert_eq!(removable_device(&json!({"id":"ios_other","current":false})), Some("ios_other"));
        assert_eq!(removable_device(&json!({"id":"ios_self","current":true})), None);
        assert_eq!(removable_device(&json!({"id":"unknown"})), None);
        assert_eq!(removable_device(&json!({"id":"","current":false})), None);
        let req = Request::new(Job::RemoveDevice("a/b".into()), json!({}));
        assert_eq!(req.method, "DELETE");
        assert_eq!(req.path, format!("{ORIGIN}/api/devices/a%2Fb"));
    }
}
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
/// Family operations are selected from a closed set, never arbitrary server paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FamilyAction {
    CreateInvite,
    Accept,
    Revoke(String),
    RemoveMember(String),
    Leave,
    Dissolve,
}
impl FamilyAction {
    pub fn allowed(&self, state: &Value) -> bool {
        let group = &state["family"];
        let owner = group["role"] == "owner";
        match self {
            Self::CreateInvite => (owner && group["available_invites"].as_u64().unwrap_or(0) > 0)
                || (state.get("family").is_some_and(Value::is_null) && state["access"]["billing_owner"] == true),
            Self::Accept => state.get("family").is_some_and(Value::is_null) && state["access"].is_object(),
            Self::Revoke(id) => owner && !id.is_empty() && group["pending_invites"].as_array().is_some_and(|rows| rows.iter().any(|r| r["id"].as_str() == Some(id.as_str()))),
            Self::RemoveMember(id) => owner && !id.is_empty() && group["members"].as_array().is_some_and(|rows| rows.iter().any(|r| r["account_id"].as_str() == Some(id.as_str()) && r["role"].as_str() == Some("member"))),
            Self::Leave => group["role"] == "member",
            Self::Dissolve => owner,
        }
    }
    pub fn destructive(&self) -> bool {
        matches!(self, Self::Revoke(_) | Self::RemoveMember(_) | Self::Leave | Self::Dissolve)
    }
    pub fn title(&self) -> &'static str {
        match self {
            Self::CreateInvite => "Создать приглашение",
            Self::Accept => "Принять приглашение",
            Self::Revoke(_) => "Отозвать приглашение",
            Self::RemoveMember(_) => "Исключить участника",
            Self::Leave => "Выйти из семьи",
            Self::Dissolve => "Распустить семью",
        }
    }
}
/// Swift accepts a base64url token or a URL containing #invite=TOKEN.
pub fn family_token(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let token = if let Some((_, fragment)) = raw.split_once('#') {
        fragment.strip_prefix("invite=")?
    } else { raw };
    (token.len() == 43 && token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).then(|| token.to_owned())
}
#[derive(Clone, PartialEq, Eq)]
pub enum Job {
    Premium,
    PremiumStatus,
    PremiumAccess,
    PremiumRenewal,
    PremiumCheckout,
    PremiumVerify,
    PremiumCancel,
    LiveRead(bool),
    LiveQueue,
    LiveWrite(bool),
    LiveEvent,
    LiveEnd,
    TogetherCreate,
    TogetherJoin(String),
    TogetherRead(String),
    TogetherCommand(String),
    TogetherAdd(String),
    TogetherSettings(String),
    TogetherLeave(String),
    TogetherRhythm(String,String),
    TogetherBatchAdd(String),
    TransferCatalog(u64,String),
    TransferCommit(u64),
    TransferProvider(u64,usize,usize,usize,String),

    Statistics,
    Access,
    Rename(String),
    DeleteList(String),
    LoadList(String),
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
    Devices,
    RemoveDevice(String),
    Quality,
    Portrait(String),
    Family,
    FamilyChange(FamilyAction),
    SupportList(bool),
    SupportDetail(bool, String),
    SupportCreate,
    SupportReply(bool, String),
    SupportStatus(String),
    SupportUpload(String),
    SupportDownload(String, String, String),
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
    Metadata(String),
    Download(String),
    Effects(String, String),
    Alternatives(u64, String),
    CheckList(u64, String),
    Replace(crate::replacement::Change),
    Report,
    ShareCollection(String),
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
            Statistics => ("GET", "premium/statistics".into()),
            Premium | PremiumStatus => ("GET", "premium/me".into()),
            PremiumAccess => ("GET", "account/access".into()),
            PremiumRenewal => ("GET", "premium/lava/renewal".into()),
            PremiumCheckout => ("POST", "premium/lava/checkout".into()),
            PremiumVerify => ("POST", "premium/lava/verify".into()),
            PremiumCancel => ("POST", "premium/lava/cancel-renewal".into()),
            LiveRead(_) => ("GET", "playback/state".into()),
            LiveQueue => ("GET", "playback/queue".into()),
            LiveWrite(_) => ("PUT", "playback/state".into()),
            LiveEvent | LiveEnd => ("GET", "playback/events".into()),
            TogetherCreate => ("POST","together/rooms".into()),
            TogetherJoin(code) => ("POST",format!("together/rooms/{}/join",encode(code))),
            TogetherRead(code) => ("GET",format!("together/rooms/{}",encode(code))),
            TogetherCommand(code) => ("POST",format!("together/rooms/{}/command",encode(code))),
            TogetherAdd(code) => ("POST",format!("together/rooms/{}/queue",encode(code))),
            TogetherSettings(code) => ("POST",format!("together/rooms/{}/settings",encode(code))),
            TogetherLeave(code) => ("POST",format!("together/rooms/{}/leave",encode(code))),
            TogetherRhythm(_,query) => ("GET",format!("wave?{query}")),
            TogetherBatchAdd(code) => ("POST",format!("together/rooms/{}/queue",encode(code))),
            TransferCatalog(_,revision) => ("GET",if revision.is_empty(){"v2/transfer/catalog".into()}else{format!("v2/transfer/catalog?since={}",encode(revision))}),
            TransferCommit(_) => ("POST","v2/transfer/commit".into()),
            TransferProvider(_,_,provider,_,query) => ("GET",format!("tracks?q={}&provider={}",encode(query),if *provider==0{"soundcloud"}else{"audius"})),
            Access => ("GET", "account/access".into()),
            Rename(id) => ("PATCH", format!("playlists/{}", encode(id))),
            DeleteList(id) => ("DELETE", format!("playlists/{}", encode(id))),
            Alternatives(_, q) => ("GET", format!("tracks?q={}", encode(q))),
            Replace(c) => c.endpoint(),
            CheckList(_, id) | LoadList(id) | CopySource(id) | CopyVerify(id) => {
                ("GET", format!("playlists/{}/tracks", encode(id)))
            }
            CopyCreate => ("POST", "playlists".into()),
            CopyAdd(id, track) => (
                "POST",
                format!("playlists/{}/tracks/{}", encode(id), encode(track)),
            ),
            Seeded(_, query) => ("GET", format!("wave?{query}")),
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
            Portrait(name) => ("GET", format!("artists/avatar?name={}", encode(name))),
            Devices => ("GET", "devices".into()),
            RemoveDevice(id) => ("DELETE", format!("devices/{}", encode(id))),
            Family => ("GET", "family".into()),
            SupportList(admin) => ("GET", format!("support/{}tickets", if *admin {"admin/"} else {""})),
            SupportDetail(admin, id) => ("GET", format!("support/{}tickets/{}", if *admin {"admin/"} else {""}, encode(id))),
            SupportCreate => ("POST", "support/tickets".into()),
            SupportReply(admin, id) => ("POST", format!("support/{}tickets/{}/messages", if *admin {"admin/"} else {""}, encode(id))),
            SupportStatus(id) => ("PATCH", format!("support/admin/tickets/{}/status", encode(id))),
            SupportUpload(id) => ("POST", format!("support/tickets/{}/attachments", encode(id))),
            SupportDownload(id, attachment, _) => ("GET", format!("support/tickets/{}/attachments/{}", encode(id), encode(attachment))),
            FamilyChange(action) => match action {
                FamilyAction::CreateInvite => ("POST", "family/invitations".into()),
                FamilyAction::Accept => ("POST", "family/invitations/accept".into()),
                FamilyAction::Revoke(id) => ("DELETE", format!("family/invitations/{}", encode(id))),
                FamilyAction::RemoveMember(id) => ("DELETE", format!("family/members/{}", encode(id))),
                FamilyAction::Leave => ("POST", "family/leave".into()),
                FamilyAction::Dissolve => ("DELETE", "family".into()),
            },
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
            ShareCollection(_) => ("POST", "shares".into()),
        };
        let body = if matches!(job, Edit(_) | Like(..) | Logout) {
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

#[cfg(test)]
mod family_tests {
    use super::*;
    #[test]
    fn invitation_parsing_matches_swift_contract() {
        let token = "A".repeat(43);
        assert_eq!(family_token(&token), Some(token.clone()));
        assert_eq!(family_token(&format!("{ORIGIN}/#invite={token}")), Some(token));
        for bad in ["", "abc", "#invite=bad", "https://x/?invite=abc", "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA!"] {
            assert_eq!(family_token(bad), None);
        }
    }
    #[test]
    fn family_mutations_require_known_role() {
        let state = json!({"family":{"role":"owner","available_invites":1,"members":[{"account_id":"self","role":"owner"},{"account_id":"other","role":"member"}],"pending_invites":[{"id":"invite"}]}});
        assert!(FamilyAction::CreateInvite.allowed(&state));
        assert!(FamilyAction::RemoveMember("other".into()).allowed(&state));
        assert!(!FamilyAction::RemoveMember("self".into()).allowed(&state));
        assert!(!FamilyAction::RemoveMember("unknown".into()).allowed(&state));
        assert!(FamilyAction::Revoke("invite".into()).allowed(&state));
        assert!(FamilyAction::Dissolve.allowed(&state));
        assert!(!FamilyAction::Leave.allowed(&state));
        let state = json!({"family":{"role":"member"}});
        assert!(FamilyAction::Leave.allowed(&state));
        assert!(!FamilyAction::Dissolve.allowed(&state));
        assert!(!FamilyAction::Accept.allowed(&Value::Null));
        assert!(FamilyAction::Accept.allowed(&json!({"family":null,"access":{}})));
    }
    #[test]
    fn family_routes_match_server_and_do_not_retry_writes() {
        for (action, method, path) in [
            (FamilyAction::CreateInvite,"POST","family/invitations"),
            (FamilyAction::Accept,"POST","family/invitations/accept"),
            (FamilyAction::Revoke("a/b".into()),"DELETE","family/invitations/a%2Fb"),
            (FamilyAction::RemoveMember("abc".into()),"DELETE","family/members/abc"),
            (FamilyAction::Leave,"POST","family/leave"),
            (FamilyAction::Dissolve,"DELETE","family"),
        ] {
            let req = Request::new(Job::FamilyChange(action), json!({}));
            assert_eq!(req.path, format!("{ORIGIN}/api/{path}"));
            assert_eq!(req.method, method);
            assert!(!req.retry(503, 0));
        }
    }
}

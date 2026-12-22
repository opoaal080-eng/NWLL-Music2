//! Policy for both the current stream and the preloaded next track.
use music::{api::ORIGIN, stream::Route};
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Mode {
    Range,
    Cloud,
    Stream,
    File,
    Playlist,
    Part(u64, u64),
    Export,
}

pub struct Attempt {
    pub slot: usize,
    pub name: &'static str,
    pub url: String,
    pub mode: Mode,
}

pub fn soundcloud(id: &str, track: Option<&music::library::Track>) -> bool {
    ["sc_", "sc:", "soundcloud:", "soundcloud_"]
        .iter()
        .any(|prefix| id.starts_with(prefix))
        || track.is_some_and(|t| {
            ["provider", "source_provider"].iter().any(|key| {
                t.metadata
                    .get(*key)
                    .and_then(|v| v.as_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case("soundcloud"))
            })
        })
        || Route::first(track, 1, true) == Route::Economy
}

pub fn reusable_response(
    mode: Mode,
    code: i32,
    length: i64,
    range: &str,
    mime: &str,
    url: &str,
) -> bool {
    if mime.contains("mpegurl") || url.contains(".m3u8") {
        return false;
    }
    match mode {
        Mode::Cloud => {
            code == 200
                || (code == 206
                    && complete_range(range).is_some_and(|size| {
                        size <= 12 * 1024 * 1024 && (length < 0 || size == length)
                    }))
        }
        Mode::Range => code == 200 && (mime.starts_with("audio/") || mime.contains("octet-stream")),
        _ => false,
    }
}

pub fn candidates(id: &str, quality: Route) -> Vec<Attempt> {
    let Some(file) = Route::File.url(id) else {
        return vec![];
    };
    // Use the shared iOS ordering. Slot 1 is reserved for an explicit quality
    // so decoder recovery still works if settings change during playback.
    let mut attempts = Vec::with_capacity(7);
    let mut next = Some(quality);
    while let Some(route) = next {
        let (slot, mode) = match route {
            Route::High | Route::Economy => (1, Mode::Stream),
            Route::File => (2, Mode::Range),
            Route::Hls => (3, Mode::Stream),
            Route::Legacy => (4, Mode::Stream),
        };
        attempts.push(Attempt {
            slot,
            name: route.name(),
            url: route.url(id).unwrap(),
            mode,
        });
        next = route.fallback();
    }
    attempts.push(Attempt {
        slot: 5,
        name: "Файл",
        url: file,
        mode: Mode::File,
    });
    attempts.push(Attempt {
        slot: 6,
        name: "HLS · части",
        url: Route::Hls.url(id).unwrap(),
        mode: Mode::Playlist,
    });
    attempts.push(Attempt {
        slot: 7,
        name: "Экспорт",
        url: music::api::Request::new(
            music::api::Job::Download(id.into()),
            serde_json::Value::Null,
        )
        .path,
        mode: Mode::Export,
    });
    attempts
}

// Diagnostics contain only fixed route names and status codes, never URLs,
// response bodies, account identifiers or session headers.
pub fn container(path: &std::path::Path) -> &'static str {
    use std::io::Read;
    let mut bytes = [0; 48];
    let n = std::fs::File::open(path)
        .and_then(|mut f| f.read(&mut bytes))
        .unwrap_or_default();
    let data = &bytes[..n];
    if data.starts_with(b"OggS") && data.windows(8).any(|s| s == b"OpusHead") {
        "Opus"
    } else if data.starts_with(b"OggS") {
        "Ogg"
    } else if data.get(4..8) == Some(b"ftyp") {
        "M4A"
    } else if data.starts_with(b"RIFF") {
        "WAV"
    } else if data.starts_with(b"fLaC") {
        "FLAC"
    } else if n >= 2 && data[0] == 0xff && data[1] & 0xf6 == 0xf0 {
        "AAC"
    } else if data.starts_with(b"ID3") || (n >= 2 && data[0] == 0xff && data[1] & 0xe0 == 0xe0) {
        "MPEG"
    } else {
        "формат неизвестен"
    }
}

#[derive(Default)]
pub struct Failure {
    pub status: i32,
    pub resume_slot: usize,
    pub attempts: Vec<String>,
}
impl Failure {
    pub fn record(&mut self, route: &str, code: i32) {
        let detail = match code {
            0 => "сеть".into(),
            -2 => "фрагмент".into(),
            -1 => "декодер".into(),
            200 | 206 => "нет аудио".into(),
            _ => code.to_string(),
        };
        self.attempts.push(format!("{route} {detail}"));
        // An unavailable optional endpoint should not obscure the stream error.
        if self.status == 0
            || matches!(code, 401 | 403 | 409 | 429 | 500..=599)
            || (self.status < 400 && code >= 400)
        {
            self.status = code;
        }
    }
    pub fn terminal(&self) -> bool {
        matches!(self.status, 401 | 403 | 409 | 429)
    }
    pub fn summary(&self) -> String {
        self.attempts
            .chunks(2)
            .map(|p| p.join(" · "))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub fn complete_range(value: &str) -> Option<i64> {
    let (end, size) = value.trim().strip_prefix("bytes 0-")?.split_once('/')?;
    let size = size.parse::<i64>().ok()?;
    (size > 0 && end.parse::<i64>().ok()?.checked_add(1)? == size).then_some(size)
}

pub fn own(url: &str) -> bool {
    url.strip_prefix(ORIGIN)
        .is_some_and(|suffix| suffix.starts_with('/'))
}
pub fn redirect(from: &str, location: &str) -> Option<String> {
    if location.is_empty()
        || location.contains('\\')
        || location
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let target = if location.starts_with('/') && !location.starts_with("//") {
        let host = from.strip_prefix("https://")?.split('/').next()?;
        format!("https://{host}{location}")
    } else {
        location.to_owned()
    };
    let authority = target.strip_prefix("https://")?.split_once('/')?.0;
    let host = authority
        .strip_suffix(":443")
        .unwrap_or(authority)
        .to_ascii_lowercase();
    if host.is_empty()
        || !host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-'))
    {
        return None;
    }
    // An external redirect can never opt back in to account headers.
    if own(&target) {
        return own(from).then_some(target);
    }
    (host.ends_with(".sndcdn.com")
        || host.ends_with(".media-streaming.soundcloud.cloud")
        || host == "media-streaming.soundcloud.cloud")
        .then_some(target)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_apply_to_all_catalog_sources() {
        for id in ["9841", "a/b", "sc_тест"] {
            let urls = candidates(id, Route::File);
            assert_eq!(urls.len(), 6);
            assert!(urls.iter().all(|u| own(&u.url)));
            assert_eq!(urls[0].url, Route::File.url(id).unwrap());
            assert_eq!(urls[1].url, Route::Hls.url(id).unwrap());
            assert_eq!(urls[2].url, Route::Legacy.url(id).unwrap());
            assert_eq!(urls[3].mode, Mode::File);
            assert_eq!(urls[4].mode, Mode::Playlist);
            assert_eq!(urls[5].mode, Mode::Export);
            assert!(urls[5].url.contains("/api/offline-export/"));
            for quality in [Route::High, Route::Economy] {
                let explicit = candidates(id, quality);
                assert_eq!(explicit[0].url, quality.url(id).unwrap());
                assert_eq!(explicit[0].slot, 1);
                assert_eq!(explicit.len(), 7);
                for (a, b) in explicit[1..].iter().zip(&urls) {
                    assert_eq!((a.slot, &a.url), (b.slot, &b.url));
                }
            }
        }
        assert!(candidates("local_song", Route::File).is_empty());
    }
    #[test]
    fn cloud_can_reuse_a_full_range_but_not_a_playlist_or_prefix() {
        let t: music::library::Track = serde_json::from_value(serde_json::json!({
            "id":"205", "title":"Test", "artist":"A", "source":"SoundCloud"
        }))
        .unwrap();
        assert!(soundcloud("205", Some(&t)));
        assert!(soundcloud("sc_5", None));
        assert!(soundcloud("sc:5", None));
        assert!(!soundcloud("205", None));
        let check =
            |len, range| reusable_response(Mode::Cloud, 206, len, range, "audio/mp4", "track");
        assert!(check(8000, "bytes 0-7999/8000"));
        assert!(!check(4000, "bytes 0-3999/8000"));
        assert!(!check(4010, "bytes 0-7999/8000"));
        assert!(!check(-1, "bytes 0-99999999/100000000"));
        assert!(!reusable_response(
            Mode::Cloud,
            200,
            600,
            "",
            "application/vnd.apple.mpegurl",
            "track"
        ));
    }
    #[test]
    fn only_a_complete_response_can_be_played_as_a_file() {
        assert_eq!(complete_range("bytes 0-5999/6000"), Some(6000));
        for value in [
            "bytes 0-4095/6000",
            "bytes 3000-5999/6000",
            "bytes 0-999/*",
            "",
        ] {
            assert_eq!(complete_range(value), None);
        }
    }
    #[test]
    fn keep_the_original_gateway_error_and_stop_at_access_errors() {
        let mut f = Failure::default();
        for status in [502, 0, 404, 200] {
            f.record("HLS", status);
        }
        assert_eq!(f.status, 502);
        assert!(!f.terminal());
        for status in [401, 403, 409, 429] {
            f.record("Файл", status);
            assert!(f.terminal());
            assert_eq!(f.status, status);
        }
    }
    #[test]
    fn signed_urls_keep_the_query_and_drop_nightwell_headers() {
        let src = &candidates("x", Route::File)[0].url;
        let cdn = "https://cf-hls-media.sndcdn.com/song.m3u8?Key=z%2b5&Expires=3";
        assert_eq!(redirect(src, cdn).as_deref(), Some(cdn));
        assert!(!own(cdn));
        assert!(redirect(src, "https://cf-hls-media.sndcdn.com:443/a.m3u8").is_some());
        assert!(redirect(src, "https://cf-hls-media.sndcdn.com:8080/a.m3u8").is_none());
        assert!(own(&redirect(src, "/api/stream/x").unwrap()));
        assert!(redirect(cdn, src).is_none());
        for u in [
            "http://cdn.sndcdn.com/a",
            "//a.sndcdn.com/b",
            "https://user@a.sndcdn.com/b",
            "https://x.sndcdn.com.evil/a",
            "https://music.nightwell.fun.evil/a",
        ] {
            assert!(redirect(src, u).is_none());
        }
    }
}

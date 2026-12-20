//! Policy for both the current stream and the preloaded next track.
use music::{
    api::{encode, ORIGIN},
    stream::Route,
};
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Mode {
    Range,
    Stream,
    File,
    Export,
}

pub struct Attempt {
    pub name: &'static str,
    pub url: String,
    pub mode: Mode,
}

pub fn candidates(id: &str, quality: Route) -> Vec<Attempt> {
    let Some(file) = Route::File.url(id) else {
        return vec![];
    };
    let encoded = encode(id);
    let quality_url = match quality {
        Route::Economy | Route::High => quality.url(id).unwrap(),
        _ => format!("{ORIGIN}/api/audio-quality/stream/{encoded}?quality=auto&format=hls"),
    };
    // Stable positions: the observer can resume at the next route even
    // after a prepared player has failed or quality settings have changed.
    vec![
        Attempt {
            name: "NAS",
            url: format!("{ORIGIN}/api/stream/{encoded}?cache=1&nas=2&format=file"),
            mode: Mode::Range,
        },
        Attempt {
            name: "Range",
            url: file.clone(),
            mode: Mode::Range,
        },
        Attempt {
            name: "AAC",
            url: quality_url,
            mode: Mode::Stream,
        },
        Attempt {
            name: "HLS",
            url: Route::Hls.url(id).unwrap(),
            mode: Mode::Stream,
        },
        Attempt {
            name: "Авто",
            url: Route::Legacy.url(id).unwrap(),
            mode: Mode::Stream,
        },
        Attempt {
            name: "Файл",
            url: file,
            mode: Mode::File,
        },
        Attempt {
            name: "Экспорт",
            url: music::api::Request::new(
                music::api::Job::Download(id.into()),
                serde_json::Value::Null,
            )
            .path,
            mode: Mode::Export,
        },
    ]
}

// Diagnostics contain only fixed route names and status codes, never URLs,
// response bodies, account identifiers or session headers.
#[derive(Default)]
pub struct Failure {
    pub status: i32,
    pub attempts: Vec<String>,
}
impl Failure {
    pub fn record(&mut self, route: &str, code: i32) {
        let detail = match code {
            0 => "сеть".into(),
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
            assert_eq!(urls.len(), 7);
            assert!(urls[0].url.ends_with("?cache=1&nas=2&format=file"));
            assert!(urls.iter().all(|u| own(&u.url)));
            assert_eq!(urls[1].url, Route::File.url(id).unwrap());
            assert_eq!(urls[3].url, Route::Hls.url(id).unwrap());
            assert_eq!(urls[2].mode, Mode::Stream);
            assert!(urls[2].url.contains("quality=auto"));
            assert_eq!(urls[4].url, Route::Legacy.url(id).unwrap());
            assert_eq!(urls[5].mode, Mode::File);
            assert_eq!(urls[6].mode, Mode::Export);
            assert!(urls[6].url.contains("/api/offline-export/"));
        }
        assert_eq!(
            candidates("sc", Route::High)[2].url,
            Route::High.url("sc").unwrap()
        );
        assert!(candidates("local_song", Route::File).is_empty());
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

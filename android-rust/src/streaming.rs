//! Policy for both the current stream and the preloaded next track.
use music::{
    api::{encode, ORIGIN},
    stream::Route,
};
pub fn candidates(id: &str, quality: Route) -> Vec<String> {
    let Some(file) = Route::File.url(id) else {
        return vec![];
    };
    let mut urls = vec![
        format!(
            "{ORIGIN}/api/stream/{}?cache=1&nas=2&format=file",
            encode(id)
        ),
        file,
    ];
    if matches!(quality, Route::High | Route::Economy) {
        urls.extend(quality.url(id))
    }
    urls.extend(Route::Hls.url(id));
    urls.extend(Route::Legacy.url(id));
    urls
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
    let host = target
        .strip_prefix("https://")?
        .split_once('/')?
        .0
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
            assert_eq!(urls.len(), 4);
            assert!(urls[0].ends_with("?cache=1&nas=2&format=file"));
            assert!(urls.iter().all(|u| own(u)));
            assert_eq!(urls[1], Route::File.url(id).unwrap());
            assert_eq!(urls[2], Route::Hls.url(id).unwrap());
            assert_eq!(urls[3], Route::Legacy.url(id).unwrap());
        }
        assert_eq!(
            candidates("sc", Route::High)[2],
            Route::High.url("sc").unwrap()
        );
        assert!(candidates("local_song", Route::File).is_empty());
    }
    #[test]
    fn signed_urls_keep_the_query_and_drop_nightwell_headers() {
        let src = &candidates("x", Route::File)[0];
        let cdn = "https://cf-hls-media.sndcdn.com/song.m3u8?Key=z%2b5&Expires=3";
        assert_eq!(redirect(src, cdn).as_deref(), Some(cdn));
        assert!(!own(cdn));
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

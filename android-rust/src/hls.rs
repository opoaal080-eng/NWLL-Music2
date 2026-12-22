//! Fallback for finite, unencrypted HLS audio rejected by MediaPlayer.
//! Resolve all URIs against the final URL, never against a local file.
use crate::streaming::{own, redirect};
use m3u8_rs::{ByteRange, Playlist};
use url::Url;

pub const MAX_PLAYLIST: usize = 512 * 1024;
pub const MAX_AUDIO: u64 = 128 * 1024 * 1024;
pub type Span = (u64, u64); // inclusive bytes

#[derive(Debug)]
pub struct Part {
    pub url: String,
    pub range: Option<Span>,
}
#[derive(Debug)]
pub enum Plan {
    Variant(String),
    Track(Vec<Part>),
}

fn child(base: &Url, uri: &str) -> Option<String> {
    if uri.is_empty()
        || uri.contains('\\')
        || uri.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let url = base.join(uri).ok()?;
    if url.fragment().is_some() || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    // Same-origin media (including the isolated CI server), or approved HTTPS CDNs.
    if own(base.as_str()) && own(url.as_str()) {
        return Some(url.into());
    }
    redirect(base.as_str(), url.as_str())
}

fn part(base: &Url, uri: &str, range: Option<&ByteRange>, last: Option<&Part>) -> Option<Part> {
    let url = child(base, uri)?;
    let range = match range {
        None => None,
        Some(r) => {
            let from = match r.offset {
                Some(at) => at,
                None => last.filter(|p| p.url == url)?.range?.1.checked_add(1)?,
            };
            let end = from.checked_add(r.length.checked_sub(1)?)?;
            if r.length > MAX_AUDIO {
                return None;
            }
            Some((from, end))
        }
    };
    Some(Part { url, range })
}

pub fn parse(address: &str, data: &[u8]) -> Option<Plan> {
    if data.len() > MAX_PLAYLIST {
        return None;
    }
    let base = Url::parse(address).ok()?;
    let text = std::str::from_utf8(data)
        .ok()?
        .trim_start_matches('\u{feff}')
        .trim();
    if text.lines().any(|line| {
        line.starts_with("#EXT-X-KEY:")
            || line.starts_with("#EXT-X-SESSION-KEY:")
            || line == "#EXT-X-GAP"
    }) {
        return None;
    }
    let (tail, list) = m3u8_rs::parse_playlist(text.as_bytes()).ok()?;
    if !tail.iter().all(u8::is_ascii_whitespace) {
        return None;
    }
    match list {
        Playlist::MasterPlaylist(m) => {
            let variant = m
                .variants
                .iter()
                .filter(|v| !v.is_i_frame && v.resolution.is_none())
                .min_by_key(|v| v.bandwidth)?;
            Some(Plan::Variant(child(&base, &variant.uri)?))
        }
        Playlist::MediaPlaylist(m) => {
            if !m.end_list || !(1..=512).contains(&m.segments.len()) || m.i_frames_only {
                return None;
            }
            let mut parts = Vec::new();
            for (i, s) in m.segments.iter().enumerate() {
                if s.key.is_some() || s.discontinuity || !s.duration.is_finite() || s.duration <= 0.
                {
                    return None;
                }
                if let Some(map) = &s.map {
                    if i != 0 {
                        return None;
                    }
                    parts.push(part(&base, &map.uri, map.byte_range.as_ref(), None)?);
                }
                let item = part(&base, &s.uri, s.byte_range.as_ref(), parts.last())?;
                parts.push(item);
            }
            Some(Plan::Track(parts))
        }
    }
}

pub fn matches_range(value: &str, (start, end): Span) -> bool {
    let Some((bytes, total)) = value
        .trim()
        .strip_prefix("bytes ")
        .and_then(|v| v.split_once('/'))
    else {
        return false;
    };
    bytes == format!("{start}-{end}")
        && (total == "*" || total.parse::<u64>().is_ok_and(|n| n > end))
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: &str = "https://cf-hls-media.sndcdn.com/folder/list.m3u8?secret=1";
    #[test]
    fn resolves_variant_init_and_consecutive_ranges() {
        let Plan::Variant(v) = parse(
            BASE,
            b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=64000\nlow/list.m3u8\n",
        )
        .unwrap() else {
            panic!()
        };
        let Plan::Track(parts) = parse(&v,b"#EXTM3U\n#EXT-X-TARGETDURATION:5\n#EXT-X-MAP:URI=\"../init.mp4\"\n#EXTINF:5,\n#EXT-X-BYTERANGE:200@0\na?sig=%2b\n#EXTINF:4,\n#EXT-X-BYTERANGE:100\na?sig=%2b\n#EXT-X-ENDLIST\n").unwrap() else {panic!()};
        assert_eq!(parts.len(), 3);
        assert!(parts[0].url.ends_with("/folder/init.mp4"));
        assert!(parts[1].url.ends_with("/folder/low/a?sig=%2b"));
        assert_eq!(parts[2].range, Some((200, 299)));
        assert!(matches_range("bytes 200-299/300", (200, 299)));
        assert!(!matches_range("bytes 0-99/300", (200, 299)));
    }
    #[test]
    fn rejects_external_hosts_incomplete_or_encrypted_media() {
        for uri in [
            "http://localhost/x",
            "file:///tmp/x",
            "//evil.example/x",
            "https://music.nightwell.fun/api/me",
            "https://a.sndcdn.com@evil.example/x",
        ] {
            assert!(parse(
                BASE,
                format!("#EXTM3U\n#EXTINF:1,\n{uri}\n#EXT-X-ENDLIST\n").as_bytes()
            )
            .is_none());
        }
        assert!(parse(BASE, b"#EXTM3U\n#EXTINF:3,\nabc\n").is_none());
        assert!(parse(
            BASE,
            b"#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\n#EXTINF:3,\nabc\n#EXT-X-ENDLIST"
        )
        .is_none());
    }
}

//! Only public artifacts from the Nightwell release service. No account data.
use crate::offline::Staging;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::Path;

pub const LATEST: &str = "https://music.nightwell.fun/downloads/ios/stable.json";
pub const BUILD: u64 = 181;

#[derive(Clone, Deserialize)]
pub struct Release {
    pub version: String,
    pub build: String,
    pub ipa_url: String,
    pub sha256: String,
    pub size: u64,
    bundle_id: String,
}

#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Current(Release),
    Available(Release),
    Downloading,
    Ready(Release, Staging),
    Signing,
    Install(String),
    InstallError(&'static str),
    Failed,
}

pub fn parse(data: &[u8]) -> Option<Release> {
    let r: Release = serde_json::from_slice(data).ok()?;
    let fixed = "https://music.nightwell.fun/downloads/ios/Nightwell-Music.ipa";
    let pinned = format!(
        "https://music.nightwell.fun/downloads/releases/{}/ios/Nightwell-Music.ipa",
        r.sha256
    );
    if r.bundle_id != "fun.nightwell.music"
        || r.build.parse::<u64>().ok()? == 0
        || r.version.len() > 40
        || !r.version.split('.').all(|n| n.parse::<u32>().is_ok())
        || !(1..=512 * 1024 * 1024).contains(&r.size)
        || r.sha256.len() != 64
        || !r.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        || (r.ipa_url != fixed && r.ipa_url != pinned)
    {
        return None;
    }
    Some(r)
}

pub fn read(path: &Path, release: Option<&Release>) -> Option<State> {
    let size = path.metadata().ok()?.len();
    if let Some(r) = release {
        if size != r.size {
            return None;
        }
        let mut f = std::fs::File::open(path).ok()?;
        let mut hash = Sha256::new();
        std::io::copy(&mut f, &mut hash).ok()?;
        if format!("{:x}", hash.finalize()) != r.sha256 {
            return None;
        }
        let dest = std::env::temp_dir().join(format!(
            "Nightwell-{}-{}.ipa",
            r.build,
            crate::updates::unique()
        ));
        std::fs::rename(path, &dest).ok()?;
        return Some(State::Ready(r.clone(), Staging(dest)));
    }
    if size > 16384 {
        return None;
    }
    let r = parse(&std::fs::read(path).ok()?)?;
    Some(if r.build.parse::<u64>().ok()? > BUILD {
        State::Available(r)
    } else {
        State::Current(r)
    })
}

fn unique() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

pub const SIGN: &str = "https://music.nightwell.fun/api/nightwell-ota/update";
pub fn valid_token(s: &str) -> bool {
    s.len() == 43
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

pub fn ticket(data: &[u8], release: &Release, bundle: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(data).ok()?;
    let token = v["ticket"].as_str()?;
    (valid_token(token)
        && v["bundle"] == bundle
        && v["sha256"] == release.sha256
        && v["build"] == release.build)
        .then(|| token.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifest_and_verified_file() {
        let digest = format!("{:x}", Sha256::digest(b"test"));
        let mut m = serde_json::json!({"version":"1.3.36","build":"182","bundle_id":"fun.nightwell.music","sha256":digest,"size":4,
        "ipa_url":format!("https://music.nightwell.fun/downloads/releases/{digest}/ios/Nightwell-Music.ipa")});
        let file = std::env::temp_dir().join(format!("nw-check-{}", unique()));
        std::fs::write(&file, m.to_string()).unwrap();
        let Some(State::Available(r)) = read(&file, None) else {
            panic!()
        };
        let token = "A".repeat(43);
        let receipt =
            serde_json::json!({"build":r.build,"sha256":r.sha256,"bundle":"my.app","ticket":token});
        assert_eq!(
            ticket(receipt.to_string().as_bytes(), &r, "my.app"),
            Some(token)
        );
        assert!(ticket(receipt.to_string().as_bytes(), &r, "other.app").is_none());
        assert!(!valid_token(&format!("{}?", "a".repeat(42))));
        std::fs::write(&file, b"fake").unwrap();
        assert!(read(&file, Some(&r)).is_none());
        std::fs::write(&file, b"test").unwrap();
        assert!(matches!(read(&file, Some(&r)), Some(State::Ready(..))));
        m["build"] = BUILD.to_string().into();
        std::fs::write(&file, m.to_string()).unwrap();
        assert!(matches!(read(&file,None), Some(State::Current(r)) if r.build==BUILD.to_string()));
        m["build"] = "180".into();
        std::fs::write(&file, m.to_string()).unwrap();
        assert!(matches!(read(&file, None), Some(State::Current(_))));
        std::fs::remove_file(file).unwrap();
        m["ipa_url"] = "https://music.nightwell.fun.other.example/Nightwell.ipa".into();
        assert!(parse(m.to_string().as_bytes()).is_none());
    }
}

//! Only public artifacts from the Nightwell release service. No account data.
use crate::offline::Staging;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::Path;

pub const LATEST: &str = "https://music.nightwell.fun/downloads/ios/stable.json";
pub const BUILD: u64 = 182;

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
    Failed,
}

pub fn parse(data: &[u8]) -> Option<Release> {
    let r: Release = serde_json::from_slice(data).ok()?;
    let fixed = "https://music.nightwell.fun/downloads/ios/Nightwell-Music.ipa";
    let pinned = format!(
        "https://music.nightwell.fun/downloads/releases/{}/ios/Nightwell-Music.ipa",
        r.sha256
    );
    if !r.build.bytes().all(|b| b.is_ascii_digit())
        || r.bundle_id != "fun.nightwell.music"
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

pub const GUIDE: &str = "https://music.nightwell.fun/downloads/#iphone";

// a-Shell decodes the URL into a command. Never interpolate a manifest URL,
// a user-supplied argument, a ticket, or a filename from the network.
impl Release {
    pub fn installable(&self) -> bool {
        self.build.parse::<u64>().unwrap_or_default() >= BUILD
    }
    pub fn install_command(&self) -> Option<String> {
        let hash = &self.sha256;
        let expected = format!(
            "https://music.nightwell.fun/downloads/releases/{hash}/ios/Nightwell-Music.ipa"
        );
        (self.installable() && self.bundle_id == "fun.nightwell.music" && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
            && self.ipa_url == expected)
            .then(|| format!("siboot%20install%20https%3A%2F%2Fmusic.nightwell.fun%2Fdownloads%2Freleases%2F{hash}%2Fios%2FNightwell-Music.ipa"))
    }
}

pub fn refresh_command(id: &str) -> Option<String> {
    if id != "fun.nightwell.music" {
        let team = id.strip_prefix("fun.nightwell.music.")?;
        if team.len() != 10 || !team.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
    }
    Some(format!("siboot%20refresh%20{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifest_and_verified_file() {
        let digest = format!("{:x}", Sha256::digest(b"test"));
        let mut m = serde_json::json!({"version":"1.3.37","build":(BUILD+1).to_string(),"bundle_id":"fun.nightwell.music","sha256":digest,"size":4,
        "ipa_url":format!("https://music.nightwell.fun/downloads/releases/{digest}/ios/Nightwell-Music.ipa")});
        let file = std::env::temp_dir().join(format!("nw-check-{}", unique()));
        std::fs::write(&file, m.to_string()).unwrap();
        let Some(State::Available(r)) = read(&file, None) else {
            panic!()
        };
        assert!(r
            .install_command()
            .unwrap()
            .ends_with(&format!("{digest}%2Fios%2FNightwell-Music.ipa")));
        let mut changed = r.clone();
        changed.build = (BUILD - 1).to_string();
        assert!(!changed.installable());
        assert!(changed.install_command().is_none());
        changed.build = BUILD.to_string();
        assert!(changed.install_command().is_some());
        changed.ipa_url.push_str("?extra");
        assert!(changed.install_command().is_none());
        assert!(refresh_command("fun.nightwell.music.ABC1234567").is_some());
        for id in [
            "other",
            "fun.nightwell.music.*",
            "fun.nightwell.music.XX%0A12345",
            "fun.nightwell.music;ls",
        ] {
            assert!(refresh_command(id).is_none());
        }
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

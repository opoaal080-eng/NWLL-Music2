//! Only public artifacts from the Nightwell release service. No account data.
use crate::offline::Staging;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::Path;

pub const LATEST: &str = "https://music.nightwell.fun/downloads/ios/stable.json";
pub const BUILD: u64 = 187;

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
    Checking(bool),
    Current(Release),
    Available(Release),
    Downloading(bool),
    Ready(Release, Staging),
    Failed(bool),
}

impl State {
    // Preserve the last confirmed badge across checks, transfers and network failures.
    pub fn has_update(&self) -> bool {
        match self {
            Self::Idle => false,
            Self::Checking(known) | Self::Downloading(known) | Self::Failed(known) => *known,
            Self::Current(r) | Self::Available(r) | Self::Ready(r, _) => r.newer(),
        }
    }

    pub fn apply(&mut self, next: Self) -> bool {
        // A metadata refresh must not discard a verified IPA while it is still current.
        if let Self::Ready(saved, _) = self {
            match &next {
                Self::Failed(_) => return false,
                Self::Available(r) | Self::Current(r) if saved.sha256 == r.sha256 && saved.build == r.build => return false,
                _ => {}
            }
        }
        let changed = self.has_update() != next.has_update();
        *self = next;
        changed
    }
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
    Some(if r.newer() {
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

// Keep Apple authentication and server signing on the same website flow
// for installation and renewal. No terminal command comes from the manifest.
pub fn guide() -> String {
    format!("https://music.nightwell.fun/downloads/?launch=2&min_build={BUILD}#iphone")
}

impl Release {
    pub fn newer(&self) -> bool {
        self.build.parse::<u64>().is_ok_and(|build| build > BUILD)
    }

    pub fn installable(&self) -> bool {
        self.build.parse::<u64>().unwrap_or_default() >= BUILD
    }

    pub fn install_url(&self) -> Option<String> {
        (self.installable() && self.bundle_id == "fun.nightwell.music"
            && self.sha256.len() == 64
            && self.sha256.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')))
            .then(|| format!("https://music.nightwell.fun/downloads/?launch=2&min_build={BUILD}&release={}#iphone", self.sha256))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifest_and_verified_file() {
        let digest = format!("{:x}", Sha256::digest(b"test"));
        let mut m = serde_json::json!({"version":"1.3.41","build":(BUILD+1).to_string(),"bundle_id":"fun.nightwell.music","sha256":digest,"size":4,
        "ipa_url":format!("https://music.nightwell.fun/downloads/releases/{digest}/ios/Nightwell-Music.ipa")});
        let file = std::env::temp_dir().join(format!("nw-check-{}", unique()));
        std::fs::write(&file, m.to_string()).unwrap();
        let Some(State::Available(r)) = read(&file, None) else {
            panic!()
        };
        let url = r.install_url().unwrap();
        assert_eq!(url, format!("https://music.nightwell.fun/downloads/?launch=2&min_build={BUILD}&release={digest}#iphone"));
        assert_eq!(
            guide(),
            format!("https://music.nightwell.fun/downloads/?launch=2&min_build={BUILD}#iphone")
        );
        let mut changed = r.clone();
        changed.build = (BUILD - 1).to_string();
        assert!(!changed.installable());
        assert!(changed.install_url().is_none());
        changed.build = BUILD.to_string();
        assert!(changed.install_url().is_some());
        changed.sha256 = "a".repeat(62) + "&x";
        assert!(changed.install_url().is_none());
        std::fs::write(&file, b"fake").unwrap();
        assert!(read(&file, Some(&r)).is_none());
        std::fs::write(&file, b"test").unwrap();
        let mut ready = read(&file, Some(&r)).unwrap();
        assert!(ready.has_update());
        assert!(!ready.apply(State::Available(r.clone())));
        assert!(!ready.apply(State::Failed(true)));
        assert!(matches!(ready, State::Ready(..)));
        assert!(State::Checking(true).has_update());
        assert!(State::Downloading(true).has_update());
        assert!(!State::Failed(false).has_update());
        m["build"] = BUILD.to_string().into();
        std::fs::write(&file, m.to_string()).unwrap();
        assert!(matches!(read(&file,None), Some(State::Current(r)) if r.build==BUILD.to_string()));
        assert!(ready.apply(read(&file, None).unwrap()));
        assert!(!ready.has_update());
        m["build"] = "180".into();
        std::fs::write(&file, m.to_string()).unwrap();
        assert!(matches!(read(&file, None), Some(State::Current(_))));
        std::fs::remove_file(file).unwrap();
        m["ipa_url"] = "https://music.nightwell.fun.other.example/Nightwell.ipa".into();
        assert!(parse(m.to_string().as_bytes()).is_none());
    }
}

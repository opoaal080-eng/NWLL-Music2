//! Offline audio belongs to the active account. Only files in the application
//! container can become playback sources. Never keep a picker URL in the library.
use crate::library::{audio, cover, Library, Track};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

pub fn local(id: &str) -> bool {
    id.starts_with("local_")
}
pub fn fingerprint(path: &Path) -> io::Result<String> {
    let mut input = fs::File::open(path)?;
    if !input.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut digest = Sha256::new();
    if io::copy(&mut input, &mut digest)? == 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(format!("local_{:x}", digest.finalize()))
}
/// Walk container boundaries without loading media into memory. Truncated
/// downloads can retain a valid ftyp header, including the original size tag.
pub fn inspect(path: &Path, expected: Option<u64>) -> io::Result<u64> {
    let mut f = fs::File::open(path)?;
    let len = f.metadata()?.len();
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    if len <= 256 || expected.is_some_and(|n| n != len) {
        return Err(invalid());
    }
    let mut offset = 0;
    let (mut data, mut movie) = (false, false);
    for _ in 0..4096 {
        f.seek(SeekFrom::Start(offset))?;
        let mut h = [0; 8];
        f.read_exact(&mut h)?;
        if offset == 0 && &h[4..] != b"ftyp" {
            return Err(invalid());
        }
        let (size, header) = match u32::from_be_bytes(h[..4].try_into().unwrap()) {
            0 => (len - offset, 8),
            1 => {
                let mut b = [0; 8];
                f.read_exact(&mut b)?;
                (u64::from_be_bytes(b), 16)
            }
            n => (n as u64, 8),
        };
        if size < header || size > len - offset {
            return Err(invalid());
        }
        if size > header {
            data |= &h[4..] == b"mdat";
            movie |= &h[4..] == b"moov";
        }
        offset += size;
        if offset == len && data && movie {
            return Ok(len);
        }
        if offset == len {
            break;
        }
    }
    Err(invalid())
}
pub fn imported_track(
    path: &Path,
    id: String,
    duration: f64,
    title: &str,
    artist: &str,
    album: &str,
) -> Track {
    let clean = |s: &str| {
        s.trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(256)
            .collect::<String>()
    };
    let fallback = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Без названия");
    let (mut title, mut artist) = (clean(title), clean(artist));
    if title.is_empty() {
        title = clean(fallback);
        if artist.is_empty() {
            for separator in [" — ", " - ", " – "] {
                if let Some((a, t)) = fallback.split_once(separator) {
                    if !a.trim().is_empty() && !t.trim().is_empty() {
                        artist = clean(a);
                        title = clean(t);
                        break;
                    }
                }
            }
        }
    }
    if title.is_empty() {
        title = "Без названия".into()
    }
    if artist.is_empty() {
        artist = "На этом устройстве".into()
    }
    Track {
        id,
        title,
        artist,
        album: (!album.trim().is_empty()).then(|| clean(album)),
        source: Some("local".into()),
        duration: (duration.is_finite() && duration > 0.).then_some(duration),
        ..Default::default()
    }
}
/// Staging files are discarded if the account changes before delivery.
pub struct Staging(pub PathBuf);
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
pub struct Imported {
    pub track: Track,
    pub output: Staging,
    pub artwork: Option<Vec<u8>>,
}
#[derive(Default)]
pub struct Progress {
    pub total: usize,
    pub added: usize,
    pub skipped: usize,
    pub failed: usize,
}
impl Progress {
    pub fn done(&self) -> usize {
        self.added + self.skipped + self.failed
    }
    pub fn active(&self) -> bool {
        self.done() < self.total
    }
}
impl Library {
    pub fn install_import(&mut self, dir: &Path, mut item: Imported) -> io::Result<bool> {
        let id = item.track.id.clone();
        if !local(&id) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let target = audio(dir, &id);
        if self.downloads.contains(&id) && inspect(&target, self.offline_size(&id)).is_ok() {
            return Ok(false);
        }
        let len = inspect(&item.output.0, None)?;
        fs::rename(&item.output.0, target)?;
        if let Some(data) = item
            .artwork
            .filter(|d| !d.is_empty() && d.len() <= 8 * 1024 * 1024)
        {
            let _ = crate::library::atomic(&cover(dir, &id), &data);
        }
        item.track
            .metadata
            .insert("offline_bytes".into(), len.into());
        self.tracks.insert(id.clone(), item.track);
        self.downloaded(id, len);
        Ok(true)
    }
    pub fn downloaded(&mut self, id: String, len: u64) {
        self.damaged.retain(|v| *v != id);
        self.downloads.retain(|v| *v != id);
        self.file_sizes.insert(id.clone(), len);
        self.downloads.insert(0, id)
    }
    pub fn offline_size(&self, id: &str) -> Option<u64> {
        self.file_sizes.get(id).copied()
    }
    pub fn mark_damaged(&mut self, id: &str) {
        self.downloads.retain(|v| v != id);
        if !self.damaged.iter().any(|v| v == id) {
            self.damaged.push(id.into())
        }
    }
    pub fn repairable(&self) -> Vec<String> {
        self.damaged
            .iter()
            .filter(|id| !local(id))
            .cloned()
            .collect()
    }
    pub fn forget_audio(&mut self, id: &str) {
        self.downloads.retain(|v| v != id);
        self.file_sizes.remove(id);
        self.damaged.retain(|v| v != id);
        if !local(id) {
            return;
        }
        self.tracks.remove(id);
        self.history.retain(|v| v != id);
        self.browse.forget(id);
        self.likes.retain(|v| v != id);
        self.pending.remove(id);
        self.moments.remove(id);
        self.clips.remove(id);
        self.lyrics.remove(id);
        self.sound.remove(id);
        self.profile.hidden.remove(id);
        let q = &mut self.queue;
        let playing = q.current() == Some(id);
        let preceding = q.ids.iter().take(q.index).filter(|v| *v == id).count();
        q.ids.retain(|v| v != id);
        q.index = q
            .index
            .saturating_sub(preceding)
            .min(q.ids.len().saturating_sub(1));
        q.recent.retain(|v| v != id);
        q.manual.remove(id);
        if playing {
            q.position = 0.;
            q.remaining = 0
        }
        if q.ids.is_empty() {
            *q = Default::default()
        }
    }
}

use nightwell_ios::{
    browse::{project, suggestions},
    library::{audio, cover, Library, Track},
    offline::*,
    ui::Page,
};
use std::fs;
use std::path::{Path, PathBuf};
struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!(
            "nw-offline-{}-{}-{name}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&d).unwrap();
        Self(d)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn media() -> Vec<u8> {
    let mut out = vec![];
    for (tag, bytes) in [(b"ftyp", 12), (b"moov", 120), (b"free", 16), (b"mdat", 512)] {
        out.extend(((bytes + 8) as u32).to_be_bytes());
        out.extend(tag);
        out.extend(vec![1; bytes]);
    }
    out
}
fn item(dir: &Path, src: &Path) -> Imported {
    let output = Staging(dir.join("staging.m4a"));
    fs::write(&output.0, media()).unwrap();
    let track = imported_track(src, fingerprint(src).unwrap(), 123.5, "", "", "");
    Imported {
        track,
        output,
        artwork: Some(vec![0xff, 0xd8, 0xff]),
    }
}
#[test]
fn import_is_deduplicated_and_restored_without_touching_original() {
    let root = Dir::new("library");
    let dir = &root.0;
    let src = dir.join("Кино — Апрель.mp3");
    let other = dir.join("Другое имя.mp3");
    fs::write(&src, b"original bytes").unwrap();
    fs::copy(&src, &other).unwrap();
    let id = fingerprint(&src).unwrap();
    let mut db = Library::default();
    assert!(db.install_import(dir, item(dir, &src)).unwrap());
    assert!(!db.install_import(dir, item(dir, &other)).unwrap());
    assert!(!dir.join("staging.m4a").exists());
    assert_eq!(db.tracks[&id].title, "Апрель");
    assert_eq!(db.tracks[&id].artist, "Кино");
    assert!(cover(dir, &id).exists());
    db.favorite(id.clone(), true);
    assert!(db.pending.is_empty());
    db.sync_likes(vec!["remote".into()]);
    assert_eq!(db.likes, [&id, "remote"]);
    db.save(dir).unwrap();
    let mut restored = Library::load(dir).unwrap();
    assert_eq!(restored.downloads.len(), 1);
    assert_eq!(restored.tracks[&id].duration, Some(123.5));
    fs::remove_file(audio(dir, &id)).unwrap();
    restored = Library::load(dir).unwrap();
    assert!(restored.downloads.is_empty());
    assert!(restored.damaged.contains(&id));
    assert!(restored.repairable().is_empty());
    assert!(restored.install_import(dir, item(dir, &src)).unwrap());
    assert!(restored.damaged.is_empty());
    assert_eq!(fs::read(&src).unwrap(), b"original bytes");
}
#[test]
fn failed_replacement_does_not_destroy_original_or_accept_truncation() {
    let dir = Dir::new("validation");
    let src = dir.0.join("source");
    fs::write(&src, b"recording").unwrap();
    let id = fingerprint(&src).unwrap();
    let mut db = Library::default();
    let file = audio(&dir.0, &id);
    fs::write(&file, b"previous").unwrap();
    let candidate = item(&dir.0, &src);
    let mut bytes = media();
    let len = bytes.len() as u64;
    assert_eq!(inspect(&candidate.output.0, Some(len)).unwrap(), len);
    assert!(inspect(&candidate.output.0, Some(len + 1)).is_err());
    bytes.pop();
    fs::write(&candidate.output.0, bytes).unwrap();
    assert!(db.install_import(&dir.0, candidate).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"previous");
    let mut oversized = media();
    oversized[0..4].copy_from_slice(&1u32.to_be_bytes());
    oversized[8..16].copy_from_slice(&u64::MAX.to_be_bytes());
    fs::write(&file, oversized).unwrap();
    assert!(inspect(&file, None).is_err());
    assert!(db.downloads.is_empty());
}
#[test]
fn private_tracks_are_not_replaced_or_suggested_to_online_services() {
    let mut db = Library::default();
    let id = "local_123";
    let t = imported_track(
        Path::new("unknown.mp3"),
        id.into(),
        f64::NAN,
        "Мой трек",
        "Личный артист",
        "Демо",
    );
    assert_eq!(t.album.as_deref(), Some("Демо"));
    assert_eq!(t.duration, None);
    db.tracks.insert(id.into(), t);
    db.downloaded(id.into(), 500);
    db.favorite(id.into(), true);
    assert!(db
        .merge(vec![Track {
            id: id.into(),
            title: "Remote".into(),
            ..Default::default()
        }])
        .is_empty());
    assert_eq!(db.tracks[id].title, "Мой трек");
    assert_eq!(suggestions(&db, &db.downloads, "Личный"), (vec![], vec![]));
    db.session.browse.query = Some("личный демо".into());
    assert_eq!(
        project(&db, &Page::Downloads, &db.downloads, false, 100),
        [id]
    );
    db.mark_damaged(id);
    db.mark_damaged("cloud");
    assert_eq!(db.repairable(), ["cloud"]);
    assert!(project(&db, &Page::Likes, &db.likes, true, 100).is_empty());
    db.favorite(id.into(), false);
    assert!(db.pending.is_empty());
}
#[test]
fn deletion_preserves_queue_index_and_history_for_other_tracks() {
    let mut db = Library::default();
    let id = "local_a";
    let ids = vec![id.into(), "b".into(), "c".into()];
    db.queue.start(&ids, 1, false);
    db.queue.position = 19.;
    db.likes = ids.clone();
    db.history = ids;
    db.browse.listen(id, "s", 100, 80.);
    db.forget_audio(id);
    assert_eq!(db.queue.current(), Some("b"));
    assert_eq!(db.queue.position, 19.);
    assert_eq!(db.likes, ["b", "c"]);
    assert_eq!(db.history, db.likes);
    assert!(db.browse.ranked(7, 101).is_empty());
    db.queue.start(&["local_b".into()], 0, false);
    db.forget_audio("local_b");
    assert_eq!(db.queue.current(), None);
}

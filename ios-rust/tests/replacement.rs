use nightwell_ios::{
    api::{Job, Request},
    library::{Library, Playlist, Track},
    playback::Queue,
    replacement::{ordered, replacing, Change, Matcher, Outcome, Recording, Stage, Target},
};
use serde_json::{json, Value};

fn track(id: &str, title: &str, duration: f64) -> Track {
    Track {
        id: id.into(),
        artist: "Кино".into(),
        title: title.into(),
        duration: Some(duration),
        ..Default::default()
    }
}
fn ids(list: &str) -> Vec<String> {
    list.split_whitespace().map(str::to_owned).collect()
}
fn change(target: Target) -> Change {
    Change::new(1, target, "old".into(), "new".into(), ids("a old b")).unwrap()
}
fn request(c: &Change) -> Request {
    Request::new(Job::Replace(c.clone()), json!({}))
}
fn tracks(list: &str) -> Vec<Track> {
    ids(list)
        .iter()
        .map(|id| track(id, "Перемен", 180.))
        .collect()
}
fn snapshot(list: &str, version: u64) -> Value {
    json!({"ok":true,"tracks":tracks(list),"playlist_order_version":version})
}
fn progress(c: &mut Change, reply: Value, expected: Stage) {
    assert_eq!(c.advance(&reply), Outcome::Next(expected));
    c.stage = expected;
}

#[test]
fn recording_code_requires_valid_format_and_can_override_different_metadata() {
    let mut t = track("1", "Пачка сигарет", 200.);
    let mut b = track("2", "Different title", 100.);
    t.metadata.insert("isrc".into(), json!("US-ABC-22-12345"));
    b.metadata.insert("isrc".into(), json!("usabc2212345"));
    let m = Matcher::new(&t);
    assert_eq!(m.score(&Recording::from(&b)), 100);
    assert_eq!(m.score(&Recording::from(&t)), 0);
    t.metadata.insert("isrc".into(), json!("abc"));
    b.metadata.insert("isrc".into(), json!("abc"));
    assert_eq!(Matcher::new(&t).score(&Recording::from(&b)), 0);
}
#[test]
fn same_song_ignores_provider_labels_but_respects_version_artist_and_duration() {
    let m = Matcher::new(&track("old", "Звезда по имени Солнце", 200.));
    let rank = |title: &str, d| m.score(&Recording::from(&track("new", title, d)));
    assert_eq!(
        rank("Zvezda po imeni solntse (Official Music Video).mp3", 206.),
        90
    );
    assert_eq!(rank("Звезда по имени Солнце (при участии Гость)", 0.), 65);
    assert_eq!(rank("Звезда по имени Солнце (Live Audio)", 201.), 0);
    assert_eq!(rank("Звезда по имени Солнце (ремикс)", 200.), 0);
    assert_eq!(rank("Звезда по имени Солнце", 208.), 0);
    let mut other = track("new", "Звезда по имени Солнце", 200.);
    other.artist = "Другая группа".into();
    assert_eq!(m.score(&Recording::from(&other)), 0);
}
#[test]
fn results_are_deduplicated_and_limited_to_twelve() {
    let m = Matcher::new(&track("old", "Перемен", 180.));
    let mut v = vec![track("same", "Перемен", 0.), track("same", "Перемен", 181.)];
    v.extend((0..40).map(|i| track(&i.to_string(), "Перемен", 0.)));
    let rows = m.ranked(v.iter().map(Recording::from));
    assert_eq!(rows.len(), 12);
    assert_eq!(rows[0], (90, "same".into()));
    assert_eq!(rows.iter().filter(|(_, id)| id == "same").count(), 1);
}
#[test]
fn audition_preserves_queue_then_replacement_keeps_preview_playhead() {
    let mut q = Queue::default();
    q.start(&ids("a old b c"), 1, true);
    assert!(q.audition("new"));
    assert_eq!(q.ids, ids("a old new b c"));
    q.position = 21.;
    assert!(q.replace_recording("old", "new"));
    assert_eq!(q.ids, ids("a new b c"));
    assert_eq!(q.current(), Some("new"));
    assert_eq!(q.position, 21.);
    assert!(q.wave);
    assert!(!q.replace_recording("old", "new"));
}
#[test]
fn replacing_a_queued_song_does_not_restart_the_current_recording() {
    let mut q = Queue::default();
    q.start(&ids("new a a b old"), 2, false);
    q.manual.insert("old".into());
    q.position = 8.;
    assert!(q.replace_recording("old", "new"));
    assert_eq!(q.ids, ids("a a b new"));
    assert_eq!(q.index, 1);
    assert_eq!(q.position, 8.);
    assert!(q.manual.contains("new"));
    assert!(q.replace_recording("a", "other"));
    assert_eq!(q.position, 0.);
    assert_eq!(q.current(), Some("other"));
}
#[test]
fn local_files_never_go_to_remote_collections() {
    let mut db = Library::default();
    db.queue.start(&ids("old"), 0, false);
    db.likes = ids("old");
    db.lists.push(Playlist {
        id: "p".into(),
        name: "Тест".into(),
    });
    db.contents.insert("p".into(), ids("old"));
    assert_eq!(db.targets("old", "local_123", true), [Target::Queue]);
    assert_eq!(db.targets("old", "new", false), [Target::Queue]);
    assert_eq!(
        db.targets("old", "new", true),
        [Target::Queue, Target::Likes, Target::List("p".into())]
    );
    assert!(Change::new(
        1,
        Target::Likes,
        "old".into(),
        "local_123".into(),
        ids("old")
    )
    .is_none());
}
#[test]
fn missing_or_partial_confirmation_never_authorizes_removal() {
    let mut c = change(Target::Likes);
    assert_eq!(c.advance(&json!({"ids":["a"]})), Outcome::Failed);
    progress(&mut c, json!({"ids":["old"]}), Stage::Add);
    assert_eq!(request(&c).method, "POST");
    assert!(!request(&c).retry(503, 0));
    assert_eq!(c.advance(&json!({"ok":false})), Outcome::Failed);
    progress(&mut c, json!({"ok":true}), Stage::Verify);
    assert_eq!(request(&c).method, "GET");
    for invalid in [
        json!({"ids":["old"]}),
        json!({"ids":["new"]}),
        json!({"ok":false,"ids":["old","new"]}),
        json!({}),
    ] {
        assert_eq!(c.advance(&invalid), Outcome::Failed);
    }
    progress(&mut c, json!({"ids":["old","new"]}), Stage::Remove);
    assert_eq!(request(&c).method, "DELETE");
    assert!(request(&c).path.ends_with("/likes/old"));
    progress(&mut c, json!({"ok":true}), Stage::Final);
    assert_eq!(c.advance(&json!({"ids":["new","old"]})), Outcome::Failed);
    assert_eq!(
        c.advance(&json!({"ids":["new"]})),
        Outcome::Done(ids("new"), 0)
    );
}
#[test]
fn modern_playlist_replacement_is_atomic_and_uses_server_order() {
    let mut c = change(Target::List("p/q".into()));
    progress(&mut c, snapshot("a old b", 2), Stage::Atomic);
    assert_eq!(request(&c).method, "POST");
    assert!(request(&c)
        .path
        .ends_with("/playlists/p%2Fq/replace/old/new"));
    assert_eq!(c.advance(&snapshot("a old b new", 2)), Outcome::Failed);
    assert_eq!(
        c.advance(&snapshot("b new a", 2)),
        Outcome::Done(ids("b new a"), 2)
    );
    let mut db = Library::default();
    db.finish_change(&c, ids("b new a"), 2);
    assert_eq!(db.contents["p/q"], ids("b new a"));
    assert!(db.preferred.lists.is_empty());
}
#[test]
fn legacy_playlist_and_duplicate_candidate_keep_original_position_across_refresh() {
    let mut c = change(Target::List("p".into()));
    progress(&mut c, snapshot("new a old b", 1), Stage::Verify);
    progress(&mut c, snapshot("new a old b", 1), Stage::Remove);
    progress(&mut c, json!({"ok":true}), Stage::Final);
    assert_eq!(
        c.advance(&snapshot("new a b", 1)),
        Outcome::Done(ids("new a b"), 1)
    );
    let mut db = Library::default();
    db.finish_change(&c, ids("new a b"), 1);
    assert_eq!(db.contents["p"], ids("a new b"));
    assert_eq!(
        db.playlist_snapshot("p", tracks("x new b a"), 1),
        ids("x a new b")
    );
    assert_eq!(
        db.playlist_snapshot("p", tracks("new b a"), 2),
        ids("new b a")
    );
    assert_eq!(replacing(&ids("new a old b"), "old", "new"), ids("a new b"));
    assert_eq!(ordered(&ids("x new a"), &ids("a new b")), ids("x a new"));
}
#[test]
fn favorites_preserve_position_and_do_not_overwrite_a_custom_profile() {
    let c = change(Target::Likes);
    let mut db = Library::default();
    db.sound.entry("old".into()).or_default().pitch = 3.;
    db.finish_change(&c, ids("new a b"), 0);
    assert_eq!(db.sound["new"].pitch, 3.);
    let s = db.sound.get_mut("new").unwrap();
    s.enabled = true;
    s.pitch = 5.;
    db.finish_change(&c, ids("new a b"), 0);
    assert_eq!(db.sound["new"].pitch, 5.);
    let mut db: Library = serde_json::from_value(serde_json::to_value(&db).unwrap()).unwrap();
    db.sync_likes(ids("other new a b"));
    assert_eq!(db.likes, ids("other a new b"));
    db.sync_likes(ids("other a b"));
    assert_eq!(db.likes, ids("other a b"));
}

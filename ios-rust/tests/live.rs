use nightwell_ios::{
    library::{Library, Track},
    live::{Events, Replica, Snapshot},
    ui::*,
    wave::{Refill, RefillResult},
};
use serde_json::json;

#[test]
fn split_events_mirror_without_echo_and_recover_conflict() {
    let raw=": keepalive\r\n\r\ndata: {\"revision\":2,\"device_id\":\"телефон\",\r\ndata: \"track_id\":\"b\",\"queue\":[\"a\",\"b\"],\"position\":13.5,\"playing\":true}\r\n\r\n";
    let mut parser = Events::default();
    let events: Vec<_> = raw
        .as_bytes()
        .chunks(1)
        .filter_map(|bytes| parser.push(bytes).unwrap())
        .collect();
    assert_eq!(events.len(), 1);
    let state = &events[0];
    let mut r = Replica::default();
    let mut db = Library::default();
    assert!(r.observe(state, "ios"));
    assert!(state.mirror(&mut db.queue));
    assert_eq!(db.queue.current(), Some("b"));
    assert_eq!(db.queue.position, 13.5);
    assert!(!r.observe(state, "ios"));
    assert!(r.write(&db.queue, "ios", true, true).is_none());
    r.play();
    let body = r.write(&db.queue, "ios", true, false).unwrap();
    assert_eq!(body["revision"], 2);
    assert_eq!(body["takeover"], true);
    r.complete(409, None);
    assert!(r.needs_read());
    assert!(!r.publishing());
    assert!(r.observe(state, "ios"));
    r.play();
    assert!(r.write(&db.queue, "ios", true, false).is_some());
    r.complete(200, Some(3));
    assert!(r.publishing());
    assert!(!r.observe(state, "ios"));
    let own = Snapshot::local_state(&db.queue, "ios", true, 4).unwrap();
    assert!(!r.observe(&own, "ios"));
    db.queue.start(&["local_file".into()], 0, false);
    assert!(Snapshot::local_state(&db.queue, "ios", true, 4).is_none());
    assert!(Snapshot::parse(
        json!({"device_id":"other","revision":5,"queue":["local_file"],"track_id":"local_file"})
    )
    .is_none());
}
fn track(n: usize) -> Track {
    Track {
        id: n.to_string(),
        artist: format!("Artist {n}"),
        title: format!("Title {n}"),
        ..Default::default()
    }
}
#[test]
fn wave_ignores_stale_batches_and_keeps_user_order() {
    let mut db = Library::default();
    let ids = db.merge((0..18).map(track).collect());
    db.queue.start(&ids, 0, true);
    let mut f = Refill::default();
    assert!(f.request(&db, 10).is_none());
    db.queue.index = 1;
    let (g, _) = f.request(&db, 10).unwrap();
    assert!(f.request(&db, 10).is_none());
    db.queue.start(&ids, 1, true);
    assert_eq!(
        f.receive(&mut db, g, vec![track(40)], 11),
        RefillResult::Ignore
    );
    let (g, _) = f.request(&db, 12).unwrap();
    db.queue.ids.insert(2, "manual".into());
    assert_eq!(
        f.receive(&mut db, g, vec![track(0), track(1), track(50)], 13),
        RefillResult::Added
    );
    assert_eq!(db.queue.ids[2], "manual");
    assert_eq!(db.queue.ids.len(), 20);
    assert_eq!(db.queue.ids.last().unwrap(), "50");
    db.queue.start(&ids, 17, true);
    f.wait(&db);
    for n in 0..4 {
        let (g, _) = f.request(&db, n + 30).unwrap();
        assert_eq!(
            f.receive(&mut db, g, vec![], n + 30),
            if n == 3 {
                RefillResult::Exhausted
            } else {
                RefillResult::Ignore
            }
        );
    }
}
#[test]
fn credit_replaces_uploader_and_survives_reload() {
    let mut t = Track {
        title: "MAUR - Фарарей".into(),
        artist: "Khomenko.01 🇺🇦".into(),
        source: Some("soundcloud".into()),
        ..track(1)
    };
    t.resolve_credit();
    assert_eq!(t.artist, "MAUR");
    assert_eq!(t.title, "Фарарей");
    assert_eq!(t.metadata["uploader"], "Khomenko.01 🇺🇦");
    t.resolve_credit();
    assert_eq!(t.artist, "MAUR");
    let mut t = track(2);
    t.title = "Песня (feat. Алиса).mp3".into();
    t.metadata.insert("metadata_artist".into(), "Автор".into());
    t.resolve_credit();
    assert_eq!(t.title, "Песня");
    assert!(t.artist.contains("Автор") && t.artist.contains("Алиса"));
}
#[test]
fn blank_search_never_shows_stale_catalog() {
    let mut db = Library::default();
    let ids = db.merge((0..100).map(track).collect());
    for query in ["", " \n\t", "Artist"] {
        let m = Model {
            db: &db,
            page: &Page::Search,
            ids: &ids,
            offset: 0,
            query,
            playing: false,
            signed_in: true,
            email: "",
            challenge: false,
            busy: false,
            connected: true,
            notice: "",
            wave_loading: false,
            minutes: None,
            downloading: &Default::default(),
        };
        let screen = scene(&m, 393., 852., 63., 34.);
        assert_eq!(
            screen
                .content
                .iter()
                .any(|(_, item)| matches!(item, Item::Rows(_))),
            query == "Artist"
        )
    }
}

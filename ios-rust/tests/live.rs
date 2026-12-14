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
    assert_eq!(db.queue.position, 0.); // A legacy offset is never imported.
    assert!(!r.observe(state, "ios"));
    assert!(r.write(&db.queue, "ios", true).is_none());
    r.play();
    let body = r.write(&db.queue, "ios", true).unwrap();
    assert_eq!(body["revision"], 2);
    assert_eq!(body["takeover"], true);
    r.complete(409, None);
    assert!(r.needs_read());
    assert!(!r.publishing());
    assert!(r.observe(state, "ios"));
    r.play();
    assert!(r.write(&db.queue, "ios", true).is_some());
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
            playback: &Default::default(),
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

#[test]
fn route_changes_follow_owner_without_echo_or_clock_reset() {
    let mut r = Replica::default();
    let mut db = Library::default();
    let mut s = Snapshot::parse(
        json!({"revision":5,"device_id":"ios_12345678","track_id":"x",
        "queue":["x"],"playing":true,"position":3.0}),
    )
    .unwrap();
    assert!(r.observe(&s, "here"));
    s.mirror(&mut db.queue);
    assert_eq!(r.remote().unwrap().label(None), "iPhone / iPad");
    let raw = "data: {\"revision\":5,\"device_id\":\"ios_12345678\",\"device_name\":\"iPhone Иры\",\"output_name\":\"AirPods Pro\",\"track_id\":\"x\",\"queue\":[\"x\"],\"playing\":true}\n\n";
    let mut parser = Events::default();
    let richer = raw
        .as_bytes()
        .chunks(1)
        .find_map(|b| parser.push(b).unwrap())
        .unwrap();
    assert!(!r.observe(&richer, "here"));
    assert_eq!(r.remote().unwrap().label(None), "iPhone Иры · AirPods Pro");
    assert!(!r.observe(&s, "here"));
    assert_eq!(r.remote().unwrap().label(None), "iPhone Иры · AirPods Pro");
    s.revision = 6;
    s.device_name = Some("iPad".into());
    s.device_id = "another".into();
    assert!(r.observe(&s, "here"));
    assert!(!s.mirror(&mut db.queue));
    assert!(!r.observe(&richer, "here"));
    assert_eq!(r.remote().unwrap().label(None), "iPad");
    r.changed();
    assert!(r.write(&db.queue, "here", false).is_none());
    s.revision = 7;
    s.playing = false;
    assert!(r.observe(&s, "here"));
    assert!(r.remote().is_none());
    s.revision = 8;
    s.playing = true;
    assert!(r.observe(&s, "here"));
    r.play();
    assert!(r.remote().is_none());
    let first = r.write(&db.queue, "here", true).unwrap();
    assert_eq!(first["takeover"], true);
    assert!(first.get("device_name").is_none());
    r.output_changed();
    r.complete(200, Some(9));
    let change = r.write(&db.queue, "here", true).unwrap();
    assert_eq!(change["takeover"], false);
}

#[test]
fn output_labels_are_bounded_and_headers_are_ascii() {
    use nightwell_ios::live::PlaybackDevice;
    let local = PlaybackDevice::new(" iPhone  ", "iPhone");
    assert_eq!(local.local_label(), "iPhone");
    let bt = PlaybackDevice::new("iPhone  Иры", "🎧\r\n\u{202e} AirPods");
    assert_eq!(bt.local_label(), "🎧 AirPods");
    assert_eq!(bt.headers()[1].1, "%F0%9F%8E%A7%20AirPods");
    assert_eq!(bt.headers()[0].1, "iPhone%20%D0%98%D1%80%D1%8B");
    let s = Snapshot::parse(json!({"revision":2,"device_id":"opaque","device_name":1234,
        "output_name":"ю".repeat(500),"track_id":"x","queue":["x"],"playing":true}))
    .unwrap();
    assert_eq!(s.output_name.unwrap().chars().count(), 64);
    assert_eq!(s.device_name.as_deref(), Some(""));
}

#[test]
fn legacy_device_ids_use_only_matching_visible_account_entries() {
    let registry = serde_json::from_value(json!({"count":2,"limit":5,"devices":[
        {"id":"opaque","platform":"windows","name":"Рабочий ПК","blocked":false,"current":false},
        {"id":"blocked","platform":"ios","name":"Hidden","blocked":true,"current":false}
    ]}))
    .unwrap();
    let mut r = Replica::default();
    for (revision, id, label) in [
        (1, "opaque", "Рабочий ПК"),
        (2, "blocked", "Другое устройство"),
        (3, "android_token", "Android"),
    ] {
        let s = Snapshot::parse(
            json!({"revision":revision,"device_id":id,"track_id":"x","queue":["x"],"playing":true}),
        )
        .unwrap();
        assert!(r.observe(&s, "here"));
        assert_eq!(r.remote().unwrap().label(Some(&registry)), label);
    }
}

#[test]
fn compact_session_sends_changes_only_and_never_serializes_queue() {
    let mut r = Replica::default();
    let mut db = Library::default();
    let ids: Vec<_> = (0..10000).map(|i| format!("track-{i}")).collect();
    db.queue.start(&ids, 8700, true);
    let q = &mut db.queue;
    r.observe(
        &Snapshot::parse(json!({"compact":true,"revision":0})).unwrap(),
        "here",
    );
    r.play();
    assert_eq!(
        r.write(q, "here", true).unwrap(),
        json!({"revision":0,"device_id":"here","track_id":"track-8700","takeover":true,"playing":true})
    );
    r.complete(200, Some(1));
    for second in 1..=600 {
        q.position = second as f64;
        q.shuffle = !q.shuffle;
        r.changed();
        assert!(r.write(q, "here", true).is_none());
    }
    r.changed();
    assert_eq!(r.write(q, "here", false).unwrap()["playing"], false);
    r.complete(200, Some(2));
    q.select(8701);
    r.play();
    let next = r.write(q, "here", true).unwrap();
    assert_eq!(next["track_id"], "track-8701");
    assert_eq!(next.as_object().unwrap().len(), 5);
    assert_eq!(q.ids, ids);
}
#[test]
fn compact_updates_keep_local_order_and_settings() {
    let mut db = Library::default();
    let q = &mut db.queue;
    q.start(&["a".into(), "b".into(), "c".into()], 0, true);
    q.repeat = 2;
    q.shuffle = true;
    q.position = 18.;
    let mut state = Snapshot::parse(
        json!({"revision":4,"device_id":"remote","track_id":"a","playing":false,"compact":true}),
    )
    .unwrap();
    assert!(!state.mirror(q));
    assert_eq!(q.position, 18.);
    state.track_id = "b".into();
    assert!(state.mirror(q));
    assert_eq!(q.ids, ["a", "b", "c"]);
    state.track_id = "new".into();
    assert!(state.mirror(q));
    assert_eq!(q.ids, ["a", "b", "new", "c"]);
    assert_eq!(q.position, 0.);
    assert!(q.shuffle && q.wave && q.repeat == 2);
}

#[test]
fn source_follows_the_queue_not_favorite_membership_or_navigation() {
    let mut db = Library::default();
    let replica = Replica::default();
    let ids = ["one".to_owned(), "two".to_owned()];
    db.likes = ids.to_vec();
    db.lists.push(nightwell_ios::library::Playlist {
        id: "p".into(),
        name: "Ночная дорога".into(),
    });
    for (page, expected) in [
        (Page::Likes, "Избранное"),
        (Page::Library, "Избранное"),
        (Page::List("p".into()), "Ночная дорога"),
    ] {
        let source = page.playback_source(&db).to_owned();
        db.queue.start_from(&ids, 0, false, &source);
        assert!(db.queue.advance(false, 0));
        let copy = serde_json::from_slice(&serde_json::to_vec(&db.queue).unwrap()).unwrap();
        assert_eq!(
            replica.source_caption(&copy, true),
            Some(format!("Играет {expected}"))
        );
        assert_eq!(replica.source_caption(&copy, false), None);
        assert_eq!(Page::Queue.playback_source(&db), expected);
    }
    db.queue.start(&ids, 0, true);
    assert_eq!(
        replica.source_caption(&db.queue, true).as_deref(),
        Some("Играет Твой ритм")
    );
    db.queue.start(&ids, 0, false);
    assert_eq!(replica.source_caption(&db.queue, true), None);
}

#[test]
fn source_changes_without_restarting_track_or_sending_queue() {
    let mut r = Replica::default();
    let mut q = nightwell_ios::playback::Queue::default();
    let ids = ["a".to_owned()];
    r.observe(
        &Snapshot::parse(json!({"revision":0,"compact":true})).unwrap(),
        "here",
    );
    q.start_from(&ids, 0, false, "Избранное");
    r.play();
    assert!(r.write(&q, "here", true).is_some());
    r.complete(200, Some(1));
    q.start_from(&ids, 0, false, "Микс 1");
    r.play();
    let update = r.write(&q, "here", true).unwrap();
    assert_eq!(update.as_object().unwrap().len(), 5);
    assert_eq!(
        nightwell_ios::live::source_header(&q),
        "%D0%9C%D0%B8%D0%BA%D1%81%201"
    );
    r.complete(200, Some(2));
    r.play();
    assert!(r.write(&q, "here", true).is_none());
    let mut remote = Snapshot::parse(
        json!({"revision":3,"compact":true,"device_id":"other","playing":true,"track_id":"a"}),
    )
    .unwrap();
    assert!(r.observe(&remote, "here"));
    assert_eq!(r.source_caption(&q, false), None);
    remote.playback_source = Some("Музыка 2".into());
    assert!(!r.observe(&remote, "here"));
    assert_eq!(
        r.source_caption(&q, false).as_deref(),
        Some("Играет Музыка 2")
    );
    assert_eq!(q.source_name(), "Микс 1");
    remote.revision = 4;
    remote.playing = false;
    assert!(r.observe(&remote, "here"));
    assert!(r.source_caption(&q, false).is_none());
}

#[test]
fn track_caption_and_device_follow_playback_without_a_collection() {
    use nightwell_ios::access::Device;
    let mut db = Library::default();
    let ids = db.merge(vec![track(1), track(2)]);
    db.queue.start(&ids, 0, false);
    let device = |id: &str, current, blocked| Device {
        id: id.into(),
        name: id.into(),
        platform: "ios".into(),
        current,
        blocked,
    };
    let mut replica = Replica::default();
    for (revision, local, remote, expected) in [
        (0, false, false, None),
        (0, true, false, Some("Играет Title 1 · Artist 1")),
        (1, false, true, Some("Играет Title 2 · Artist 2")),
        (2, false, false, None),
    ] {
        if revision > 0 {
            let state=Snapshot::parse(json!({"revision":revision,"device_id":"pc","track_id":"2","playing":remote,"compact":true})).unwrap();
            assert!(replica.observe(&state, "here"));
        }
        let m = Model {
            playback: &replica,
            db: &db,
            page: &Page::Full,
            ids: &ids,
            offset: 0,
            query: "",
            playing: local,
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
        assert_eq!(m.playing_caption().as_deref(), expected);
        assert_eq!(
            m.track_state("1", 0),
            if remote {
                None
            } else if local {
                Some(TrackState::Playing)
            } else {
                Some(TrackState::Paused)
            }
        );
        assert_eq!(m.track_state("2", 1), remote.then_some(TrackState::Playing));
        assert_eq!(
            m.device_track(&device("here", true, false)),
            local.then_some("1")
        );
        assert_eq!(
            m.device_track(&device("pc", false, false)),
            remote.then_some("2")
        );
        assert_eq!(m.device_track(&device("pc", false, true)), None);
        assert_eq!(m.device_track(&device("other", false, false)), None);
    }
}

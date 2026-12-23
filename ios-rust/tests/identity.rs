use nightwell_ios::{
    api::{Job, Request},
    identity::{Calendar, Remote, Statistics},
    library::{Library, Track},
};
use serde_json::json;
#[test]
fn periods_use_local_midnights_and_include_offline_plays() {
    let mut db = Library::default();
    let today = 900 * 86400;
    let mut days = std::array::from_fn(|i| today - (6 - i as u64) * 86400);
    days[3] += 3600;
    db.session.identity.clock = Calendar {
        days,
        now: today + 1,
        month: today - 31 * 86400,
        year: today - 365 * 86400,
        thirty: today - 29 * 86400,
        annual: today - 364 * 86400,
        first_weekday: 3,
    };
    for (id, artist) in [("local_1", "Луна"), ("a", "Кино"), ("b", "Кино")] {
        db.tracks.insert(
            id.into(),
            Track {
                id: id.into(),
                artist: artist.into(),
                title: format!("Трек {id}"),
                ..Default::default()
            },
        );
    }
    db.browse.listen("a", "1", today - 380 * 86400, 100.);
    db.browse.listen("b", "2", today - 80 * 86400, 200.);
    db.browse.listen("a", "3", days[3] - 1, 50.);
    db.browse.listen("b", "4", days[3], 50.);
    db.browse.listen("local_1", "5", today, 150.);
    db.browse.listen("local_1", "5", today, 180.);
    db.browse.listen("a", "6", today + 2, 500.);
    let c = &db.session.identity.clock;
    assert_eq!(db.summary(0).seconds, 580.);
    assert_eq!(db.summary(c.year).seconds, 480.);
    let month = db.summary(c.month);
    assert_eq!(month.week, [0., 0., 50., 50., 0., 0., 180.]);
    assert_eq!(month.plays, 3);
    assert_eq!(month.tracks.len(), 3);
    assert_eq!(month.artists[0], ("Луна".into(), 180.));
    let cards = db.stories();
    assert_eq!(cards[1].value, "Луна");
    assert_eq!(cards[2].value, "Трек local_1");
    assert_eq!(cards[3].value, "3 трека");
    db.session.identity.story_period = 2;
    assert_eq!(db.stories()[1].value, "Кино");
}
#[test]
fn premium_statistics_require_both_checks_and_stay_out_of_library_snapshot() {
    let mut state = Remote::Checking(0);
    assert!(!state.checked(true, true));
    assert!(!state.checked(true, true));
    assert!(state.checked(false, true));
    assert!(!state.checked(false, true));
    assert!(matches!(state, Remote::Loading));
    state = Remote::Checking(0);
    assert!(!state.checked(false, false));
    assert!(!state.checked(true, false));
    assert!(matches!(state, Remote::Locked));
    let request = Request::new(Job::Statistics, json!(null));
    assert_eq!(request.method, "GET");
    assert!(request.path.ends_with("/api/premium/statistics"));
    let data:Statistics=serde_json::from_value(json!({"seconds":7300,"sessions":2,"months":[{"month":"2026-12","seconds":7300}],"artists":[{"artist":"A","seconds":7200}],"tracks":[{"title":"PRIVATE_ACCOUNT_TRACK","artist":"A","seconds":3600}]})).unwrap();
    assert_eq!(data.tracks[0].name, "PRIVATE_ACCOUNT_TRACK");
    let mut db = Library::default();
    db.session.identity.remote = Remote::Ready(data);
    assert!(!serde_json::to_string(&db)
        .unwrap()
        .contains("PRIVATE_ACCOUNT_TRACK"));
}

#[test]
fn ranking_uses_song_credits_for_both_sources_and_ignores_unattributed_uploads() {
    let mut db = Library::default();
    db.session.identity.clock.now = 100;
    for row in [
        json!({"id":"sc_1","source":"soundcloud","artist":"Channel A","title":"Song","metadata_artist":"Аня, Борис"}),
        json!({"id":"sc_2","source":"soundcloud","artist":"Channel B","title":"Song"}),
        json!({"id":"sc_3","source":"soundcloud","artist":"Channel C","title":"Аня - Заглавие"}),
        json!({"id":"file","artist":"Кино","title":"Группа крови"}),
    ] {
        let mut t: Track = serde_json::from_value(row).unwrap();
        t.resolve_credit();
        db.browse.listen(&t.id, &t.id, 90, 60.);
        db.tracks.insert(t.id.clone(), t);
    }
    let summary = db.summary(0);
    assert_eq!(summary.seconds, 240.);
    assert_eq!(
        summary.artists,
        vec![
            ("Аня".into(), 120.),
            ("Борис".into(), 60.),
            ("Кино".into(), 60.)
        ]
    );
    let Remote::Ready(stats)=db.account_statistics(json!({"seconds":240,"sessions":4,"months":[],
      "artists":[{"artist":"Channel B","seconds":60},{"artist":"Кино","seconds":60},{"artist":"АНЯ, Борис","seconds":60},{"artist":"Аня","seconds":60}],
      "tracks":[{"track_id":"sc_1","title":"Song","artist":"Channel A","seconds":60}]})) else {panic!()};
    assert_eq!(
        stats
            .artists
            .into_iter()
            .map(|r| (r.name, r.seconds))
            .collect::<Vec<_>>(),
        summary.artists
    );
}

#[test]
fn listening_reports_are_cumulative_account_scoped_and_retryable() {
    let mut db = Library::default();
    db.browse
        .record_play("local_file", "offline", 1, 14., false);
    assert!(db.browse.next_report(1).is_none());
    db.browse.record_play("song", "first", 5, 5., false);
    let first = db.browse.next_report(5).unwrap();
    assert_eq!(first["seconds"], 5.);
    db.browse.record_play("song", "first", 20, 20., true);
    assert!(db.browse.next_report(20).is_none());
    assert!(db.browse.report_done(200, &json!({"ok":true}), 20));
    let end = db.browse.next_report(21).unwrap();
    assert_eq!(
        end,
        json!({"track_id":"song","session_id":"first","seconds":20.,"skipped":true})
    );
    assert!(!db.browse.report_done(502, &json!({}), 22));
    assert!(db.browse.next_report(23).is_none());
    assert_eq!(db.browse.next_report(28).unwrap(), end);
    let mut restored: Library = serde_json::from_slice(&serde_json::to_vec(&db).unwrap()).unwrap();
    assert_eq!(restored.browse.next_report(30).unwrap(), end);
    assert!(restored.browse.report_done(200, &json!({"ok":true}), 30));
    assert!(!restored.browse.reports_pending());
    assert!(!Library::default().browse.reports_pending());
}

#[test]
fn cached_cards_and_verified_names_follow_edits_and_listening() {
    let mut db = Library::default();
    db.session.identity.clock.now = 50;
    let track = |artist: &str| Track {
        id: "x".into(),
        artist: artist.into(),
        title: "Трек".into(),
        ..Default::default()
    };
    let artist = |db: &Library| {
        let Remote::Ready(s) = db.account_statistics(json!({
            "seconds":10,"sessions":1,"months":[],"tracks":[],
            "artists":[{"artist":"Луна","seconds":5},{"artist":"Кино","seconds":5}]
        })) else {
            panic!()
        };
        assert_eq!(s.artists.len(), 1);
        s.artists[0].name.clone()
    };
    db.merge(vec![track("Луна")]);
    db.browse.listen("x", "session", 20, 10.);
    assert_eq!(artist(&db), "Луна");
    assert_eq!(db.stories()[1].value, "Луна");
    db.merge(vec![track("Кино")]);
    assert_eq!(artist(&db), "Кино");
    assert_eq!(db.stories()[1].value, "Кино");
    db.browse.listen("x", "session", 20, 3600.);
    assert_eq!(db.stories()[0].value, "1,0 ч");
    db.session.identity.clock.now = 10;
    assert_eq!(db.stories()[0].value, "0,0 ч");
    db.session.identity.clock.now = 50;
    assert_eq!(db.stories()[0].value, "1,0 ч");
    db.browse.forget("x");
    assert_eq!(db.stories()[0].value, "0,0 ч");
}

#[test]
fn rankings_expire_at_both_ends_of_the_window() {
    let mut db = Library::default();
    db.browse.listen("a", "s1", 1, 1.);
    db.browse.listen("b", "s2", 20, 2.);
    assert_eq!(db.browse.ranked(1, 10), ["a"]);
    assert_eq!(db.browse.ranked(1, 20), ["b", "a"]);
    assert_eq!(db.browse.ranked(1, 86401), ["b"]);
    assert_eq!(db.browse.ranked(30, 86401), ["b", "a"]);
    db.browse.listen("a", "s3", 30, 3.);
    assert_eq!(db.browse.ranked(30, 86401), ["a", "b"]);
    db.browse.forget("a");
    assert_eq!(db.browse.ranked(30, 86401), ["b"]);
}

#[test]
fn compact_checkpoint_restores_progress_and_acknowledgements() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("nw-listen-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let mut db = Library::default();
    db.queue.start(&["a".into(), "b".into()], 0, false);
    db.browse.record_play("a", "s1", 5, 5., false);
    db.save(&dir).unwrap();
    let original = fs::read(dir.join("library.json")).unwrap();
    db.browse.record_play("a", "s1", 25, 25., false);
    db.queue.position = 60.;
    db.checkpoint(&dir).unwrap();
    let mut restored = Library::load(&dir).unwrap();
    restored.session.identity.clock.now = 50;
    assert_eq!(restored.summary(0).seconds, 25.);
    assert_eq!(restored.summary(0).plays, 1);
    assert_eq!(restored.queue.position, 60.);
    assert_eq!(restored.browse.next_report(25).unwrap()["seconds"], 25.);
    assert!(restored.browse.report_done(200, &json!({}), 26));
    restored.checkpoint(&dir).unwrap();
    assert!(!Library::load(&dir).unwrap().browse.reports_pending());
    assert_eq!(fs::read(dir.join("library.json")).unwrap(), original);
    restored.queue.select(1);
    restored.checkpoint(&dir).unwrap();
    assert!(Library::load(&dir).unwrap().browse.reports_pending());
    fs::write(dir.join("position.json"), br#"["a",37]"#).unwrap();
    let legacy = Library::load(&dir).unwrap();
    assert_eq!(legacy.queue.position, 37.);
    assert!(legacy.browse.reports_pending());
    fs::remove_dir_all(dir).unwrap();
}

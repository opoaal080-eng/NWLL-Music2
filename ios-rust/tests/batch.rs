use nightwell_ios::{
    api::{Job, Request, ORIGIN},
    batch::{hosted_url, text_export, Actions, Progress, Share, Step, Transfer},
    browse::{project, unfiltered, Order},
    library::{Library, Track},
    playback::Queue,
    ui::Page,
};
use serde_json::{json, Value};

fn ids(list: &str) -> Vec<String> {
    list.split_whitespace().map(str::to_string).collect()
}
fn tracks(list: &[String]) -> Vec<Track> {
    list.iter()
        .map(|id| Track {
            id: id.clone(),
            title: format!("Трек {id}"),
            artist: "Кино".into(),
            ..Default::default()
        })
        .collect()
}
fn snapshot(list: &[String], version: u64) -> Value {
    json!({"tracks":tracks(list),"playlist_order_version":version})
}
fn plan(wanted: &[String]) -> Library {
    let mut db = Library::default();
    db.session.browse.actions.transfer =
        Transfer::new(1, Page::Likes, Step::Read("p".into()), wanted);
    db
}
fn pending(db: &Library) -> Step {
    db.session
        .browse
        .actions
        .transfer
        .as_ref()
        .unwrap()
        .step
        .clone()
}
fn reply(db: &mut Library, status: isize, v: Value) -> Progress {
    db.transfer_reply(1, pending(db), status, v)
}
fn message(db: &Library) -> &str {
    &db.session.browse.actions.report.as_ref().unwrap().1
}

#[test]
fn select_across_searches_preserves_unfiltered_sort_and_other_selections() {
    let mut db = Library::default();
    db.likes = db.merge(tracks(&ids("c b a")));
    db.session.browse.premium_until = 10;
    db.browse.likes_order = Order::Title;
    let mut a = Actions {
        selected: Some(Default::default()),
        ..Default::default()
    };
    for query in ["c", "a", "b", "b"] {
        db.session.browse.query = Some(query.into());
        let shown = project(&db, &Page::Likes, &db.likes, true, 1);
        assert_eq!(shown, ids(query));
        a.toggle_visible(&shown);
    }
    assert!(a.all_visible(&ids("a c")));
    assert!(!a.all_visible(&ids("a b c")));
    let order = unfiltered(&db, &Page::Likes, &db.likes, true, 1);
    assert_eq!(a.chosen(&order), ids("a c"));
    a.toggle_visible(&ids("b c a a"));
    assert_eq!(a.chosen(&order), ids("a b c"));
    a.toggle_visible(&order);
    assert!(a.chosen(&order).is_empty());
}
#[test]
fn volume_and_order_of_each_batch_follow_server_insert_semantics() {
    let wanted: Vec<String> = (0..406).map(|i| i.to_string()).collect();
    let mut db = plan(&wanted);
    let mut actual = ids("13 last");
    assert_eq!(
        reply(&mut db, 200, snapshot(&actual, 2)),
        Progress::Continue
    );
    for size in [200, 200, 5] {
        let Step::Bulk(id, chunk) = pending(&db) else {
            panic!()
        };
        assert_eq!(id, "p");
        assert_eq!(chunk.len(), size);
        assert!(!chunk.contains(&"13".to_owned()));
        for track in chunk {
            actual.insert(0, track)
        }
        reply(&mut db, 200, json!({"ok":true}));
    }
    assert_eq!(pending(&db), Step::Verify("p".into()));
    assert_eq!(
        reply(&mut db, 200, snapshot(&actual, 2)),
        Progress::Finished
    );
    let mut expected = wanted;
    expected.remove(13);
    expected.extend(ids("13 last"));
    assert_eq!(db.contents["p"], expected);
    assert!(message(&db).contains("406 из 406"));
}
#[test]
fn legacy_adds_are_unique_and_local_tracks_never_leave_the_device() {
    let mut db = plan(&ids("new local_only a new b local_only"));
    reply(&mut db, 200, snapshot(&ids("a z"), 1));
    for name in ["new", "b"] {
        assert_eq!(pending(&db), Step::Single("p".into(), name.into()));
        reply(&mut db, 200, json!({"ok":true}));
    }
    reply(&mut db, 200, snapshot(&ids("a z new b"), 1));
    assert_eq!(db.contents["p"], ids("new b a z"));
    assert!(message(&db).contains("3 из 3"));
    assert!(message(&db).ends_with("пропущено 1"));
    assert_eq!(
        db.playlist_snapshot("p", tracks(&ids("a z b new")), 1),
        ids("new b a z")
    );
    assert!(Transfer::new(1, Page::Queue, Step::Create("X".into()), &ids("local_one")).is_none());
    assert!(Transfer::new(1, Page::List("p".into()), Step::Read("p".into()), &ids("a")).is_none());
}
#[test]
fn failure_stops_writes_and_checks_actual_membership() {
    for (status, v) in [
        (500, json!({})),
        (200, json!({"ok":false})),
        (200, Value::Null),
    ] {
        let mut db = plan(&ids("a b c"));
        reply(&mut db, 200, snapshot(&[], 0));
        reply(&mut db, status, v);
        assert_eq!(pending(&db), Step::Verify("p".into()));
        assert_eq!(
            reply(&mut db, 200, snapshot(&ids("a"), 0)),
            Progress::Finished
        );
        assert!(message(&db).contains("1 из 3"));
        assert_eq!(db.contents["p"], ids("a"));
    }
}
#[test]
fn stale_and_malformed_replies_do_not_change_any_playlist() {
    let mut db = plan(&ids("a"));
    db.contents.insert("p".into(), ids("old"));
    assert_eq!(
        db.transfer_reply(2, pending(&db), 200, snapshot(&[], 2)),
        Progress::Stale
    );
    assert_eq!(
        db.transfer_reply(1, Step::Verify("p".into()), 200, snapshot(&[], 2)),
        Progress::Stale
    );
    assert_eq!(
        reply(&mut db, 200, json!({"tracks":[{"id":"a"}]})),
        Progress::Finished
    );
    assert_eq!(db.contents["p"], ids("old"));
    assert!(db.session.browse.actions.transfer.is_none());
}
#[test]
fn no_new_tracks_means_no_posts_and_no_false_success_on_failed_verification() {
    let mut db = plan(&ids("a b"));
    reply(&mut db, 200, snapshot(&ids("b a"), 2));
    assert_eq!(pending(&db), Step::Verify("p".into()));
    reply(&mut db, 503, Value::Null);
    assert!(message(&db).contains("не подтвердил"));
    assert_eq!(db.contents["p"], ids("b a"));
}
#[test]
fn queue_save_uses_current_and_upcoming_and_keeps_playhead() {
    let mut db = Library::default();
    db.queue
        .start(&ids("history playing a local_one b"), 1, false);
    db.queue.position = 5.;
    db.session.browse.actions.transfer = Transfer::new(
        1,
        Page::Queue,
        Step::Create("Дорога".into()),
        db.queue.from_current(),
    );
    reply(&mut db, 201, json!({"id":"p","name":"Дорога"}));
    assert_eq!(db.lists[0].id, "p");
    reply(&mut db, 200, snapshot(&[], 2));
    assert_eq!(pending(&db), Step::Bulk("p".into(), ids("b a playing")));
    reply(&mut db, 200, json!({"ok":true}));
    reply(&mut db, 200, snapshot(&ids("playing a b"), 2));
    assert!(message(&db).starts_with("Очередь сохранена"));
    assert_eq!(db.queue.position, 5.);
    assert_eq!(db.queue.ids, ids("history playing a local_one b"));
}
#[test]
fn promotion_and_confirmation_do_not_mutate_history_or_a_changed_queue() {
    let mut q = Queue::default();
    q.start(&ids("a b c d"), 1, true);
    q.position = 32.;
    let before = q.from_current().to_owned();
    assert!(!q.promote(3, "other"));
    assert!(q.promote(3, "d"));
    assert_eq!(q.ids, ids("a b d c"));
    assert_eq!(q.next_index(0), Some(2));
    assert!(!q.clear_upcoming(&before));
    assert!(q.clear_upcoming(&ids("b d c")));
    assert_eq!(q.ids, ids("a b"));
    assert_eq!(q.position, 32.);
    assert!(q.manual.is_empty() && q.wave);
}
#[test]
fn endpoints_encode_ids_and_never_repeat_posts() {
    let bulk = Request::new(
        Job::Transfer(1, Step::Bulk("p/a".into(), ids("b a"))),
        Value::Null,
    );
    assert_eq!(bulk.path, format!("{ORIGIN}/api/playlists/p%2Fa/bulk-add"));
    assert_eq!(bulk.body, json!({"ids":["b","a"]}));
    assert!(!bulk.retry(503, 0));
    let single = Request::new(
        Job::Transfer(2, Step::Single("p".into(), "a/b".into())),
        Value::Null,
    );
    assert!(single.path.ends_with("/tracks/a%2Fb"));
    assert_eq!(single.method, "POST");
    let share = Share {
        serial: 3,
        page: Page::Likes,
        playlist: None,
        ids: ids("local_hidden"),
    };
    let req = Request::new(Job::ShareLink(share.serial), share.body());
    assert_eq!(req.path, format!("{ORIGIN}/api/shares"));
    assert_eq!(req.body, json!({"kind":"likes","playlist_id":""}));
    assert!(!req.retry(500, 0));
}
#[test]
fn hosted_links_must_be_https_and_same_origin() {
    assert_eq!(hosted_url("/s/123"), Some(format!("{ORIGIN}/s/123")));
    assert_eq!(
        hosted_url(&format!("{ORIGIN}/s/123")),
        Some(format!("{ORIGIN}/s/123"))
    );
    for path in [
        "",
        "/",
        "//elsewhere/s",
        "https://music.nightwell.fun.other/s",
        "https://music.nightwell.fun@other/s",
        "http://music.nightwell.fun/s",
        "/s/hello\nx",
        "/\\evil",
        "javascript:bad",
    ] {
        assert!(hosted_url(path).is_none());
    }
}
#[test]
fn text_fallback_uses_at_most_three_hundred_titles() {
    let mut db = Library::default();
    let list = db.merge(tracks(
        &(1..=303).map(|n| n.to_string()).collect::<Vec<_>>(),
    ));
    let text = text_export(&db, None, &list).unwrap();
    assert!(text.contains("300. Кино — Трек 300"));
    assert!(!text.contains("Трек 301"));
    assert!(text.ends_with("И ещё 3 трека"));
    assert!(text_export(&db, None, &[]).is_none())
}

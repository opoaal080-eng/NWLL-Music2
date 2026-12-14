use nightwell_ios::{
    api::{Job, Request, ORIGIN},
    browse::{copy_name, project, suggestions, CopyPlan, LibraryTab, Order},
    library::{Library, Playlist, Track},
    ui::Page,
    wave::{seed_artists, similar},
};
use serde_json::json;
fn library() -> Library {
    let mut db = Library::default();
    db.catalog = db.merge(
        [
            ("1", "Луна — Рассвет.mp3", "Луна", "Свет"),
            ("2", "Берег", "Луна", "Земля"),
            ("3", "Апрель", "Кино", "Земля"),
            ("4", "Окно", "Алёна", "Свет"),
            ("5", "Ночь", "Кино", "Тени"),
        ]
        .into_iter()
        .map(|(id, title, artist, album)| Track {
            id: id.into(),
            title: title.into(),
            artist: artist.into(),
            album: Some(album.into()),
            ..Default::default()
        })
        .collect(),
    );
    db.likes = db.catalog.clone();
    db.downloads = vec!["4".into(), "1".into()];
    db
}
fn list(id: &str, name: &str) -> Playlist {
    Playlist {
        id: id.into(),
        name: name.into(),
    }
}
#[test]
fn filters_match_album_and_artist_and_start_the_exact_visible_queue() {
    let mut db = library();
    let page = Page::List("a".into());
    db.browse.playlist_order = Order::Title;
    db.session.browse.query = Some("ЗЕМЛЯ".into());
    let visible = project(&db, &page, &db.catalog, true, 0);
    assert_eq!(visible, ["3", "2"]);
    db.queue.start(&visible, 1, false);
    assert_eq!(db.queue.current(), Some("2"));
    assert_eq!(db.queue.ids, visible);
    assert_eq!(db.catalog, ["1", "2", "3", "4", "5"]);
    db.session.browse.query = Some("Алена свет".into());
    assert_eq!(project(&db, &page, &db.catalog, false, 0), ["4"]);
    assert_eq!(
        project(&db, &Page::Library, &db.catalog, true, 0),
        db.catalog
    );
    db.session.browse.query = None;
    assert_eq!(project(&db, &page, &db.catalog, false, 0), ["4", "1"]);
}
#[test]
fn favorite_sort_observes_personal_and_family_expiration() {
    let mut db = library();
    db.browse.likes_order = Order::Artist;
    assert_eq!(project(&db, &Page::Likes, &db.likes, true, 20), db.likes);
    db.session.browse.family_until = 25;
    assert_eq!(project(&db, &Page::Likes, &db.likes, true, 20)[0], "4");
    assert_eq!(project(&db, &Page::Likes, &db.likes, true, 25), db.likes);
    db.session.browse.premium_until = 50;
    assert_eq!(project(&db, &Page::Likes, &db.likes, true, 26)[0], "4");
}
#[test]
fn history_counts_one_session_once_and_excludes_future_and_old_entries() {
    let mut db = library();
    let now = 40 * 86400;
    let p = &mut db.browse;
    p.listen("4", "z", 3, 300.);
    p.listen("3", "a", now - 8 * 86400, 120.);
    p.listen("1", "b", now - 120, 45.);
    p.listen("1", "b", now - 100, 47.);
    p.listen("2", "c", now - 60, 26.);
    p.listen("2", "d", now, 24.);
    p.listen("4", "e", now + 1, 900.);
    p.listen("5", "f", now, f64::NAN);
    assert_eq!(p.ranked(7, now), ["2", "1"]);
    assert_eq!(p.ranked(30, now), ["3", "2", "1"]);
    db.session.browse.days = 7;
    assert_eq!(project(&db, &Page::History, &[], false, now), ["1"]);
    let restored: Library = serde_json::from_slice(&serde_json::to_vec(&db).unwrap()).unwrap();
    assert_eq!(restored.browse.ranked(30, now), ["3", "2", "1"]);
    assert_eq!(restored.session.browse.days, 0);
}
#[test]
fn playlist_pins_stay_ahead_of_both_sort_orders() {
    let mut db = library();
    db.lists = vec![
        list("a", "Я"),
        list("b", "Б"),
        list("c", "А"),
        list("d", "В"),
    ];
    let ids = |db: &Library| {
        db.browse
            .playlists(&db.lists)
            .iter()
            .map(|p| p.id.clone())
            .collect::<Vec<_>>()
    };
    db.browse.toggle_pin("b".into());
    db.browse.toggle_pin("d".into());
    assert_eq!(ids(&db), ["d", "b", "a", "c"]);
    db.browse.alphabetical = true;
    assert_eq!(ids(&db), ["d", "b", "c", "a"]);
    db.browse.toggle_pin("d".into());
    assert_eq!(ids(&db), ["b", "c", "d", "a"]);
}
#[test]
fn playlist_copy_handles_legacy_and_prepend_servers_and_detects_partial_writes() {
    let mut plan = CopyPlan {
        source: "a".into(),
        dest: "b".into(),
        ..Default::default()
    };
    let ids = vec!["one".into(), "two".into()];
    plan.prepare(ids.clone(), 1);
    assert_eq!(plan.remaining.front().unwrap(), "one");
    plan.prepare(ids.clone(), 2);
    assert_eq!(plan.remaining.front().unwrap(), "two");
    assert!(!plan.verified(&ids[0..1]));
    assert!(!plan.verified(&["one".into(), "one".into()]));
    assert!(plan.verified(&ids));
    plan.dest = plan.source.clone();
    assert!(!plan.verified(&ids));
    assert_eq!(
        copy_name("Клуб", &[list("b", "клуб (копия)")]),
        "Клуб (копия 2)"
    );
    assert!(copy_name(&"я".repeat(200), &[]).chars().count() <= 80);
}
#[test]
fn playlist_endpoints_escape_components_and_never_repeat_writes() {
    for (job, method, path) in [
        (
            Job::CopySource("a/b".into()),
            "GET",
            "playlists/a%2Fb/tracks",
        ),
        (Job::CopyCreate, "POST", "playlists"),
        (
            Job::CopyAdd("b".into(), "x?y".into()),
            "POST",
            "playlists/b/tracks/x%3Fy",
        ),
        (Job::CopyVerify("b".into()), "GET", "playlists/b/tracks"),
        (Job::Rename("a/b".into()), "PATCH", "playlists/a%2Fb"),
        (Job::DeleteList("a/b".into()), "DELETE", "playlists/a%2Fb"),
    ] {
        let r = Request::new(job, json!({}));
        assert_eq!(r.method, method);
        assert_eq!(r.path, format!("{ORIGIN}/api/{path}"));
        assert_eq!(r.retry(503, 0), method == "GET")
    }
}
#[test]
fn rhythm_respects_hidden_artists_and_track_preference() {
    let mut db = library();
    let seeds = &db.catalog[0..1];
    assert_eq!(seed_artists(&db, &db.catalog), ["Луна", "Кино", "Алёна"]);
    assert_eq!(similar(&db, seeds, db.catalog.iter()), ["2", "4"]);
    db.profile.hidden.insert("2".into());
    assert_eq!(similar(&db, seeds, db.catalog.iter()), ["4"]);
    db.profile.hidden_artists.insert("алена".into());
    assert!(similar(&db, seeds, db.catalog.iter()).is_empty());
}
#[test]
fn search_hints_are_deduplicated_and_history_has_no_pending_session_data() {
    let mut db = library();
    let (hints, people) = suggestions(&db, &db.catalog, "Лу");
    assert_eq!(people, ["Луна"]);
    assert_eq!(hints, ["Луна — Рассвет", "Луна"]);
    assert!(suggestions(&db, &db.catalog, "л").0.is_empty());
    db.browse.remember("Кино");
    db.browse.remember("Луна");
    db.browse.remember(" кино ");
    db.session.browse.shown = db.catalog.clone();
    db.session.browse.query = Some("secret".into());
    let restored: Library = serde_json::from_slice(&serde_json::to_vec(&db).unwrap()).unwrap();
    assert_eq!(restored.browse.recent, ["кино", "Луна"]);
    assert!(restored.session.browse.shown.is_empty());
    assert_eq!(restored.session.browse.query, None);
}

#[test]
fn suspended_playlist_keeps_its_filter_scroll_and_back_path_only_in_memory() {
    let mut db = library();
    db.lists.push(list("a", "Мой плейлист"));
    let parents = vec![(Page::Library, 0), (Page::Lists, 0)];
    let page = Page::List("a".into());
    let positions = [((Page::Library, 0), 85.), ((page.clone(), 0), 1642.5)].into();
    db.session.browse.library_tab =
        LibraryTab::capture(&page, 0, &parents, &positions, Some("Луна".into()), &[]);
    let cold: Library = serde_json::from_slice(&serde_json::to_vec(&db).unwrap()).unwrap();
    assert!(cold.session.browse.library_tab.is_none());
    let mut tab = db.session.browse.library_tab.take().unwrap();
    assert_eq!(tab.destination(&db), (page.clone(), 0));
    assert_eq!(tab.query.as_deref(), Some("Луна"));
    assert_eq!(tab.positions[&(page, 0)], 1642.5);
    assert_eq!(tab.stack, parents);
    assert_eq!(tab.positions[&(Page::Library, 0)], 85.);
}

#[test]
fn search_and_sheets_do_not_replace_the_library_artist() {
    let artist = Page::Artist("Луна".into());
    let mut stack = vec![(Page::Library, 0), (Page::Artists, 0), (artist.clone(), 0)];
    let mut tab = LibraryTab::capture(
        &Page::Services,
        0,
        &stack,
        &Default::default(),
        None,
        &["1".into()],
    )
    .unwrap();
    stack[0].0 = Page::Search;
    assert!(LibraryTab::capture(
        &artist,
        0,
        &stack[..1],
        &Default::default(),
        None,
        &["2".into()]
    )
    .is_none());
    assert_eq!(tab.destination(&library()), (artist, 0));
    assert_eq!(tab.artist_tracks, ["1"]);
    assert_eq!(tab.stack.last(), Some(&(Page::Artists, 0)));
}

#[test]
fn missing_playlist_returns_to_its_parent_without_the_old_filter() {
    let mut tab = LibraryTab::capture(
        &Page::List("deleted".into()),
        0,
        &[(Page::Library, 0), (Page::Lists, 0)],
        &Default::default(),
        Some("Луна".into()),
        &[],
    )
    .unwrap();
    assert_eq!(tab.destination(&library()), (Page::Lists, 0));
    assert_eq!(tab.stack, [(Page::Library, 0)]);
    assert!(tab.query.is_none());
}

use nightwell_ios::{
    library::{Library, Track},
    ui::*,
};
use std::collections::HashSet;
fn build(page: Page, w: f64, h: f64, top: f64, bottom: f64) -> Scene {
    build_styled(page, w, h, top, bottom, Theme::Standard, true)
}
fn build_styled(
    page: Page,
    w: f64,
    h: f64,
    top: f64,
    bottom: f64,
    theme: Theme,
    liked: bool,
) -> Scene {
    let mut db = Library {
        theme,
        ..Default::default()
    };
    if matches!(page, Page::Support | Page::Compose | Page::Ticket(_)) {
        let s = &mut db.session.support;
        s.authorized = true;
        s.tickets = serde_json::from_value(
            serde_json::json!([{"id":"t","subject":"Помощь","status":"new"}]),
        )
        .unwrap();
        if let Page::Ticket(id) = &page {
            s.selected = Some(
                serde_json::from_value(serde_json::json!({
                    "id":id,"subject":"Помощь","status":if id=="closed" {"closed"} else {"new"},
                    "messages":[{"author_role":"admin","body":"Ответ поддержки".repeat(90)}],
                    "attachments":[{"id":"f","name":"file.jpg","size":333}]
                }))
                .unwrap(),
            );
        }
    }
    if matches!(page, Page::Devices | Page::ConfirmAccess(_)) {
        let a = &mut db.session.access;
        let g = a.refresh().unwrap();
        a.read_devices(g,200,serde_json::json!({"count":2,"limit":5,"devices":[
            {"id":"phone","name":"iPhone","platform":"ios","current":true,"blocked":false},
            {"id":"computer","name":"Компьютер","platform":"windows","current":false,"blocked":true}]}),"phone");
        a.read_family(
            g,
            200,
            serde_json::json!({"family":{"role":"owner","available_invites":1,
            "members":[{"account_id":"a","role":"owner"},{"account_id":"b","role":"member"}],
            "pending_invites":[{"id":"pending","expires_at":1900000000}]},
            "access":{"premium":true,"source":"paid","billing_owner":true}}),
            "a",
        );
    }
    let ids = db.merge(
        (0..45)
            .map(|i| Track {
                id: i.to_string(),
                artist: "Агата Кристи".into(),
                title: if i == 0 {
                    "Агата Кристи — Как на войне.mp3".into()
                } else if page == Page::Home {
                    format!("Очень длинное название песни {i}")
                } else {
                    "Очень длинное название песни".into()
                },
                ..Default::default()
            })
            .collect(),
    );
    db.queue.start(&ids, 0, false);
    if matches!(page, Page::SaveQueue | Page::ClearQueue) {
        db.session.browse.actions.queue_snapshot = ids.clone();
    }
    if matches!(&page,Page::List(id) if id=="selection") {
        db.session.browse.actions.selected = Some(["0".into(), "9".into()].into_iter().collect());
        db.settings.cards = true;
    }
    db.session.replacement.original = "0".into();
    db.session.replacement.results = vec![(100, "1".into()), (90, "2".into())];
    if matches!(&page,Page::Replacement(id) if id=="3") {
        db.session.replacement.original = "3".into();
        db.session.replacement.selected =
            Some(("1".into(), nightwell_ios::replacement::Target::Likes));
    }
    db.session.editor = nightwell_ios::personal::Editor::new(
        120.,
        nightwell_ios::dsp::SoundProfile {
            enabled: true,
            acoustic_mix: Some(45.),
            ..Default::default()
        },
    );
    db.clips
        .insert("0".into(), vec![db.session.editor.clip().unwrap()]);
    db.moments.insert("0".into(), vec![42]);
    db.lyrics.insert(
        "0".into(),
        serde_json::from_str(
            r#"{"lines":[{"time":1,"text":"Первая строка"},{"time":3.2,"text":"Вторая строка"}]}"#,
        )
        .unwrap(),
    );
    if liked {
        db.likes = ids.clone();
    }
    db.downloads = ids.clone();
    db.session.identity.selected = 5;
    db.session.identity.clock.now = 1234;
    db.browse.listen("0", "test", 1200, 100.);
    if page == Page::Downloads {
        db.session.imports.total = 5;
        db.session.imports.added = 2;
        db.mark_damaged("local_missing");
        db.mark_damaged("remote_missing");
    }
    db.lists.push(nightwell_ios::library::Playlist {
        id: "0".into(),
        name: "Тестовый плейлист с длинным именем".into(),
    });
    db.contents.insert("0".into(), ids.clone());
    db.browse.toggle_pin("0".into());
    if page.collection() && page != Page::Likes {
        db.session.browse.query = Some("Агата".into())
    }
    db.browse.remember("Летний плейлист");
    db.artists.names = vec![
        "Сохранённый артист".into(),
        "Второй".into(),
        "Третий".into(),
    ];
    db.daily
        .playlists
        .push(nightwell_ios::collections::Selection {
            id: "d".into(),
            name: "Подборка".into(),
            ids: ids.clone(),
            saved: false,
            saved_playlist_id: None,
        });
    scene(
        &Model {
            playback: &Default::default(),
            db: &db,
            page: &page,
            ids: &ids,
            offset: 0,
            playing: true,
            query: if page == Page::Search { "Ага" } else { "" },
            email: "name@example.com",
            signed_in: true,
            connected: true,
            challenge: false,
            busy: false,
            minutes: None,
            wave_loading: false,
            downloading: &HashSet::new(),
            notice: "",
        },
        w,
        h,
        top,
        bottom,
    )
}
fn controls(item: &Item) -> bool {
    matches!(
        item,
        Item::Adjust(_)
            | Item::Tap(..)
            | Item::Route
            | Item::Parameter(_)
            | Item::Timeline
            | Item::Input(..)
            | Item::TextArea(..)
    )
}
fn intersects(a: Frame, b: Frame) -> bool {
    a[0] + a[2] > b[0] + 0.01
        && b[0] + b[2] > a[0] + 0.01
        && a[1] + a[3] > b[1] + 0.01
        && b[1] + b[3] > a[1] + 0.01
}
#[test]
fn screens_fit_and_controls_are_distinct() {
    for page in [
        Page::Home,
        Page::Full,
        Page::Karaoke,
        Page::Swipes,
        Page::RepeatCount("0".into()),
        Page::Catalog,
        Page::Library,
        Page::Search,
        Page::Wave,
        Page::Downloads,
        Page::Lyrics("0".into()),
        Page::Account,
        Page::Services,
        Page::Widgets,
        Page::Subscription,
        Page::RevokeWidgets,
        Page::Features,
        Page::Together,
        Page::TransferList,
        Page::Equalizer,
        Page::Queue,
        Page::SaveQueue,
        Page::ClearQueue,
        Page::List("selection".into()),
        Page::Track("0".into()),
        Page::List("0".into()),
        Page::Menu,
        Page::Customize,
        Page::About,
        Page::Playback,
        Page::Daily,
        Page::Smart,
        Page::Rule("1".into()),
        Page::Selection("d".into()),
        Page::Identity,
        Page::Stories(0),
        Page::Stories(2),
        Page::Stories(3),
        Page::StoryPicker,
        Page::RemoveImport("local_0".into()),
        Page::Devices,
        Page::Support,
        Page::Compose,
        Page::Ticket("t".into()),
        Page::Ticket("closed".into()),
        Page::ConfirmAccess(nightwell_ios::access::Change::Unlink("computer".into())),
        Page::ConfirmAccess(nightwell_ios::access::Change::Dissolve),
        Page::Replacement("0".into()),
        Page::Replacement("3".into()),
        Page::Moments("0".into()),
        Page::Timer,
        Page::Sound("0".into()),
        Page::Artists,
        Page::Themes,
        Page::History,
        Page::Likes,
        Page::Lists,
        Page::Editor(None, false),
        Page::Editor(Some("0".into()), false),
        Page::Editor(Some("0".into()), true),
        Page::Add("0".into()),
        Page::Artist("A".into()),
    ] {
        for (w, h, top, bottom) in [
            (320., 568., 24., 10.),
            (375., 667., 24., 10.),
            (393., 852., 63., 34.),
            (430., 932., 63., 34.),
            (852., 393., 4., 21.),
            (667., 375., 4., 10.),
            (568., 320., 4., 10.),
            (375., 812., 48., 34.),
            (390., 844., 51., 34.),
            (1024., 1366., 28., 21.),
        ] {
            let screen = build(page.clone(), w, h, top, bottom);
            let shade = dock_layer(&screen);
            let player = screen.fixed.iter().find(|(_, i)| matches!(i, Item::Ring));
            assert_eq!(shade.is_some(), player.is_some(), "{page:?}");
            if let Some((frame, blend)) = shade {
                let capsule = screen
                    .fixed
                    .iter()
                    .find(|(_, i)| matches!(i, Item::Tap(Action::Go(Page::Full), _)))
                    .unwrap()
                    .0;
                assert_dock_bounds(&page, frame, blend, capsule, w, h);
            }
            if page.is_player() {
                assert_eq!(screen.height, screen.viewport[3]);
                assert!(!screen.fixed.iter().any(|(_, i)| matches!(i, Item::Ring)));
            }
            for (nodes, width, height) in [
                (&screen.content, screen.viewport[2], screen.height),
                (&screen.fixed, w, h),
            ] {
                for (i, (f, item)) in nodes.iter().enumerate() {
                    assert!(
                        f.iter().all(|n| n.is_finite() && *n >= 0.)
                            && f[0] + f[2] <= width + 0.01
                            && f[1] + f[3] <= height + 0.01,
                        "{page:?} {w} {f:?} {item:?} outside {width}x{height}"
                    );
                    if controls(item) {
                        for (g, other) in &nodes[..i] {
                            assert!(
                                !controls(other) || !intersects(*f, *g),
                                "{page:?} {w} {f:?} {item:?} overlaps {g:?} {other:?}"
                            )
                        }
                    }
                }
            }
            let mut exposed = screen.viewport;
            if let Some((glass, _)) = screen
                .fixed
                .iter()
                .find(|(_, i)| matches!(i, Item::MiniPlayerOutline))
            {
                if page.collection()
                    || matches!(
                        page,
                        Page::Library | Page::Search | Page::Catalog | Page::Lists
                    )
                {
                    assert_eq!(exposed[1] + exposed[3], glass[1] + glass[3]);
                    exposed[3] -= glass[3];
                } else {
                    assert_eq!(exposed[1] + exposed[3], glass[1]);
                }
            }
            for (f, item) in &screen.fixed {
                assert!(
                    !controls(item) || !intersects(*f, exposed),
                    "{page:?} {w} {item:?} overlaps content"
                )
            }
        }
    }
}
#[test]
fn track_row_is_two_lines_with_art_and_separate_menu() {
    let s = build(Page::Catalog, 393., 852., 63., 34.);
    let labels: Vec<_> = s
        .content
        .iter()
        .filter_map(|(f, n)| {
            if let Item::Text(s, ..) = n {
                Some((f, s))
            } else {
                None
            }
        })
        .collect();
    let title = labels
        .iter()
        .find(|(_, s)| s.as_str() == "Как на войне")
        .unwrap();
    let artist = labels
        .iter()
        .find(|(_, s)| s.as_str() == "Агата Кристи")
        .unwrap();
    assert_eq!(title.0[0], artist.0[0]);
    assert!(artist.0[1] > title.0[1]);
    assert!(s
        .content
        .iter()
        .any(|(f, i)| matches!(i,Item::Cover(id,_) if id=="0") && f[2] == 46.));
    assert!(s
        .content
        .iter()
        .any(|(_, i)| matches!(i,Item::Tap(Action::Go(Page::Track(id)),_) if id=="0")));
    assert!(s
        .fixed
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::Go(Page::Full), _))));
}
#[test]
fn player_actions_are_reachable() {
    let s = build(Page::Full, 393., 852., 63., 34.);
    assert!(s
        .content
        .iter()
        .any(|(f, i)| matches!(i, Item::Cover(..)) && f[2] > 300.));
    assert!(s.content.iter().any(|(_, i)| matches!(i, Item::Timeline)));
    assert!(s
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::Go(Page::Queue), _))));
    assert!(s
        .fixed
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::Back, _))));
}
#[test]
fn covers_use_api_or_public_https_only() {
    assert_eq!(
        cover_url("/api/covers/8").unwrap(),
        "https://music.nightwell.fun/api/covers/8"
    );
    assert!(cover_url("https://i1.sndcdn.com/art.jpg").is_some());
    for raw in [
        "http://i1.sndcdn.com/test",
        "https://i1.sndcdn.com@evil.example/a",
        "https://evilsndcdn.com/pic",
        "//example.com/test",
        "file:///tmp/x",
        "https://music.nightwell.fun.evil.test/api/",
    ] {
        assert!(cover_url(raw).is_none())
    }
}
#[test]
fn login_and_code_have_no_playback_controls() {
    let db = Library::default();
    for challenge in [false, true] {
        let m = Model {
            playback: &Default::default(),
            db: &db,
            page: &Page::Account,
            ids: &[],
            offset: 0,
            playing: false,
            query: "",
            email: "",
            signed_in: false,
            connected: false,
            challenge,
            busy: false,
            minutes: None,
            wave_loading: false,
            downloading: &HashSet::new(),
            notice: "",
        };
        let view = scene(&m, 375., 667., 24., 10.);
        assert!(view.fixed.is_empty());
        assert_eq!(
            view.content
                .iter()
                .filter(|(_, i)| matches!(i, Item::Input(..)))
                .count(),
            if challenge { 1 } else { 2 }
        );
        assert!(view
            .content
            .iter()
            .any(|(_, i)| matches!(i, Item::Tap(Action::Login(false) | Action::Code(false), _))));
    }
}
#[test]
fn upgrade_preserves_library_with_default_theme() {
    let db: Library =
        serde_json::from_str(r#"{"likes":["x"],"queue":{"ids":["x"],"position":32.25}}"#).unwrap();
    assert_eq!(db.queue.current(), Some("x"));
    assert_eq!(db.theme, Theme::Standard);
    assert!(db.history.is_empty());
}

#[test]
fn karaoke_keeps_transport_and_changes_only_artwork_and_quick_actions() {
    for (width, height, top, bottom) in [
        (320., 568., 24., 10.),
        (393., 852., 63., 34.),
        (852., 393., 4., 21.),
    ] {
        let p = build(Page::Full, width, height, top, bottom);
        let k = build(Page::Karaoke, width, height, top, bottom);
        let transport = |s: &Scene| {
            s.content
                .iter()
                .filter_map(|(f, item)| {
                    matches!(
                        item,
                        Item::Timeline
                            | Item::Tap(
                                Action::Like(_)
                                    | Action::Hide(_)
                                    | Action::Next
                                    | Action::Prev
                                    | Action::OpenArtist(_)
                                    | Action::Repeat
                                    | Action::Shuffle,
                                _
                            )
                    )
                    .then_some(*f)
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(transport(&p), transport(&k));
        assert_eq!(transport(&k).len(), 8);
        assert!(k
            .content
            .iter()
            .any(|(_, i)| matches!(i, Item::LyricLine(0))));
        assert!(!k.content.iter().any(|(_, i)| matches!(i, Item::Cover(..))));
        assert!(k
            .content
            .iter()
            .any(|(_, i)| matches!(i, Item::Tap(Action::Go(Page::Lyrics(_)), _))));
        assert!(k
            .content
            .iter()
            .any(|(_, i)| matches!(i, Item::Tap(Action::ToggleLyrics, _))));
    }
}
#[test]
fn overview_uses_daily_and_saved_artists_only() {
    let library = build(Page::Library, 393., 852., 63., 34.);
    assert!(library
        .content
        .iter()
        .any(|(_, i)| matches!(i,Item::Tap(Action::Go(Page::Daily),s) if s=="Подборки дня")));
    assert!(!library
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::Go(Page::Catalog), _))));
    let artists = build(Page::Artists, 393., 852., 63., 34.);
    let names: Vec<_> = artists
        .content
        .iter()
        .filter_map(|(_, i)| match i {
            Item::Tap(Action::OpenArtist(name), _) => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(names, ["Сохранённый артист", "Второй", "Третий"]);
    let daily = build(Page::Daily, 393., 852., 63., 34.);
    assert!(daily
        .content
        .iter()
        .any(|(_, i)| matches!(i,Item::Tap(Action::Go(Page::Selection(id)),_) if id=="d")));
    assert!(daily
        .content
        .iter()
        .any(|(_, i)| matches!(i,Item::Tap(Action::SaveSelection(id),_) if id=="d")));
}
#[test]
fn fullscreen_profile_and_settings_have_no_dock() {
    let settings = build(Page::Menu, 393., 852., 63., 34.);
    let pages: Vec<_> = settings
        .content
        .iter()
        .filter_map(|(_, i)| match i {
            Item::Tap(Action::Go(p), _) => Some(p.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        pages,
        [Page::Themes, Page::Customize, Page::Playback, Page::Updates, Page::About]
    );
    let profile = build(Page::Account, 393., 852., 63., 34.);
    assert!(profile
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Avatar)));
    assert!(profile
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::SaveNickname, _))));
    for page in [settings, profile] {
        assert!(!page
            .fixed
            .iter()
            .any(|(_, i)| matches!(i, Item::Ring | Item::Tap(Action::Go(Page::Full), _))));
    }
}

#[test]
fn personalization_has_all_sliders_and_both_kinds_of_saved_positions() {
    use nightwell_ios::personal::Parameter::*;
    let sound = build(Page::Sound("0".into()), 390., 844., 47., 34.);
    let params = |scene: &Scene| {
        scene
            .content
            .iter()
            .filter_map(|(_, node)| match node {
                Item::Parameter(p) => Some(*p),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        params(&sound),
        [
            Speed,
            Pitch,
            Volume,
            Depth,
            Band(0),
            Band(1),
            Band(2),
            Band(3),
            Band(4)
        ]
    );
    assert!(sound
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::SaveSound, _))));
    let moments = build(Page::Moments("0".into()), 390., 844., 47., 34.);
    assert_eq!(params(&moments), [Start, End]);
    assert!(moments
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::StartClip(0), _))));
    assert!(moments
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::PlayMoment(_, 42), _))));
    assert!(moments
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::LoopClip, _))));
}

#[test]
fn artwork_never_toggles_playback_and_transport_still_does() {
    for (w, h) in [(320., 568.), (393., 852.), (852., 393.), (768., 1024.)] {
        let s = build(Page::Full, w, h, 24., 16.);
        let art = s
            .content
            .iter()
            .find(|(_, i)| matches!(i, Item::Cover(..)))
            .unwrap()
            .0;
        let toggles: Vec<_> = s
            .content
            .iter()
            .filter(|(_, i)| matches!(i, Item::Tap(Action::Toggle, _)))
            .collect();
        assert_eq!(toggles.len(), 1);
        assert!(!intersects(art, toggles[0].0));
        assert!(s
            .content
            .iter()
            .all(|(f, i)| !matches!(i, Item::Tap(..)) || !intersects(art, *f)));
    }
}

#[test]
fn mini_swipe_never_slices_artwork_or_reaches_the_controls() {
    for (width, height, side) in [(182., 68., 42.), (250., 68., 42.), (416., 54., 34.)] {
        let resting = mini_page(width, height, 0., false);
        assert_eq!(resting.artwork, [14., (height - side) / 2., side, side]);
        assert_eq!(resting.opacity, 1.);
        assert_eq!(resting.text_x, 0.);
        for direction in [-1., 1.] {
            for step in (0..=100).chain((0..100).rev()) {
                let t = step as f64 / 100.;
                let outgoing = mini_page(width, height, -direction * t, false);
                let incoming = mini_page(width, height, direction * (1. - t), false);
                assert!((incoming.opacity + outgoing.opacity - 1.).abs() < 1e-10);
                for page in [&outgoing, &incoming] {
                    let [x, y, w, h] = page.artwork;
                    assert_eq!([w, h], [side, side]);
                    assert!(x >= 0. && y >= 0. && y + h <= height);
                    assert!(x + w < page.text_window[0]);
                    assert_eq!(page.text_window, resting.text_window);
                    assert!(page.text_window[0] + page.text_window[2] <= width);
                }
                let gap = (incoming.text_x - outgoing.text_x).abs() - resting.text_window[2];
                assert!((gap - 8.).abs() < 1e-10);
                let reduced = mini_page(width, height, -direction * t, true);
                assert_eq!(reduced.artwork, resting.artwork);
                assert_eq!(reduced.text_x, 0.);
                assert_eq!(reduced.opacity, outgoing.opacity);
            }
            assert_eq!(mini_page(width, height, direction, false).opacity, 0.);
        }
    }
}

#[test]
fn artwork_pages_snap_after_the_gap_and_cancel_partial_swipes() {
    let mut q = nightwell_ios::playback::Queue::default();
    q.start(&["a".into(), "b".into(), "c".into()], 1, false);
    let pages = q.swipe_pages(0);
    for width in [165., 273.75, 338., 510.] {
        let stride = page_stride(width, false);
        assert_eq!(stride - width, 12.);
        assert_eq!(page_stride(width, true), width);
        let target = |x| q.swipe_target(&pages, "b", 1, stride, x);
        assert_eq!(target(0.), Some(0));
        assert_eq!(target(stride), None);
        assert_eq!(target(stride * 1.5), None);
        assert_eq!(target(width * 2.), None);
        assert_eq!(target(stride * 2.), Some(2));
    }
}

#[test]
fn replacement_keeps_audition_separate_from_confirmation() {
    let s = build(Page::Replacement("0".into()), 375., 812., 44., 34.);
    assert!(s
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::Audition(_), _))));
    assert!(s
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::ReplacementMenu(_), _))));
    assert!(!s
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::ConfirmRecording, _))));
    let c = build(Page::Replacement("3".into()), 375., 812., 44., 34.);
    assert!(c
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::CancelRecording, _))));
    assert!(c
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::ConfirmRecording, _))));
}

#[test]
fn picking_songs_disables_row_playback_and_card_layout() {
    let s = build(Page::List("selection".into()), 320., 568., 24., 10.);
    assert_eq!(
        s.content
            .iter()
            .filter(|(_, n)| matches!(n, Item::Tap(Action::ToggleTrack(_), _)))
            .count(),
        45
    );
    assert!(s
        .content
        .iter()
        .any(|(_, n)| matches!(n, Item::Tap(Action::SelectedMenu, _))));
    assert!(s
        .content
        .iter()
        .any(|(_, n)| matches!(n, Item::Tap(Action::ToggleVisible, _))));
    assert!(!s
        .content
        .iter()
        .any(|(_, n)| matches!(n, Item::Tap(Action::Go(Page::Track(_)) | Action::Toggle, _))));
}
#[test]
fn queue_edit_and_clear_are_separate_from_playback() {
    let q = build(Page::Queue, 393., 852., 63., 34.);
    assert!(q
        .fixed
        .iter()
        .any(|(_, n)| matches!(n, Item::Tap(Action::QueueMenu, _))));
    assert!(!q.content.iter().any(|(_, n)| matches!(
        n,
        Item::Tap(Action::Remove(..) | Action::ConfirmQueueClear, _)
    )));
    assert!(q
        .content
        .iter()
        .any(|(_, n)| matches!(n,Item::Tap(Action::MoveNext(2,id),_) if id=="2")));
    let c = build(Page::ClearQueue, 320., 568., 24., 10.);
    assert!(c
        .content
        .iter()
        .any(|(_, n)| matches!(n, Item::Tap(Action::ConfirmQueueClear, _))));
    let s = build(Page::SaveQueue, 320., 568., 24., 10.);
    assert!(s
        .content
        .iter()
        .any(|(_, n)| matches!(n, Item::Tap(Action::ConfirmQueueSave, _))));
    assert!(s.content.iter().any(|(_, n)| matches!(n, Item::Input(..))));
}

#[test]
fn access_changes_require_separate_confirmation_and_never_target_current_device() {
    use nightwell_ios::access::Change::*;
    let list = build(Page::Devices, 320., 568., 24., 10.);
    assert!(list
        .fixed
        .iter()
        .any(|(_, item)| matches!(item, Item::Tap(Action::RefreshAccess, _))));
    assert!(!list.content.iter().any(|(_,item)|matches!(item,Item::Tap(Action::AccessChange(task),_) if task.confirmation().is_some())));
    assert!(!list.content.iter().any(|(_,item)|matches!(item,Item::Tap(Action::Go(Page::ConfirmAccess(Unlink(id))),_) if id=="phone")));
    for choice in [
        Unlink("computer".into()),
        Remove("b".into()),
        Revoke("pending".into()),
        Dissolve,
    ] {
        assert!(list.content.iter().any(|(_,item)|matches!(item,Item::Tap(Action::Go(Page::ConfirmAccess(task)),_) if task==&choice)));
        let prompt = build(Page::ConfirmAccess(choice.clone()), 320., 568., 24., 10.);
        assert!(prompt.content.iter().any(
            |(_, item)| matches!(item,Item::Tap(Action::AccessChange(task),_) if task==&choice)
        ));
        assert!(prompt
            .content
            .iter()
            .any(|(_, item)| matches!(item, Item::Tap(Action::Back, _))));
    }
}

#[test]
fn closed_ticket_still_shows_messages_and_downloads_but_no_composer() {
    use nightwell_ios::support::Command;
    for id in ["t", "closed"] {
        let screen = build(Page::Ticket(id.into()), 320., 568., 24., 10.);
        let has = |f: fn(&Item) -> bool| screen.content.iter().any(|(_, item)| f(item));
        assert!(has(|i| matches!(i, Item::TextArea(_, false))));
        assert!(has(|i| matches!(
            i,
            Item::Tap(Action::Help(Command::Download(..)), _)
        )));
        assert_eq!(id == "t", has(|i| matches!(i, Item::TextArea(_, true))));
        assert_eq!(
            id == "t",
            has(|i| matches!(i, Item::Tap(Action::Help(Command::Reply(_)), _)))
        );
        assert_eq!(
            id == "t",
            has(|i| matches!(i, Item::Tap(Action::Help(Command::AttachMenu(_)), _)))
        );
    }
}

#[test]
fn swift_reference_layout_at_393_points() {
    let render = |p| build(p, 393., 852., 63., 34.);
    let home = render(Page::Home);
    assert!(home
        .fixed
        .iter()
        .any(|(f, n)| matches!(n, Item::Logo) && *f == [20., 69., 42., 42.]));
    assert_eq!(home.viewport, [0., 130., 393., 573.]);
    let menu = render(Page::Menu);
    assert_eq!(menu.sheet, Some([20., 130., 353., 619.]));
    let themes = render(Page::Themes);
    assert_eq!(
        themes
            .content
            .iter()
            .filter(|(_, n)| matches!(n, Item::ThemeArt(..)))
            .count(),
        4
    );
    let services = render(Page::Services);
    assert_eq!(services.sheet, Some([8., 398., 377., 446.]));
    for (page, expected) in [
        (
            Page::Services,
            vec![Page::Together, Page::TransferList, Page::Support],
        ),
        (
            Page::Account,
            vec![
                Page::Devices,
                Page::Widgets,
                Page::Identity,
                Page::Subscription,
            ],
        ),
        (
            Page::Menu,
            vec![Page::Themes, Page::Customize, Page::Playback, Page::Updates, Page::About],
        ),
    ] {
        let scene = render(page);
        let destinations: Vec<_> = scene
            .content
            .iter()
            .filter_map(|(_, n)| {
                if let Item::Tap(Action::Go(p), _) = n {
                    Some(p.clone())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(destinations, expected)
    }
}

#[test]
fn closing_services_keeps_the_collection_in_place() {
    use LibraryTransition::*;
    use Page::*;

    for caller in [Likes, List("selection".into()), Lists, Library] {
        let mut stack = vec![];
        caller.record_navigation(12, &Services, &mut stack);
        let (back, offset) = stack.pop().unwrap();
        assert_eq!(back, caller);
        assert_eq!(offset, 12);
        assert_eq!(Services.library_transition(&back), DismissSheet);
    }
    for target in [Together, TransferList, Support] {
        assert_eq!(Services.library_transition(&target), Standard);
    }
    assert_eq!(
        Lists.library_transition(&List("selection".into())),
        Standard
    );
    for origin in [Likes, Full, Track("0".into()), Support] {
        assert_eq!(origin.library_transition(&Likes), Standard);
    }
}

#[test]
fn closing_settings_from_any_section_dismisses_only_the_sheet() {
    use LibraryTransition::*;
    use Page::*;

    for section in [Menu, Themes, Customize, Playback, Updates, About, Swipes] {
        let scene = build(section.clone(), 393., 852., 63., 34.);
        assert!(scene.sheet.is_some());
        assert!(scene
            .fixed
            .iter()
            .any(|(_, item)| matches!(item, Item::Tap(Action::CloseSettings, _))));
        for caller in [Library, Likes, Lists, List("selection".into())] {
            let mut stack = vec![];
            caller.record_navigation(12, &Menu, &mut stack);
            if section == Swipes {
                Menu.record_navigation(0, &Customize, &mut stack);
                Customize.record_navigation(0, &Swipes, &mut stack);
            } else if section != Menu {
                Menu.record_navigation(0, &section, &mut stack);
            }
            let mut back = (section.clone(), 0);
            while back.0.settings() {
                back = stack.pop().unwrap();
            }
            assert_eq!(back, (caller.clone(), 12));
            assert_eq!(section.library_transition(&caller), DismissSheet);
            assert_eq!(section.library_transition(&Menu), Standard);
        }
    }
    assert_eq!(Playback.library_transition(&Equalizer), Standard);
    assert_eq!(Swipes.library_transition(&Customize), Standard);
    assert_eq!(Menu.library_transition(&Themes), Standard);
}

#[test]
fn favorites_reveal_uses_the_library_heart_after_scrolling() {
    assert_eq!(
        Page::Library.library_transition(&Page::Likes),
        LibraryTransition::RevealLikes
    );
    for (width, height) in [(320., 568.), (393., 852.), (852., 393.), (1024., 1366.)] {
        let scene = build(Page::Library, width, height, 47., 34.);
        let [x, y, w, h] = scene
            .content
            .iter()
            .find_map(|(f, item)| match item {
                Item::FavoriteHeart => Some(*f),
                _ => None,
            })
            .expect("library heart");
        assert!(scene
            .content
            .iter()
            .any(|([left, top, width, height], item)| {
                matches!(item, Item::Tap(Action::Go(Page::Likes), _))
                    && x >= *left
                    && y >= *top
                    && x + w <= left + width
                    && y + h <= top + height
            }));
        for offset in [0., h / 3.] {
            let x = scene.viewport[0] + x;
            let y = scene.viewport[1] + y - offset;
            let scale = heart_reveal_scale([x, y, w, h], width, height);
            assert!(scale.is_finite() && scale > 1.);
            for (px, py) in [(0., 0.), (width, 0.), (0., height), (width, height)] {
                let distance = (px - x - w / 2.).hypot(py - y - h / 2.);
                assert!(distance <= 0.2 * scale * w.min(h) + 1e-6);
            }
        }
    }
}

#[test]
fn library_sections_reveal_only_from_their_own_tile() {
    use LibraryTransition::*;
    use Page::*;

    let scene = build(Library, 393., 852., 63., 34.);
    for (page, symbol) in [
        (Lists, "music.note.list"),
        (Downloads, "arrow.down.to.line"),
        (Daily, "sparkles"),
        (Smart, "waveform.path"),
        (History, "clock.arrow.circlepath"),
        (Artists, "person.2"),
    ] {
        assert_eq!(Library.library_transition(&page), RevealSection);
        assert!(scene.content.iter().any(|(_, item)| {
            matches!(item, Item::SectionIcon(target, icon, _) if *target == page && *icon == symbol)
        }));
        assert_eq!(page.library_transition(&Library), Standard);
        for from in [&page, &Home, &Full, &Identity, &Search, &Services, &Menu] {
            assert_ne!(from.library_transition(&page), RevealSection);
        }
    }
    assert_eq!(Library.library_transition(&List("1".into())), Standard);
    assert_eq!(Library.library_transition(&Artist("A".into())), Standard);
}

#[test]
fn scrolled_section_icons_cover_every_corner_after_expansion() {
    for (width, height) in [(320., 568.), (393., 852.), (852., 393.), (1024., 1366.)] {
        let scene = build(Page::Library, width, height, 47., 34.);
        let [left, top, _, viewport_height] = scene.viewport;
        let mut count = 0;
        for (frame, item) in &scene.content {
            let Item::SectionIcon(page, _, _) = item else {
                continue;
            };
            count += 1;
            let [x, y, w, h] = *frame;
            assert!(scene.content.iter().any(|([l, t, tw, th], item)| {
                matches!(item, Item::Tap(Action::Go(target), _) if target == page)
                    && x >= *l
                    && y >= *t
                    && x + w <= l + tw
                    && y + h <= t + th
            }));
            for offset in [0., (scene.height - viewport_height).max(0.), y - 2.] {
                let x = left + x;
                let y = top + y - offset;
                let scale = section_reveal_scale([x, y, w, h], width, height);
                assert!(scale.is_finite() && scale > 1.);
                for (px, py) in [(0., 0.), (width, 0.), (0., height), (width, height)] {
                    let distance = (px - x - w / 2.).hypot(py - y - h / 2.);
                    assert!(distance < 0.5 * w.min(h) * scale);
                }
            }
        }
        assert_eq!(count, 6);
    }
}

#[test]
fn services_are_dismissed_before_opening_a_destination() {
    use Page::*;
    let menu = build(Services, 393., 852., 63., 34.);
    let targets: Vec<_> = menu
        .content
        .iter()
        .filter_map(|(_, node)| match node {
            Item::Tap(Action::Go(page), _) => Some(page.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(targets, [Together, TransferList, Support]);
    for root in [Library, Home, Search] {
        for target in targets
            .iter()
            .chain([Account, Menu, Devices, Subscription].iter())
        {
            let mut stack = vec![];
            root.record_navigation(7, &Services, &mut stack);
            Services.record_navigation(0, target, &mut stack);
            if *target == Support {
                target.record_navigation(3, &Ticket("test".into()), &mut stack);
                assert_eq!(stack.pop(), Some((Support, 3)));
            }
            assert_eq!(stack.pop(), Some((root.clone(), 7)));
            assert!(stack.is_empty());
        }
    }
    let mut stack = vec![(Library, 0)];
    Services.record_navigation(0, &Search, &mut stack);
    assert!(stack.is_empty());
}

#[test]
fn swift_library_preview_and_action_sheet_alignment() {
    let library = build(Page::Library, 393., 852., 63., 34.);
    let covers: Vec<_> = library
        .content
        .iter()
        .filter_map(|(f, node)| {
            matches!(node, Item::Cover(..)).then_some([
                f[0],
                library.viewport[1] + f[1],
                f[2],
                f[3],
            ])
        })
        .collect();
    assert_eq!(
        covers,
        [
            [28., 245., 56., 56.],
            [28., 325., 56., 56.],
            [28., 405., 56., 56.]
        ]
    );
    let menu = build(Page::Services, 393., 852., 63., 34.);
    let rows: Vec<_> = menu
        .content
        .iter()
        .filter_map(|(f, node)| {
            matches!(node, Item::Tap(Action::Go(_), _)).then_some([
                f[0] + menu.viewport[0],
                f[1] + menu.viewport[1],
                f[2],
                f[3],
            ])
        })
        .collect();
    assert_eq!(
        rows,
        [
            [27., 463., 339., 46.5],
            [27., 517.5, 339., 46.5],
            [27., 572., 339., 46.5]
        ]
    );
}

#[test]
fn profile_sheets_match_swift_and_keep_navigation_outside_the_scroll_view() {
    let render = |page| build(page, 393., 852., 63., 34.);
    for page in [Page::Widgets, Page::Identity] {
        let s = render(page);
        assert_eq!(s.sheet, Some([0., 59., 393., 793.]));
        assert_eq!(s.viewport, [0., 130., 393., 688.]);
        assert!(s.fixed.iter().any(
            |(f, item)| matches!(item,Item::Tap(Action::Back,title) if title=="Готово")
                && *f == [290., 75., 86., 44.]
        ));
    }
    let identity = render(Page::Identity);
    for (y, h) in [
        (145., 48.),
        (209., 48.),
        (273., 82.),
        (402., 116.),
        (562., 243.),
    ] {
        assert!(
            identity
                .content
                .iter()
                .any(|(f, item)| matches!(item, Item::Panel(..)) && *f == [20., y - 130., 353., h]),
            "section at {y}"
        );
    }
    let widgets = render(Page::Widgets);
    assert!(widgets.content.iter().any(|(f, item)| matches!(
        item,
        Item::Tap(Action::WidgetClaim, _)
    ) && *f == [37., 272., 319., 52.]));
    let premium = render(Page::Subscription);
    assert_eq!(premium.viewport[3], premium.height);
    assert!(premium.content.iter().any(|(f, item)| matches!(
        item,
        Item::Tap(Action::Go(Page::Features), _)
    ) && *f == [22., 158., 333., 46.]));
    let profile = render(Page::Account);
    assert!(profile
        .content
        .iter()
        .any(|(f, item)| matches!(item, Item::Avatar) && profile.viewport[1] + f[1] == 186.));
}
#[test]
fn widget_links_only_open_known_destinations_and_never_submit() {
    use nightwell_ios::preferences::{nickname_changed, widget_destination as open};
    assert_eq!(
        open("nightwell://open/widget-setup?code=abcdefff12345678", false),
        Some((Page::Widgets, "ABCD-EFFF-1234-5678".into()))
    );
    for (path, page) in [
        ("home", Page::Home),
        ("offline", Page::Downloads),
        ("player", Page::Full),
        ("search", Page::Search),
        ("likes", Page::Likes),
        ("widget-setup", Page::Widgets),
    ] {
        assert_eq!(
            open(&format!("nightwell://open/{path}"), true),
            Some((page, String::new()))
        );
    }
    assert_eq!(
        open("nightwell://open/player", false).unwrap().0,
        Page::Home
    );
    for invalid in [
        "nightwell://open/widget-setup?code=1234",
        "nightwell://open/widget-setup?code=1234567890ABCDEF&code=1234567890ABCDEF",
        "nightwell://open/logout",
        "https://open/likes",
        "nightwell://open/likes?code=abcd",
        "nightwell://open@other/widget-setup",
    ] {
        assert!(open(invalid, true).is_none());
    }
    assert!(!nickname_changed("Ник", " Ник "));
    assert!(!nickname_changed("Ник", "я"));
    assert!(!nickname_changed("Ник", &"э".repeat(33)));
    assert!(nickname_changed("Ник", &"э".repeat(32)));
}

#[test]
fn home_lyrics_use_swift_line_limits_and_spacing() {
    assert_eq!(LyricStyle::HOME.0, 22.);
    assert_eq!(LyricStyle::LINES, 2);
    assert_eq!(LyricStyle::spacing(true), 4.);
    assert_eq!(LyricStyle::spacing(false), 0.);
    for (w, h, top, bottom) in [
        (375., 667., 20., 0.),
        (393., 852., 63., 34.),
        (430., 932., 63., 34.),
    ] {
        let home = build(Page::Home, w, h, top, bottom);
        let line = home
            .content
            .iter()
            .find(|(_, i)| matches!(i, Item::LiveLine))
            .unwrap()
            .0;
        assert_eq!(line, [24., home.viewport[3] - 78., w - 48., 60.]);
        let player = home
            .fixed
            .iter()
            .find(|(_, i)| matches!(i, Item::MiniPlayerOutline))
            .unwrap()
            .0;
        assert!(home.viewport[1] + line[1] + line[3] < player[1]);
    }
}

#[test]
fn home_lyrics_shrink_only_for_long_lines_and_reset_on_the_next_line() {
    let size = LyricStyle::HOME.fit(|font| font <= 18.5);
    assert!((18.4..=18.5).contains(&size));
    assert_eq!(LyricStyle::HOME.fit(|_| false), 22. * 0.72);
    let mut measurements = 0;
    let short = LyricStyle::HOME.fit(|_| {
        measurements += 1;
        true
    });
    assert_eq!(short, 22.);
    assert_eq!(measurements, 1);
}

#[test]
fn swift_artwork_resizes_without_moving_the_transport() {
    for (w, h, top, bottom) in [
        (375., 667., 24., 10.),
        (393., 852., 63., 34.),
        (430., 932., 63., 34.),
        (1024., 1366., 28., 21.),
    ] {
        let p = build(Page::Full, w, h, top, bottom);
        let frame = |test: fn(&Item) -> bool| p.content.iter().find(|(_, n)| test(n)).unwrap().0;
        let art = frame(|n| matches!(n, Item::Cover(..)));
        let layout = p
            .content
            .iter()
            .find_map(|(_, n)| match n {
                Item::InlineLyric(layout) => Some(*layout),
                _ => None,
            })
            .unwrap();
        let line = layout.line;
        assert_eq!(art, layout.large); // First timestamp is at 1s.
        assert_eq!(LyricStyle::INLINE.0, 19.);
        assert_eq!(LyricStyle::INLINE.fit(|_| false), 19. * 0.72);
        assert!(p
            .content
            .iter()
            .any(|(_, i)| matches!(i, Item::Text(_, 12., 0.23, _, _))));

        let title = frame(|n| matches!(n, Item::Text(_, 20., _, _, _)));
        let bar = frame(|n| matches!(n, Item::Tap(Action::Go(Page::Queue), _)));
        let play = frame(|n| matches!(n, Item::Tap(Action::Toggle, _)));
        let old_title = p.viewport[3] - 226. - 42. - 4.;
        let old_box = old_title - 14.;
        let width = p.viewport[2] - 52.;
        assert_eq!(art[2], width.min(old_box) * 0.96);
        assert_eq!(art[1], (old_box - art[2]) / 2.);
        let small = layout.frame(true);
        assert_eq!(small[2], width.min(old_box - 62.) * 0.90);
        assert_eq!(small[1], (old_box - small[2] - 60.) / 2.);
        assert!((line[1] - small[1] - small[3] - 6.).abs() < 0.001);
        assert_eq!(line[2], width - 16.);
        assert!(line[1] + line[3] <= title[1]);
        assert_eq!(title[1], old_title);
        assert!((play[1] - title[1] - 136.).abs() < 0.001);
        assert_eq!(bar[1], p.viewport[3] - 54.);
    }
}
#[test]
fn artwork_follows_real_lyrics_pauses_and_seeks() {
    let mut db = Library::default();
    let ids = db.merge(vec![Track {
        id: "song".into(),
        title: "Песня".into(),
        ..Default::default()
    }]);
    db.queue.start(&ids, 0, false);
    let render = |db: &Library, playing| {
        let model = Model {
            db,
            page: &Page::Full,
            ids: &ids,
            playing,
            playback: &Default::default(),
            offset: 0,
            query: "",
            email: "",
            signed_in: true,
            connected: true,
            challenge: false,
            busy: false,
            notice: "",
            wave_loading: false,
            minutes: None,
            downloading: &HashSet::new(),
        };
        let s = scene(&model, 393., 852., 63., 34.);
        let cover = s
            .content
            .iter()
            .find(|(_, n)| matches!(n, Item::Cover(..)))
            .unwrap()
            .0;
        let transport: Vec<_> = s
            .content
            .iter()
            .filter_map(|(f, n)| {
                matches!(
                    n,
                    Item::Timeline | Item::Text(_, 20., ..) | Item::Tap(Action::Toggle, _)
                )
                .then_some(*f)
            })
            .collect();
        (cover, transport)
    };
    let (large, controls) = render(&db, true);
    db.lyrics.insert(
        "song".into(),
        serde_json::from_str(
            r#"{"synced":true,"lines":[
        {"time":9,"text":"Вторая"},{"time":2,"text":"Первая"},{"time":6,"text":"  "},
        {"time":5,"text":"Продолжение"},{"time":11,"text":""}]}"#,
        )
        .unwrap(),
    );
    for (time, playing, visible) in [
        (0., true, false),
        (2., true, true),
        (3., false, false),
        (3., true, true),
        (5., true, true),
        (6., true, false),
        (10., true, true),
        (11., true, false),
        (2.5, true, true),
        (1., true, false),
    ] {
        db.queue.position = time;
        let (art, transport) = render(&db, playing);
        assert_eq!(transport, controls);
        if visible {
            assert!(art[2] < large[2]);
        } else {
            assert_eq!(art, large);
        }
    }
    db.queue.position = 3.;
    db.settings.hide_inline = true;
    assert_eq!(render(&db, true).0, large);
    db.settings.hide_inline = false;
    db.lyrics.get_mut("song").unwrap().synced = Some(false);
    assert_eq!(render(&db, true).0, large);
}

#[test]
fn old_cover_preference_is_ignored_and_inline_lyrics_remain_configurable() {
    let settings: nightwell_ios::collections::Preferences =
        serde_json::from_str(r#"{"immersive":true,"hide_inline":true}"#).unwrap();
    assert!(settings.hide_inline);
    assert!(serde_json::to_value(settings)
        .unwrap()
        .get("immersive")
        .is_none());
    let s = build(Page::Customize, 393., 852., 63., 34.);
    assert!(s
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::Preference(Setting::InlineLyrics), _))));
    assert!(!s.content.iter().any(|(_,i)|matches!(i, Item::Text(t,..) if matches!(t.as_str(),"Стиль обложки в плеере"|"Классическая"|"Во весь экран"))));
}

#[test]
fn transfer_is_a_sheet_and_all_support_pages_share_one_centered_popup() {
    let render = |p| build(p, 393., 852., 63., 34.);
    for page in [Page::Support, Page::Compose, Page::Ticket("t".into())] {
        let s = render(page);
        assert_eq!(s.sheet, Some([20., 131.5, 353., 618.]));
        assert!(s.fixed.iter().any(|(_, n)| matches!(
            n,
            Item::Tap(Action::Help(nightwell_ios::support::Command::Close), _)
        )));
    }
    let transfer = render(Page::TransferList);
    assert_eq!(transfer.sheet, Some([0., 59., 393., 793.]));
    assert!(transfer
        .fixed
        .iter()
        .any(|(_, n)| matches!(n,Item::Text(t,..) if t=="Перенос")));
    assert!(transfer
        .content
        .iter()
        .any(|(_, n)| matches!(n,Item::Text(t,..) if t.starts_with("Умный:"))));
    assert!(transfer
        .content
        .iter()
        .any(|(_, n)| matches!(n, Item::Tap(Action::ImportList, _))));
    assert!(transfer.content.iter().any(|(_, n)| matches!(
        n,
        Item::Tap(
            Action::TransferCommand(nightwell_ios::transfer::Command::History),
            _
        )
    )));
    assert!(!transfer.content.iter().any(|(_, n)| matches!(
        n,
        Item::Tap(
            Action::TransferCommand(nightwell_ios::transfer::Command::Start),
            _
        )
    )));
}

#[test]
fn output_label_stays_between_the_player_buttons() {
    for page in [Page::Full, Page::Karaoke] {
        for width in [320., 375., 393., 430., 852.] {
            let p = build(page.clone(), width, 852., 63., 34.);
            let f = p
                .fixed
                .iter()
                .find(|(_, item)| matches!(item, Item::Route))
                .unwrap()
                .0;
            assert_eq!(f[0] + f[2] / 2., width / 2.);
            assert!(f[2] >= 176. && f[0] >= 64. && f[3] >= 44.);
        }
    }
}

fn assert_dock_bounds(page: &Page, frame: Frame, blend: f64, player: Frame, w: f64, h: f64) {
    let edge = if *page == Page::Home {
        assert_eq!(blend, 0.);
        player[1] + player[3]
    } else {
        assert_eq!(blend, player[3] / 2.);
        player[1] + player[3] / 2.
    };
    assert_eq!(frame, [0., edge, w, h - edge], "{page:?}");
}

fn dock_layer(screen: &Scene) -> Option<(Frame, f64)> {
    let mut layers = screen.fixed.iter().filter_map(|(frame, item)| match item {
        Item::DockShade { blend } => Some((*frame, *blend)),
        _ => None,
    });
    let first = layers.next();
    assert!(layers.next().is_none());
    first
}

#[test]
fn mini_player_keeps_the_backdrop_visible_and_fades_rows_before_the_tabs() {
    assert_eq!(MINI_BLUR_MASK, 0xffffff1f);
    let rows = MINI_ROW_MASK.map(|color| color & 255);
    assert_eq!(rows[0], 255);
    assert!(rows[1] >= 204);
    assert!((48..=72).contains(&rows[3]));
    assert_eq!(rows[6], 0);
    assert!(rows.windows(2).all(|a| a[0] > a[1]));

    let base = DOCK_BLEND.map(|color| color & 255);
    assert_eq!(base[0], 0);
    assert!(base[2] <= 80);
    assert!(base.windows(2).all(|a| a[0] < a[1]));
    assert_eq!(DOCK_BLEND.last(), Some(&DOCK_BASE));
}

#[test]
fn dock_tint_stays_neutral_and_translucent() {
    assert_eq!(DOCK_BASE, 0x101010ff);
    let alpha = DOCK_GRADIENT.map(|c| {
        let [red, green, blue, a] = c.to_be_bytes();
        assert_eq!((red, green), (green, blue));
        a
    });
    assert_eq!(alpha[0], 0);
    assert!(alpha.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(alpha.last(), Some(&102));
}

#[test]
fn dock_fades_below_home_player_and_from_midpoint_over_lists() {
    for (w, h, top, bottom) in [
        (320., 568., 20., 0.),
        (393., 852., 63., 34.),
        (852., 393., 4., 21.),
    ] {
        for page in [Page::Home, Page::Search, Page::Library] {
            let p = build(page.clone(), w, h, top, bottom);
            let player = p
                .fixed
                .iter()
                .find(|(_, i)| matches!(i, Item::Tap(Action::Go(Page::Full), _)))
                .unwrap()
                .0;
            let (shade, blend) = dock_layer(&p).unwrap();
            assert_dock_bounds(&page, shade, blend, player, w, h);
            let end = p.viewport[1] + p.viewport[3];
            assert_eq!(
                end,
                if page == Page::Home {
                    player[1]
                } else {
                    player[1] + player[3]
                }
            );
            assert!(!p.fixed.iter().any(|(f, i)| f[2] >= w.min(700.)
                && f[1] >= player[1]
                && matches!(i, Item::Panel(c,..) if c & 255 == 255)));
            assert!(p
                .fixed
                .iter()
                .any(|(_, i)| matches!(i, Item::Symbol("heart.fill", 19., 0xffffffff))));
        }
    }
}

#[test]
fn player_hearts_are_white() {
    for page in [Page::Full, Page::Karaoke] {
        let p = build(page, 393., 852., 63., 34.);
        assert!(p
            .content
            .iter()
            .any(|(_, i)| matches!(i, Item::Symbol("heart.fill", 21., 0xffffffff))));
    }
}

#[test]
fn device_card_shows_the_current_track_once() {
    let p = build(Page::Devices, 393., 852., 63., 34.);
    for label in ["Играет Как на войне", "Агата Кристи"] {
        assert_eq!(
            p.content
                .iter()
                .filter(|(_, i)| matches!(i, Item::Text(t,..) if t==label))
                .count(),
            1,
            "{label}"
        );
    }
    assert!(p
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Cover(id,_) if id=="0")));
}

#[test]
fn theme_does_not_recolor_player_favorites() {
    for theme in [Theme::Standard, Theme::Vice, Theme::Winter, Theme::Terminal] {
        for (liked, symbol) in [(true, "heart.fill"), (false, "heart")] {
            for page in [Page::Home, Page::Full] {
                let size = if page == Page::Home { 19. } else { 21. };
                let p = build_styled(page, 393., 852., 63., 34., theme, liked);
                assert!(
                    p.fixed.iter().chain(&p.content).any(
                        |(_, i)| matches!(i,Item::Symbol(icon,s,0xffffffff) if *icon==symbol && *s == size)
                    ),
                    "{theme:?} {symbol}"
                );
            }
        }
    }
}

#[test]
fn library_tab_uses_the_same_three_books_and_full_hit_area_on_every_tab() {
    for page in [Page::Home, Page::Search, Page::Library, Page::Likes] {
        let scene = build(page.clone(), 393., 852., 63., 34.);
        let expected = match page {
            Page::Home | Page::Search => 0xffffff79,
            _ => 0xffffffff,
        };
        let books: Vec<_> = scene
            .fixed
            .iter()
            .filter_map(|(frame, item)| match item {
                Item::LibraryIcon(tint) => Some((*frame, *tint)),
                _ => None,
            })
            .collect();
        assert_eq!(books.len(), 1);
        let (frame, tint) = books[0];
        assert_eq!(tint, expected);
        assert!(frame[2] >= 44. && frame[3] >= 44.);
        assert!(scene.fixed.iter().any(|(f, item)| *f == frame
            && matches!(item, Item::Tap(Action::Go(Page::Library), title) if title == "Медиатека")));
    }
}

#[test]
fn home_player_has_no_tint_or_blur_and_lists_keep_their_neutral_fade() {
    for theme in [Theme::Standard, Theme::Vice, Theme::Winter, Theme::Terminal] {
        let view = |page| build_styled(page, 393., 852., 63., 34., theme, true);
        let home = view(Page::Home);
        let player = home
            .fixed
            .iter()
            .find(|(_, item)| matches!(item, Item::MiniPlayerOutline))
            .unwrap()
            .0;
        let (shade, blend) = dock_layer(&home).unwrap();
        assert_eq!(blend, 0.);
        assert!(!intersects(shade, player));
        assert_eq!(shade[1], player[1] + player[3]);
        assert!(!home
            .fixed
            .iter()
            .any(|(_, item)| matches!(item, Item::MiniBackdropBlur)));
        assert_eq!(home.background.as_deref(), Some("0"));
        let menu = view(Page::Track("1".into()));
        assert_eq!(menu.background.as_deref(), Some("1"));
        for page in [
            menu,
            view(Page::Library),
            view(Page::Search),
            view(Page::Likes),
            view(Page::History),
            view(Page::List("0".into())),
            view(Page::Artist("A".into())),
            view(Page::Downloads),
        ] {
            assert_eq!(
                dock_layer(&page),
                Some(([0., 737., 393., 115.], 34.)),
                "{theme:?}"
            );
        }
    }
}

#[test]
fn brand_dot_is_part_of_the_i_and_reflects_connection_state() {
    assert_eq!(WORDMARK, "Nı\u{307}ghtwell");
    assert_eq!(WORDMARK.encode_utf16().nth(DOT_INDEX), Some(0x0307));
    let mut db = Library::default();
    for (connected, busy, offline, limited, expected) in [
        (true, false, false, false, ConnectionDot::Online),
        (true, false, true, false, ConnectionDot::Offline),
        (false, true, false, false, ConnectionDot::Checking),
        (false, false, false, true, ConnectionDot::Limited),
        (false, false, false, false, ConnectionDot::Offline),
    ] {
        db.session.api_offline = offline;
        db.session.access.limited = limited;
        for page in [Page::Home, Page::Search] {
            let model = Model {
                db: &db,
                page: &page,
                ids: &[],
                query: "",
                offset: 0,
                playing: false,
                playback: &Default::default(),
                signed_in: true,
                email: "",
                challenge: false,
                busy,
                connected,
                notice: "",
                wave_loading: false,
                minutes: None,
                downloading: &HashSet::new(),
            };
            let view = scene(&model, 393., 852., 63., 34.);
            let marks: Vec<_> = view
                .fixed
                .iter()
                .filter_map(|(_, n)| {
                    if let Item::Wordmark(status) = n {
                        Some(*status)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(marks, [expected]);
            assert!(!view
                .fixed
                .iter()
                .any(|(_, n)| matches!(n, Item::Panel(0x32cd65ff, ..))));
        }
    }
}

#[test]
fn playing_outline_marks_the_row_and_has_an_accessible_status() {
    for page in [
        Page::Library,
        Page::Catalog,
        Page::Queue,
        Page::Search,
        Page::List("0".into()),
        Page::Downloads,
    ] {
        let p = build(page.clone(), 393., 852., 63., 34.);
        let outlines: Vec<_> = p
            .content
            .iter()
            .filter_map(|(f, i)| matches!(i, Item::TrackOutline(TrackState::Playing)).then_some(*f))
            .collect();
        assert_eq!(outlines.len(), 1, "{page:?}");
        if page.compact_rows() {
            assert_eq!(outlines[0][2..], [353., 60.]);
        } else {
            assert_eq!(outlines[0][2], 361.);
        }
        assert!(p.content.iter().any(
            |(_, i)| matches!(i,Item::Tap(Action::Toggle,label) if label.ends_with("Сейчас играет"))
        ));
    }
}

#[test]
fn customization_starts_with_player_and_keeps_swipe_options() {
    let scene = build(Page::Customize, 393., 852., 63., 34.);
    let labels: Vec<_> = scene
        .content
        .iter()
        .filter_map(|(_, item)| match item {
            Item::Text(t, ..) | Item::Value(t, ..) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(labels.first(), Some(&"Плеер и медиатека"));
    assert!(!labels.iter().any(|label| matches!(
        *label,
        "Навигация" | "Вкладки" | "Под миниплеером" | "Через меню"
    )));
    assert!(scene
        .content
        .iter()
        .any(|(_, item)| matches!(item, Item::Tap(Action::Go(Page::Swipes), _))));
}

#[test]
fn old_menu_preference_keeps_tabs_under_the_empty_player_and_the_same_fade_boundary() {
    let db: Library =
        serde_json::from_str(r#"{"settings":{"menu_navigation":true,"cards":true}}"#).unwrap();
    assert!(db.settings.cards);
    assert!(serde_json::to_value(&db.settings)
        .unwrap()
        .get("menu_navigation")
        .is_none());
    for page in [Page::Home, Page::Library, Page::Search] {
        let model = Model {
            db: &db,
            page: &page,
            ids: &[],
            query: "",
            offset: 0,
            playing: false,
            playback: &Default::default(),
            signed_in: true,
            email: "",
            challenge: false,
            busy: false,
            connected: true,
            notice: "",
            wave_loading: false,
            minutes: None,
            downloading: &HashSet::new(),
        };
        for (w, h, top, bottom) in [(393., 852., 63., 34.), (852., 393., 4., 21.)] {
            let view = scene(&model, w, h, top, bottom);
            let player = view
                .fixed
                .iter()
                .find(|(_, i)| matches!(i, Item::Tap(Action::Go(Page::Catalog), _)))
                .unwrap()
                .0;
            for tab in [Page::Home, Page::Search, Page::Library] {
                assert!(view.fixed.iter().any(
                    |(f, item)| matches!(item, Item::Tap(Action::Go(p), _) if *p == tab)
                        && f[1] >= player[1] + player[3]
                ));
            }
            let (frame, blend) = dock_layer(&view).unwrap();
            assert_dock_bounds(&page, frame, blend, player, w, h);
        }
    }
}

#[test]
fn favorites_scroll_behind_the_player_but_the_last_song_clears_it() {
    for (w, h, top, bottom) in [
        (393., 852., 63., 34.),
        (852., 393., 4., 21.),
        (320., 568., 20., 0.),
    ] {
        let s = build(Page::Likes, w, h, top, bottom);
        let glass_index = s
            .fixed
            .iter()
            .position(|(_, i)| matches!(i, Item::MiniPlayerOutline))
            .unwrap();
        let glass = s.fixed[glass_index].0;
        assert!(s.fixed[glass_index + 1..].iter().any(|(f, i)| matches!(
            i,
            Item::Tap(Action::Go(Page::Full), _)
        ) && f[1] == glass[1]
            && f[3] == glass[3]));
        let bottom_of_list = s.viewport[1] + s.viewport[3];
        assert_eq!(bottom_of_list, glass[1] + glass[3]);
        let last = s
            .content
            .iter()
            .find(|(_, i)| matches!(i, Item::Tap(Action::Play(44), _)))
            .unwrap()
            .0;
        let max_offset = s.height - s.viewport[3];
        assert!(max_offset > 0.);
        assert!(s.viewport[1] + last[1] + last[3] - max_offset <= glass[1]);
        let offset = s.viewport[1] + last[1] - glass[1] + last[3] / 2.;
        assert!(offset > 0. && offset < max_offset);
        let row_bottom = s.viewport[1] + last[1] + last[3] - offset;
        assert!(row_bottom > glass[1] && row_bottom <= bottom_of_list);
    }
}

#[test]
fn artist_name_moves_to_header_only_after_last_line_scrolls_out() {
    for (name, width, text_height) in [
        ("NEXTIME", 393., 30.),
        ("Очень длинное имя исполнителя", 320., 59.),
    ] {
        let page = Page::Artist(name.into());
        let scene = build(page.clone(), width, 852., 63., 34.);
        assert!(scene
            .fixed
            .iter()
            .any(|(_, item)| matches!(item, Item::ScrollTitle(s) if s == name)));
        assert!(!scene
            .fixed
            .iter()
            .any(|(_, item)| matches!(item, Item::Text(s, ..) if s == name)));
        assert!(scene
            .fixed
            .iter()
            .any(|(_, item)| matches!(item, Item::Tap(Action::FavoriteArtist(s), _) if s == name)));
        let [_, y, _, h] = scene
            .content
            .iter()
            .find_map(|(f, item)| match item {
                Item::Text(s, 25., ..) if s == name => Some(*f),
                _ => None,
            })
            .expect("large artist name");
        let bottom = y + (h + text_height) / 2.;
        assert!(!page.scroll_title_visible(0., None, false));
        for previously_visible in [false, true] {
            for offset in [-5., 0., 12., bottom - 0.1] {
                assert!(!page.scroll_title_visible(offset, Some(bottom), previously_visible));
            }
            for offset in [bottom, bottom + 120.] {
                assert!(page.scroll_title_visible(offset, Some(bottom), previously_visible));
            }
        }
    }
}

#[test]
fn playlist_and_likes_keep_their_existing_scroll_thresholds() {
    for page in [Page::Likes, Page::List("0".into())] {
        assert!(!page.scroll_title_visible(10., None, false));
        assert!(page.scroll_title_visible(12., None, false));
        assert!(page.scroll_title_visible(10., None, true));
        assert!(!page.scroll_title_visible(0.5, None, true));
    }
}

#[test]
fn favorites_match_swift_header_and_track_spacing() {
    let s = build(Page::Likes, 393., 852., 63., 34.);
    for (x, expected) in [(20., "Назад"), (66., "Настройки"), (329., "Дополнительно")]
    {
        assert!(s.fixed.iter().any(|(f,i)| f[0]==x && matches!(i,Item::Tap(Action::Back|Action::Go(Page::Menu|Page::Services),label) if label==expected)));
    }
    assert!(s
        .fixed
        .iter()
        .any(|(_, i)| matches!(i,Item::ScrollTitle(t) if t=="Избранное")));
    assert!(s
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::TrackOptions, _))));
    let frame = |filter: fn(&Item) -> bool| {
        let mut f = s.content.iter().find(|(_, i)| filter(i)).unwrap().0;
        f[1] += s.viewport[1];
        f
    };
    assert_eq!(
        frame(|i| matches!(i, Item::FavoriteHeart)),
        [28., 161.5, 78., 81.]
    );
    assert_eq!(
        frame(|i| matches!(i, Item::Symbol("play.fill", 22., _))),
        [20., 263., 54., 54.]
    );
    assert_eq!(
        frame(|i| matches!(i, Item::TrackOutline(_))),
        [20., 383., 353., 60.]
    );
    assert_eq!(
        frame(|i| matches!(i,Item::Cover(id,_) if id=="0")),
        [28., 390., 46., 46.]
    );
    assert_eq!(
        frame(|i| matches!(i,Item::Cover(id,_) if id=="1")),
        [28., 452., 46., 46.]
    );
    assert!(s
        .content
        .iter()
        .any(|(f, i)| f == &[20., 445. - s.viewport[1], 353., 60.]
            && matches!(i, Item::Panel(0, ..))));
}

#[test]
fn player_blurs_scrolling_content_but_never_the_home_background() {
    for theme in [Theme::Standard, Theme::Vice, Theme::Winter, Theme::Terminal] {
        for page in [
            Page::Home,
            Page::Search,
            Page::Library,
            Page::Likes,
            Page::Track("0".into()),
        ] {
            for (w, h, top, bottom) in [(393., 852., 63., 34.), (852., 393., 4., 21.)] {
                let s = build_styled(page.clone(), w, h, top, bottom, theme, true);
                let items = &s.fixed;
                let dock = items
                    .iter()
                    .position(|(_, i)| matches!(i, Item::DockShade { .. }))
                    .unwrap();
                let rim = items
                    .iter()
                    .position(|(_, i)| matches!(i, Item::MiniPlayerOutline))
                    .unwrap();
                let player = items[rim].0;
                assert_eq!(player, coach::dock_frame(w, h, bottom));
                let backdrop: Vec<_> = items
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, (f, i))| {
                        matches!(i, Item::MiniBackdropBlur).then_some((idx, *f))
                    })
                    .collect();
                if page == Page::Home || theme == Theme::Terminal {
                    assert!(backdrop.is_empty());
                } else {
                    assert_eq!(backdrop, [(dock - 1, player)]);
                }
                assert!(dock < rim);
                let (frame, blend) = dock_layer(&s).unwrap();
                assert_dock_bounds(&page, frame, blend, player, w, h);
                assert!(!items.iter().any(|(f, i)| intersects(*f, player)
                    && matches!(i,Item::Panel(color,..) if color & 255 != 0)));
            }
        }
    }
}

#[test]
fn mini_player_uses_the_same_outline_and_controls_across_pages() {
    for page in [
        Page::Home,
        Page::Search,
        Page::Library,
        Page::Likes,
        Page::List("0".into()),
        Page::Track("1".into()),
    ] {
        let s = build(page.clone(), 393., 852., 63., 34.);
        let frame = |filter: fn(&Item) -> bool| {
            s.fixed
                .iter()
                .find(|(_, i)| filter(i))
                .unwrap_or_else(|| panic!("{page:?}"))
                .0
        };
        assert_eq!(
            frame(|i| matches!(i, Item::MiniPlayerOutline)),
            [16., 703., 361., 68.]
        );
        assert_eq!(
            frame(|i| matches!(i, Item::Symbol("heart.fill", 19., 0xffffffff))),
            [266., 715., 44., 44.]
        );
        assert_eq!(frame(|i| matches!(i, Item::Ring)), [317., 715., 44., 44.]);
    }
}

#[test]
fn favorites_use_full_width_artwork_in_both_swift_header_sizes() {
    for (height, expected) in [(568., [70., 72.]), (852., [70., 72.]), (1024., [80., 84.])] {
        for (page, size) in [(Page::Library, expected), (Page::Likes, [78., 81.])] {
            let scene = build(page, 393., height, 63., 34.);
            let [x, _, w, h] = scene
                .content
                .iter()
                .find(|(_, item)| matches!(item, Item::FavoriteHeart))
                .unwrap()
                .0;
            assert_eq!([w, h], size);
            let name_x = scene
                .content
                .iter()
                .find(|(_, item)| matches!(item, Item::Text(s,..) if s=="Избранное"))
                .unwrap()
                .0[0];
            assert!(name_x - x - w >= 16.);
        }
    }
}

#[test]
fn profile_reveals_from_the_header_avatar_only() {
    use LibraryTransition::*;
    use Page::*;
    for page in [Home, Search] {
        assert_eq!(page.library_transition(&Account), RevealProfile);
        let scene = build(page, 393., 852., 63., 34.);
        let avatar = scene
            .fixed
            .iter()
            .find(|(_, item)| matches!(item, Item::Avatar))
            .unwrap()
            .0;
        assert!(scene
            .fixed
            .iter()
            .any(|(f, item)| *f == avatar && matches!(item, Item::Tap(Action::Go(Account), _))));
        let [x, y, w, h] = avatar;
        assert_eq!(w, h);
        let radius = section_reveal_scale(avatar, 393., 852.) * w / 2.;
        assert!(radius > (x + w / 2.).hypot(852. - y - h / 2.));
    }
    for source in [Account, Devices, Widgets, Identity, Subscription, Library] {
        assert_eq!(source.library_transition(&Account), Standard);
    }
}

#[test]
fn home_shelves_start_after_rhythm_and_open_real_collections() {
    for (w, h, top, bottom) in [
        (320., 568., 24., 16.),
        (393., 852., 63., 34.),
        (844., 390., 4., 21.),
    ] {
        let home = build(Page::Home, w, h, top, bottom);
        let boundary = home.viewport[3];
        assert!(home.height >= 2. * boundary);
        assert!(home
            .content
            .iter()
            .any(|(f, i)| f[1] == boundary && matches!(i, Item::HomeFilters(HomeFilter::All))));
        let mut destinations = vec![];
        let mut last = boundary + 58.;
        for (frame, item) in home.content {
            if let Item::HomeShelf(row) = item {
                assert!(frame[1] >= last);
                last = frame[1] + frame[3];
                assert!(last <= home.height);
                assert!(!row.cards.is_empty());
                for card in row.cards {
                    if let Action::Go(p) = card.action {
                        assert!(p.collection());
                        destinations.push(p);
                    }
                }
            }
        }
        assert!(destinations.contains(&Page::Likes));
        assert!(destinations.contains(&Page::List("0".into())));
        assert!(destinations.contains(&Page::Selection("d".into())));
        assert!(destinations
            .iter()
            .any(|p| matches!(p,Page::Mix(m) if m.ids.len()==45)));
    }
}

#[test]
fn lyric_glow_defaults_on_and_respects_saved_opt_out() {
    use nightwell_ios::collections::Preferences;
    let mut settings: Preferences = serde_json::from_str(r#"{"static_text":true}"#).unwrap();
    assert!(Preferences::default().lyric_glow);
    assert!(settings.lyric_glow);
    settings.lyric_glow = false;
    let saved: Preferences =
        serde_json::from_value(serde_json::to_value(settings).unwrap()).unwrap();
    assert!(!saved.lyric_glow && saved.static_text);
    let s = build(Page::Customize, 393., 852., 63., 34.);
    assert!(s
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::Preference(Setting::LyricGlow), _))));
}

#[test]
fn spatial_audio_is_only_in_playback_settings() {
    for w in [320., 393., 768.] {
        for (page, expected) in [(Page::Playback, 1), (Page::Equalizer, 0)] {
            let scene = build(page, w, 720., 35., 24.);
            let switches = scene.content.iter().filter(|(_, item)| {
                matches!(item, Item::Tap(Action::Preference(Setting::SpatialAudio), _))
            }).count();
            assert_eq!(switches, expected);
        }
    }
}

#[test]
fn flashlight_is_per_track_and_opt_in() {
    use nightwell_ios::dsp::SoundProfile;
    let mut profile: SoundProfile = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
    assert!(!profile.beat_flash);
    profile.beat_flash = true;
    let saved: SoundProfile = serde_json::from_slice(&serde_json::to_vec(&profile).unwrap()).unwrap();
    assert!(saved.beat_flash && saved.enabled);
    for page in [Page::Playback, Page::Equalizer, Page::Sound("0".into())] {
        let expected = matches!(page, Page::Sound(_));
        let scene = build(page, 375., 812., 48., 34.);
        assert_eq!(scene.content.iter().any(|(_, i)|
            matches!(i, Item::Tap(Action::BeatFlash, _))), expected);
    }
}

#[test]
fn flash_mode_requires_an_enabled_lamp_and_an_open_picker() {
    use nightwell_ios::{beat::Mode, dsp::SoundProfile, personal::Editor};
    let old: SoundProfile = serde_json::from_str(r#"{"enabled":true,"beat_flash":true}"#).unwrap();
    let mut editor = Editor::new(120., old);
    assert_eq!(editor.profile.flash_mode, Mode::Standard);
    editor.choose_flash_mode(Mode::Active);
    assert_eq!(editor.profile.flash_mode, Mode::Standard);
    editor.toggle_flash_menu();
    editor.choose_flash_mode(Mode::Active);
    assert!(!editor.flash_menu);
    let json = serde_json::to_string(&editor.profile).unwrap();
    let saved: SoundProfile = serde_json::from_str(&json).unwrap();
    assert_eq!(saved.flash_mode, Mode::Active);
    editor.profile.beat_flash = false;
    editor.toggle_flash_menu();
    assert!(!editor.flash_menu);
    editor.choose_flash_mode(Mode::Standard);
    assert_eq!(editor.profile.flash_mode, Mode::Active);
    let scene = build(Page::Sound("0".into()), 320., 568., 24., 0.);
    assert!(!scene.content.iter().any(|(_, i)|
        matches!(i, Item::Tap(Action::FlashMenu | Action::SetFlashMode(_), _))));
}

#[test]
fn update_badge_follows_the_navigation_and_renewal_is_not_duplicated() {
    use nightwell_ios::updates::{parse, State, BUILD};
    let draw = |page, build: u64, width| {
        let mut db = Library::default();
        let data = serde_json::json!({
            "version": "1.4.0", "build": build.to_string(), "size": 20,
            "sha256": "a".repeat(64), "bundle_id": "fun.nightwell.music",
            "ipa_url": "https://music.nightwell.fun/downloads/ios/Nightwell-Music.ipa",
        });
        let release = parse(data.to_string().as_bytes()).unwrap();
        db.session.update = if release.newer() {
            State::Available(release)
        } else {
            State::Current(release)
        };
        scene(&Model {
            playback: &Default::default(), db: &db, page: &page, ids: &[], offset: 0,
            playing: false, query: "", email: "", signed_in: true, connected: true,
            challenge: false, busy: false, minutes: None, wave_loading: false,
            downloading: &HashSet::new(), notice: "",
        }, width, 812., 48., 34.)
    };
    for width in [320., 393., 768.] {
        for (page, target) in [
            (Page::Home, Page::Library), (Page::Search, Page::Library),
            (Page::Library, Page::Menu), (Page::Likes, Page::Menu),
            (Page::Menu, Page::Updates),
        ] {
            for build in [BUILD - 1, BUILD, BUILD + 1] {
                let view = draw(page.clone(), build, width);
                let nodes = view.fixed.iter().chain(&view.content);
                let dots: Vec<_> = nodes.clone().filter(|(_, item)| {
                    matches!(item, Item::Panel(0xff453aff, _, _))
                }).collect();
                assert_eq!(dots.len(), usize::from(build > BUILD), "{page:?}");
                if let Some((dot, _)) = dots.first() {
                    assert!(nodes.clone().any(|(f, item)| matches!(item,
                        Item::Tap(Action::Go(dest), title) if dest == &target
                            && title.contains("доступн") && intersects(*dot, *f))));
                }
            }
        }
        let current = draw(Page::Updates, BUILD, width);
        let mut renew = current.content.iter().filter_map(|(_, item)| match item {
            Item::Tap(Action::RenewLocal, title) => Some(title.as_str()),
            _ => None,
        });
        assert_eq!(renew.next(), Some("Обновить подпись"));
        assert_eq!(renew.next(), None);
        let available = draw(Page::Updates, BUILD + 1, width);
        assert!(available.content.iter().any(|(_, item)| matches!(item,
            Item::Tap(Action::InstallLocal, title) if title == "Обновить через Nightwell")));
    }
}

use nightwell_ios::{
    library::{Library, Track},
    ui::*,
};
use std::collections::HashSet;
fn build(page: Page, w: f64, h: f64, top: f64, bottom: f64) -> Scene {
    let mut db = Library::default();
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
    db.likes = ids.clone();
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
    if page.collection() {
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
            let mut interactive = screen.viewport;
            // Only the library scroll area continues under the dock, which receives taps first.
            if page == Page::Library {
                interactive[3] -= 72.
            }
            for (f, item) in &screen.fixed {
                assert!(
                    !controls(item) || !intersects(*f, interactive),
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
        [Page::Themes, Page::Customize, Page::Playback, Page::About]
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
            vec![Page::Themes, Page::Customize, Page::Playback, Page::About],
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
fn player_keeps_build_118_layout_with_synced_lyrics() {
    for (w, h, top, bottom) in [
        (375., 667., 24., 10.),
        (393., 852., 63., 34.),
        (430., 932., 63., 34.),
        (1024., 1366., 28., 21.),
    ] {
        let p = build(Page::Full, w, h, top, bottom);
        let frame = |test: fn(&Item) -> bool| p.content.iter().find(|(_, n)| test(n)).unwrap().0;
        let art = frame(|n| matches!(n, Item::Cover(..)));
        let line = frame(|n| matches!(n, Item::LiveLine));
        let title = frame(|n| matches!(n, Item::Text(_, 20., _, _, _)));
        let bar = frame(|n| matches!(n, Item::Tap(Action::Go(Page::Queue), _)));
        let play = frame(|n| matches!(n, Item::Tap(Action::Toggle, _)));
        let old_title = p.viewport[3] - 226. - 42. - 4.;
        let old_box = old_title - 14.;
        let old_side = (p.viewport[2] - 52.).min(old_box - 60.).min(510.) * 0.9;
        assert!((art[1] - (old_box - old_side - 60.) / 2.).abs() < 0.001);
        assert!((art[2] - old_side).abs() < 0.001);
        assert!((line[1] - art[1] - art[3] - 6.).abs() < 0.001);
        assert_eq!(title[1], old_title);
        assert!((play[1] - title[1] - 136.).abs() < 0.001);
        assert_eq!(bar[1], p.viewport[3] - 54.);
    }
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

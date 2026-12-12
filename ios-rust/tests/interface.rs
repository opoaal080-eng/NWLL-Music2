use nightwell_ios::{
    library::{Library, Track},
    ui::*,
};
use std::collections::HashSet;
fn build(page: Page, w: f64, h: f64, top: f64, bottom: f64) -> Scene {
    let mut db = Library::default();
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
        Item::Tap(..) | Item::Route | Item::Parameter(_) | Item::Timeline | Item::Input(..)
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
        Page::Queue,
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
            for (f, item) in &screen.fixed {
                assert!(
                    !controls(item) || !intersects(*f, screen.viewport),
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
fn swift_navigation_matches_reference(){
 let h=build(Page::Home,393.,852.,63.,34.);assert!(!h.fixed.iter().any(|(_,i)|matches!(i,Item::Tap(Action::Go(Page::Menu),_))));
 assert!(h.fixed.iter().any(|(f,i)|f[0]>300.&&matches!(i,Item::Tap(Action::Go(Page::Account),_))));
 let l=build(Page::Library,393.,852.,63.,34.);assert!(l.fixed.iter().any(|(f,i)|f[0]<50.&&matches!(i,Item::Tap(Action::Go(Page::Menu),_))));assert!(l.fixed.iter().any(|(f,i)|f[0]>300.&&matches!(i,Item::Tap(Action::Go(Page::Services),_))));
 let s=build(Page::Services,393.,852.,63.,34.);assert!(s.viewport[1]>400.);for p in [Page::Together,Page::Transfer,Page::Support]{assert!(s.content.iter().any(|(_,i)|matches!(i,Item::Tap(Action::Go(q),_) if q==&p)));}
 let p=build(Page::Account,393.,852.,63.,34.);assert!(!p.content.iter().any(|(_,i)|matches!(i,Item::Tap(Action::Go(Page::Transfer|Page::Together|Page::Support),_))));
}
#[test]
fn overlay_geometry_and_navigation_policy(){
    use nightwell_ios::ui::overlay_frame;
    for (w,h,top,bottom) in [(393.,852.,63.,34.),(320.,568.,24.,16.),(844.,390.,4.,10.)]{
        for page in [Page::Menu,Page::Themes,Page::Customize,Page::Playback,Page::About,Page::Services]{
            assert!(page.overlay());
            let frame=overlay_frame(&page,w,h,top,bottom).unwrap();
            let scene=build(page,w,h,top,bottom);
            assert!(frame[0]>0.&&frame[1]>0.&&frame[0]+frame[2]<w&&frame[1]+frame[3]<=h);
            assert!(scene.viewport[1]>=frame[1]);
            assert!(scene.viewport[1]+scene.viewport[3]<=frame[1]+frame[3]+0.001);
        }
        assert!(overlay_frame(&Page::Library,w,h,top,bottom).is_none());
        assert!(!Page::Account.overlay());
    }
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

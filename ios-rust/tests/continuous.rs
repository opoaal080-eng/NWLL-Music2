use nightwell_ios::{
    library::{Library, Track},
    preferences::{gain, room_code, widget_code, Slider},
    ui::*,
};

use std::collections::HashSet;
#[test]
fn all_track_views_reach_the_last_song_with_a_bounded_number_of_views() {
    let mut db = Library::default();
    let ids = db.merge(
        (0..2001)
            .map(|i| Track {
                id: i.to_string(),
                artist: "Артист".into(),
                title: format!("Трек {i}"),
                ..Default::default()
            })
            .collect(),
    );
    db.queue.start(&ids, 5, false);
    db.settings.depth = true;
    db.session.services.import.file = "import.csv".into();
    db.session.services.imported = ids.clone();
    assert_eq!(
        nightwell_ios::browse::project(&db, &Page::History, &ids, true, 0),
        ids
    );
    for page in [
        Page::Likes,
        Page::Downloads,
        Page::List("p".into()),
        Page::Artist("Артист".into()),
        Page::History,
        Page::Selection("d".into()),
        Page::Rule("s".into()),
        Page::Search,
        Page::Catalog,
        Page::Queue,
        Page::TransferList,
    ] {
        for mode in 0..if page.collection() { 3 } else { 1 } {
            db.settings.cards = mode > 0;
            db.session.browse.actions.selected = (mode == 2).then(HashSet::new);
            let model = Model {
                playback: &Default::default(),
                db: &db,
                page: &page,
                ids: &ids,
                offset: 0,
                query: "Артист",
                playing: false,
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
            let screen = scene(&model, 393., 852., 63., 34.);
            let (f, rows) = screen
                .content
                .iter()
                .find_map(|(f, n)| {
                    if let Item::Rows(rows) = n {
                        Some((*f, *rows))
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| panic!("{page:?}"));
            assert_eq!(rows.end, ids.len());
            assert_eq!(rows.first, if page == Page::Queue { 6 } else { 0 });
            assert_eq!(
                screen.content.iter().any(|(_, n)| matches!(n, Item::Deck)),
                page == Page::Queue
            );
            assert_eq!(rows.columns, if mode == 1 { 2 } else { 1 });
            if mode == 0 && page.compact_rows() {
                assert_eq!(rows.stride, 62.);
            }
            assert_eq!(rows.height(), f[3]);
            assert!(screen.height >= f[1] + f[3]);
            for i in rows.first..rows.end {
                let y = ((i - rows.first) / rows.columns) as f64 * rows.stride;
                let visible = rows.window(y, 500.);
                assert!(visible.contains(&i));
                assert_eq!((visible.start - rows.first) % rows.columns, 0);
                assert!(visible.len() < 55)
            }
            let first = rows.paint(&model, f, rows.window(0., 500.));
            let marks: Vec<_> = first
                .iter()
                .chain(&screen.content)
                .filter_map(|(f, n)| {
                    matches!(n, Item::TrackOutline(TrackState::Paused)).then_some(*f)
                })
                .collect();
            assert_eq!(marks.len(), 1, "{page:?} mode {mode}");
            if mode == 1 {
                assert_eq!(marks[0][2], marks[0][3]);
            }
            let max_offset = screen.height - screen.viewport[3];
            if !page.modal() {
                let glass = screen
                    .fixed
                    .iter()
                    .find(|(_, i)| matches!(i, Item::MiniPlayerOutline))
                    .unwrap()
                    .0;
                assert_eq!(screen.viewport[1] + screen.viewport[3], glass[1] + glass[3]);
                assert!(screen.viewport[1] + f[1] + f[3] - max_offset <= glass[1]);
            }
            let last = rows.window(max_offset - f[1], screen.viewport[3]);
            assert_eq!(last.end, ids.len());
            let painted = rows.paint(&model, f, last);
            assert!(!painted
                .iter()
                .any(|(_, n)| matches!(n, Item::TrackOutline(_))));
            assert!(
                painted.iter().any(|(frame, n)| {
                    let correct = if mode == 2 {
                        matches!(n,Item::Tap(Action::ToggleTrack(id),_) if id=="2000")
                    } else {
                        matches!(n, Item::Tap(Action::Play(2000), _))
                    };
                    correct
                        && frame[1] >= f[1] + f[3] - rows.stride
                        && frame[1] + frame[3] <= f[1] + f[3]
                }),
                "{page:?} mode {mode}"
            );
        }
    }
}
#[test]
fn player_settings_are_limited_and_persisted() {
    let mut db = Library::default();
    for (slider, val) in [
        (Slider::Level, 125.),
        (Slider::Buffer, 2.),
        (Slider::Band(0), -10.),
        (Slider::Fade, 5.4),
    ] {
        slider.set(&mut db.settings, val);
        slider.set(&mut db.settings, f32::NAN);
    }
    let restored: Library = serde_json::from_slice(&serde_json::to_vec(&db).unwrap()).unwrap();
    let s = &restored.settings;
    assert_eq!((s.leveling, s.buffer, s.bands[0], s.fade), (100, 8, -6, 5));
    assert_eq!(Slider::Buffer.label(s), "8 с");
    assert_eq!(gain(0.8, 0), 1.);
    assert_eq!(gain(0.01, 100), 1.);
    assert_eq!(gain(0.8, 100), 0.48);
}
#[test]
fn service_inputs_are_validated_and_duplicate_recordings_resolve_stably() {
    assert_eq!(
        widget_code("ab12-1234-ef56-1234").as_deref(),
        Some("AB121234EF561234")
    );
    assert_eq!(widget_code("bad"), None);
    let code = "012345678901234567890123";
    assert_eq!(
        room_code(&format!("nightwell://together/{code}")).as_deref(),
        Some(code)
    );
    assert_eq!(
        room_code(&format!("https://example.com/?together={code}")),
        None
    );
    let mut db = Library::default();
    db.merge(
        ["A", "B", "B"]
            .iter()
            .enumerate()
            .map(|(i, title)| Track {
                id: i.to_string(),
                artist: "Луна".into(),
                title: title.to_string(),
                ..Default::default()
            })
            .collect(),
    );
    use nightwell_ios::transfer::{prepare, Catalog, Mode};
    let index = Catalog::new(&db.tracks.into_values().collect::<Vec<_>>());
    let tracks = prepare("Artist,Title\nЛуна,A\nлуна,a\nЛуна,B").unwrap();
    let ids = tracks
        .iter()
        .filter_map(|t| index.find(t, Mode::Balanced, false).id)
        .collect::<Vec<_>>();
    assert_eq!(ids, ["0", "1"]);
}

#[test]
fn scrolling_reuses_overlapping_blocks_and_covers_the_last_partial_row() {
    for (columns, stride, first) in [(1, 62., 0), (1, 75., 6), (2, 229.5, 0)] {
        let rows = Rows {
            first,
            end: 2001,
            columns,
            stride,
        };
        let frame = [0., 123., 393., rows.height()];
        let mut previous = Vec::new();
        let mut created = 0;
        for row in 0..(rows.end - first).div_ceil(columns) {
            let top = row as f64 * stride;
            let visible = rows.window(top, 680.);
            let groups: Vec<_> = rows.blocks(visible.clone()).collect();
            assert_eq!(
                groups.iter().cloned().flatten().collect::<Vec<_>>(),
                visible.collect::<Vec<_>>()
            );
            let mut last_y = None;
            for group in &groups {
                let [_, y, _, h] = rows.block_frame(frame, group);
                if let Some(last) = last_y {
                    assert_eq!(last, y);
                }
                last_y = Some(y + h);
                if !previous.contains(group) {
                    created += group.len();
                }
            }
            assert!(last_y.unwrap() >= frame[1] + (top + 680.).min(rows.height()));
            previous = groups;
        }
        assert_eq!(created, rows.end - first);
    }
}

#[test]
fn rhythm_queue_keeps_real_history_across_refills_and_replay() {
    use nightwell_ios::wave::{Refill, RefillResult};
    let mut db = Library::default();
    let track = |i: usize| Track {
        id: i.to_string(),
        title: format!("Трек {i}"),
        artist: format!("Артист {i}"),
        ..Default::default()
    };
    let ids = db.merge((0..6).map(track).collect());
    db.queue.start(&ids, 1, true);
    assert!(db.queue.wave_history().is_empty());
    db.queue.select(4);
    let mut refill = Refill::default();
    let (generation, _) = refill.request(&db, 12).unwrap();
    assert!(db.queue.advance(true, 0));
    assert_eq!(
        refill.receive(&mut db, generation, vec![track(8)], 13),
        RefillResult::Added
    );
    assert_eq!(db.queue.wave_history(), [1, 4]);
    assert_eq!(db.queue.from_current(), ["5", "8"]);
    db.queue.select(4);
    assert_eq!(db.queue.wave_history(), [1]);
    assert_eq!(db.queue.from_current(), ["4", "5", "8"]);
    assert!(db.queue.wave);
    db.queue.start(&ids, 3, true);
    assert!(db.queue.wave_history().is_empty());
    db.queue.start(&ids, 0, false);
    db.queue.advance(true, 0);
    assert!(db.queue.wave_history().is_empty());
}

#[test]
fn long_rhythm_history_and_next_rows_are_independent_and_replay_original_indices() {
    let mut db = Library::default();
    let ids = db.merge(
        (0..240)
            .map(|i| Track {
                id: i.to_string(),
                title: format!("Трек {i}"),
                ..Default::default()
            })
            .collect(),
    );
    db.queue.start(&ids, 0, true);
    for i in (2..=140).step_by(2) {
        db.queue.select(i);
    }
    db.session.browse.actions.editing_queue = true;
    let m = Model {
        db: &db,
        ids: &db.queue.ids,
        page: &Page::Queue,
        playback: &Default::default(),
        playing: true,
        connected: true,
        signed_in: true,
        downloading: &HashSet::new(),
        offset: 0,
        query: "",
        email: "",
        challenge: false,
        busy: false,
        notice: "",
        wave_loading: false,
        minutes: None,
    };
    let s = scene(&m, 393., 852., 63., 34.);
    let (f, rows, map) = s
        .content
        .iter()
        .find_map(|(f, item)| match item {
            Item::PlayedRows(rows, map) => Some((*f, *rows, map)),
            _ => None,
        })
        .unwrap();
    assert_eq!(map.len(), 70);
    assert_eq!((map[0], map[69]), (0, 138));
    assert!(s
        .content
        .iter()
        .any(|(_, i)| matches!(i, Item::Rows(r) if r.first==141 && r.end==240)));
    let y = s.queue_focus.unwrap();
    let current = s
        .content
        .iter()
        .find(|(_, i)| matches!(i, Item::TrackOutline(_)))
        .unwrap()
        .0;
    assert!(current[1] > y && current[1] + current[3] < y + s.viewport[3]);
    let nodes = rows.paint_mapped(&m, f, rows.window(y - f[1], s.viewport[3]), Some(map));
    assert!(nodes
        .iter()
        .any(|(_, i)| matches!(i, Item::Tap(Action::Play(138), _))));
    assert!(!nodes.iter().any(|(_, i)| matches!(
        i,
        Item::TrackOutline(_) | Item::Tap(Action::MoveNext(..) | Action::Remove(..), _)
    )));
}

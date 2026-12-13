use nightwell_ios::{library::Track, transfer::*};
use serde_json::Value;
#[test]
fn swift_parity() {
    let model: Value = serde_json::from_str(include_str!(
        "../../scripts/fixtures/transfer-model-v2.json"
    ))
    .unwrap();
    for v in model["parity"].as_array().unwrap() {
        let features = serde_json::from_value(v["features"].clone()).unwrap();
        assert!((predict(&features) - v["probability"].as_f64().unwrap()).abs() < 1e-6);
    }
}
#[test]
fn swift_recall() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../../scripts/fixtures/transfer-recall.json")).unwrap();
    let mut failed = vec![];
    for mut v in cases {
        let rows: Vec<Track> = serde_json::from_value(v["candidates"].take()).unwrap();
        v["query"]["id"] = "".into();
        let q: Track = serde_json::from_value(v["query"].take()).unwrap();
        let mode = match v["mode"].as_str() {
            Some("safe") => Mode::Safe,
            Some("balanced") => Mode::Balanced,
            _ => Mode::Wide,
        };
        let hit = Catalog::new(&rows).find(&q, mode, true);
        if hit.id.as_deref() != v["expected"].as_str() {
            failed.push((v["name"].clone(), hit))
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

use nightwell_ios::api::{Job, Request};
use serde_json::json;
#[test]
fn inputs_keep_distinct_recordings_and_reject_bad_rows() {
    let rows=prepare("\u{feff}Artist Name(s);Track Name;Duration (ms);ISRC\r\n\"Artist, Other\";\"Song; name\";203500;US-ABC-22-00001\r\nOther;Song;200;USABC2200001\r\n\"Artist, Other\";\"Song; name\";204000;USABC2200002").unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].duration, Some(203.5));
    let spotify=prepare(r#"{"items":[{"track":{"artists":[{"name":"А"},"Б"],"name":"Название","version":"Live","durationMs":152000,"external_ids":{"isrc":"gbabc2400031"}}}]}"#).unwrap();
    assert_eq!(spotify[0].artist, "А, Б");
    assert_eq!(spotify[0].title, "Название (Live)");
    assert_eq!(spotify[0].metadata["isrc"], "GBABC2400031");
    assert_eq!(prepare("А — Песня.mp3\nа - песня").unwrap().len(), 1);
    assert!(prepare("Artist,Title\nno title").is_err());
    assert!(prepare(&"A - B\n".repeat(1001)).is_err());
}
#[test]
fn account_catalog_delta_commit_and_manual_repair() {
    let mut cache = Cache::default();
    let page = json!({"schema":2,"full":false,"revision":"b","tracks":[{"id":"new","title":"Песня","artist":"Кино"}],"removed":["old"]});
    assert!(cache.update(page.clone()).is_err());
    cache.update(json!({"schema":2,"full":true,"revision":"a","tracks":[{"id":"old","title":"Title","artist":"Artist"}],"removed":[]})).unwrap();
    cache.update(page).unwrap();
    assert_eq!(cache.tracks.len(), 1);
    assert_eq!(cache.manual("Kino Песня")[0].id, "new");
    let mut d = Draft {
        name: " Тест ".into(),
        request_id: "same".into(),
        items: vec![Item::default(); 4],
        ..Default::default()
    };
    for (i, id) in ["y", "x", "y"].iter().enumerate() {
        assert!(d.choose(i, id))
    }
    let body = d.commit().unwrap();
    assert_eq!(
        body,
        json!({"name":"Тест","request_id":"same","track_ids":["y","x"]})
    );
    let mut recovered: Draft = serde_json::from_slice(&serde_json::to_vec(&d).unwrap()).unwrap();
    assert!(!recovered.choose(3, "late"));
    assert_eq!(recovered.commit().unwrap(), body);
    let request = Request::new(Job::Import(1, Task::Commit), body);
    assert_eq!(request.method, "POST");
    assert!(!request.retry(503, 0));
    assert!(request.path.ends_with("/api/v2/transfer/commit"));
    recovered
        .confirm(json!({"id":"p","track_ids":["x"],"rejected":["y"]}))
        .unwrap();
    assert_eq!(recovered.ids(), ["x"]);
    assert!(recovered.choose(0, "z"));
    assert!(recovered.saved.contains("z"));
    assert!(recovered.commit().is_err());
    let mut d = Draft {
        items: vec![Item::default(); 14],
        ..Default::default()
    };
    d.items[0].skipped = true;
    d.items[2].hit.ambiguous = true;
    let first = d.batch();
    assert_eq!(first.len(), 10);
    assert!(!first.contains(&0) && !first.contains(&2));
    for i in first {
        d.items[i].attempted = true
    }
    assert_eq!(d.batch(), [12, 13]);
}
#[test]
fn catalog_worker_never_uploads_source() {
    use worker::{Event, Work, Worker};
    let dir = std::env::temp_dir().join(format!("nw-test-transfer-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("catalog.json");
    for rev in ["", "a"] {
        let w = Worker::start(
            file.clone(),
            Work::Match(Draft::default(), prepare("Кино — Песня").unwrap()),
        );
        loop {
            match w
                .events
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
            {
                Event::Request(task, tx) => {
                    assert_eq!(task, Task::Catalog(rev.into()));
                    tx.send((200,json!({"schema":2,"full":rev.is_empty(),"revision":"a","tracks":[{"id":"song","artist":"Кино","title":"Песня"}],"removed":[]}))).unwrap()
                }
                Event::Matched(d, tracks) => {
                    assert_eq!(d.ids(), ["song"]);
                    assert_eq!(tracks.len(), 1);
                    break;
                }
                Event::Progress(_) => {}
                _ => panic!(),
            }
        }
    }
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
#[test]
fn remote_fallback_and_pending_primary() {
    use remote::*;
    use std::cell::RefCell;
    struct Mock(RefCell<Vec<&'static str>>, bool);
    impl Source for Mock {
        fn pause(&self, s: f64) -> bool {
            assert!((1.0..=4.0).contains(&s));
            true
        }
        fn fetch(&self, task: Task) -> Option<Page> {
            let Task::Search(provider, _) = task else {
                panic!()
            };
            let mut calls = self.0.borrow_mut();
            calls.push(provider);
            let mut t = prepare("Кино — Звезда").unwrap().remove(0);
            t.id = "x".into();
            if provider == "soundcloud" && (self.1 || calls.len() == 1) {
                return Some(Page {
                    pending: !self.1,
                    delay: Some(70.),
                    ..Default::default()
                });
            }
            Some(Page {
                tracks: vec![t],
                pending: provider == "soundcloud",
                ..Default::default()
            })
        }
    }
    for fallback in [false, true] {
        let mut item = Item {
            original: prepare("Кино — Звезда").unwrap().remove(0),
            ..Default::default()
        };
        let options = queries(&item.original, Mode::Wide);
        assert!(options.contains(&"kino zvezda".to_owned()));
        let s = Mock(RefCell::new(vec![]), fallback);
        let t = Providers::default()
            .search(&s, &mut item, Mode::Wide, true)
            .unwrap();
        assert_eq!(t.id, "x");
        assert!(item.attempted);
        assert_eq!(
            *s.0.borrow(),
            ["soundcloud", if fallback { "audius" } else { "soundcloud" }]
        );
    }
}

#[test]
fn missing_share_includes_only_unmatched_items_in_file_order() {
    let mut draft = nightwell_ios::transfer::Draft::default();
    for title in ["Один", "Два", "Три"] {
        let mut item = nightwell_ios::transfer::Item::default();
        item.original.title = title.into();
        item.original.artist = "Группа".into();
        if title == "Два" {
            item.hit.id = Some("match".into())
        }
        draft.items.push(item);
    }
    assert_eq!(draft.missing_text(), "Группа — Один\nГруппа — Три");
}

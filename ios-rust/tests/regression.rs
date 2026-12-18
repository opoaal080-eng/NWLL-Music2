use nightwell_ios::{api::*, dsp::*, library::*, nwz::Reader, playback::*, search::*, wave};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, io::Cursor};
fn track(id: &str, title: &str, artist: &str) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        artist: artist.into(),
        ..Default::default()
    }
}
fn ids(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}
#[test]
fn manual_requests_keep_current_and_source_order() {
    let mut q = Queue::default();
    q.start(&ids(&["a", "b", "c", "d", "e"]), 2, false);
    assert!(q.insert("a", false));
    assert!(q.insert("e", false));
    assert!(q.insert("new", true));
    assert_eq!(q.current(), Some("c"));
    assert_eq!(q.ids, ["b", "c", "new", "a", "e", "d"]);
    q.remove(1);
    q.remove(3);
    assert_eq!(q.manual, HashSet::from(["e".into(), "new".into()]));
    q.shuffle = true;
    assert!(q.advance(false, 4));
    assert_eq!(q.current(), Some("new"));
    q.advance(false, 9);
    assert_eq!(q.current(), Some("e"));
    assert!(q.manual.is_empty());
}
#[test]
fn long_queue_keeps_all_tracks_and_manual_additions() {
    let mut q = Queue::default();
    assert!(!q.insert("x", false));
    let list: Vec<_> = (0..2000).map(|i| i.to_string()).collect();
    q.start(&list, 1020, false);
    assert_eq!(q.current(), Some("1020"));
    assert_eq!(q.ids, list);
    assert!(q.insert("x", false));
    assert!(q.insert("500", false));
    assert!(q.ids.contains(&"1021".to_string()));
    assert!(q.insert("1000", false));
    assert_eq!(q.current(), Some("1020"));
    assert!(!q.insert("1020", false));
}
#[test]
fn repeat_and_wave() {
    let mut q = Queue::default();
    q.start(&ids(&["a", "b"]), 0, false);
    q.repeat = 2;
    assert!(q.advance(true, 0));
    assert_eq!(q.index, 0);
    assert!(q.advance(false, 0));
    assert_eq!(q.index, 1);
    q.repeat = 1;
    assert!(q.advance(true, 0));
    assert_eq!(q.index, 0);
    q.wave = true;
    q.select(1);
    assert!(!q.advance(true, 0));
}
#[test]
fn recovery_has_bounded_budget() {
    let mut r = Recovery::default();
    for delay in [1, 2, 4] {
        assert!(r.schedule(100));
        assert!(r.schedule(101));
        assert!(!r.ready(100));
        assert!(r.ready(100 + delay));
        assert!(!r.ready(105))
    }
    assert!(!r.schedule(108))
}
#[test]
fn invalid_progress() {
    assert_eq!(clock(f64::INFINITY), "0:00");
    assert_eq!(clock(187.2), "3:07");
    assert_eq!(fraction(120., 100.), 1.);
    assert_eq!(fraction(f64::NAN, 0.), 0.)
}
#[test]
fn search_language_and_coverage() {
    assert_eq!(key("Ёж & МУЗЫКА"), "ezh muzyka");
    assert_eq!(key("Bеyoncé"), "beyonce");
    assert!(Query::new("ghbdtn").score("Привет", "") > 0);
    assert_eq!(Query::new("artist other").score("Different", "Artist"), 0);
    let q = Query::new("Звезда");
    assert!(q.score("Звезда", "Кино") > q.score("Звезда (Live)", "Кино"));
    assert_eq!(Query::new("кино зве").score("Звезда", "Кино"), 7500);
}
#[test]
fn ranking_dedup_and_priority() {
    let tracks = [
        track("a", "Sun", "A"),
        track("a", "Sun", "A"),
        track("b", "Sun", "B"),
        track("c", "Sun", "C"),
    ];
    assert_eq!(
        Query::new("Sun").ordered(
            tracks.iter(),
            &["b".into()].into(),
            &[("c".into(), 0)].into(),
            2
        ),
        ["c", "b"]
    );
}
#[test]
fn stale_likes_do_not_override_local_changes() {
    let mut db = Library::default();
    db.favorite("x".into(), true);
    db.favorite("z".into(), false);
    db.sync_likes(ids(&["z", "y", "y"]));
    assert_eq!(db.likes, ["x", "y"]);
}
#[test]
fn resume_scoped_by_account_and_server() {
    let root = std::env::temp_dir().join(format!("nw-test-{}", std::process::id()));
    let dir = scoped(&root, ORIGIN, "a");
    fs::create_dir_all(&dir).unwrap();
    let mut db = Library::default();
    db.queue.start(&ids(&["first", "second"]), 1, false);
    db.queue.position = 87.5;
    db.queue.repeat = 2;
    db.queue.shuffle = true;
    db.downloads = ids(&["x", "missing"]);
    atomic(&audio(&dir, "x"), b"data").unwrap();
    db.save(&dir).unwrap();
    let restored = Library::load(&dir).unwrap();
    assert_eq!(restored.queue.current(), Some("second"));
    assert_eq!(restored.queue.position, 87.5);
    assert_eq!(restored.queue.repeat, 2);
    assert!(restored.queue.shuffle);
    assert_eq!(restored.downloads, ["x"]);
    assert!(Library::load(&scoped(&root, ORIGIN, "b")).is_err());
    assert_ne!(dir, scoped(&root, "other", "a"));
    assert_eq!(audio(&dir, "../../x").parent(), Some(dir.as_path()));
    fs::remove_dir_all(root).unwrap()
}
#[test]
fn recommendation_diversity_and_source() {
    let mut backup = track("other", "Song", "A");
    backup.source = Some("audius".into());
    let list = [
        backup,
        track("a", "Song", "A"),
        track("b", "Else", "A"),
        track("c", "Title", "B"),
    ];
    let p = Profile::default();
    assert_eq!(p.arrange(&list, "", 0), ["a", "c", "b"]);
}
#[test]
fn early_skips_cooldown() {
    let mut p = Profile::default();
    let t = track("id", "Song", "Artist");
    p.learn(&t, 5., true, true, 10);
    p.learn(&t, 6., true, true, 12);
    assert!(p.blocked("id", 13));
    assert!(!p.blocked("id", 11));
    assert!(!p.blocked("id", 12 + 48 * 3600));
    assert!(!p.blocked("id", 12 + 7 * 86400));
}
#[test]
fn wave_validation() {
    let mut s = wave::Settings::default();
    s.cycle(0);
    s.cycle(1);
    s.cycle(1);
    for _ in 0..3 {
        s.cycle(2)
    }
    assert_eq!(
        s.query(),
        "character=discover&mood=calm&language=instrumental"
    );
    let bad: wave::Settings = serde_json::from_str("[90,99,66]").unwrap();
    assert_eq!(bad.query(), wave::Settings::default().query());
}
#[test]
fn lyrics_line_boundaries() {
    let l: Lyrics =
        serde_json::from_value(json!({"lines":[{"time":1,"text":"a"},{"time":3,"text":"b"}]}))
            .unwrap();
    assert_eq!(l.current(0.), None);
    assert_eq!(l.current(2.), Some("a"));
    assert_eq!(l.current(3.), Some("b"));
}
#[test]
fn network_read_only_retry() {
    let read = Request::new(Job::Search("a & б".into()), json!(null));
    assert!(read.path.ends_with("?q=a%20%26%20%D0%B1"));
    assert!(read.retry(503, 1));
    assert!(!read.retry(503, 2));
    assert!(!read.retry(401, 0));
    for job in [
        Job::Auth(false),
        Job::Logout,
        Job::Like("a".into(), false),
        Job::Register,
    ] {
        assert!(!Request::new(job, json!({})).retry(503, 0))
    }
    assert_eq!(delay(2, 0., true), 6.);
    assert_eq!(delay(7, 999., false), 300.);
    assert_eq!(delay(7, f64::NAN, false), 60.)
}
fn nwz(data: &[u8]) -> Vec<u8> {
    let mut out = b"NWZ1".to_vec();
    out.extend((data.len() as u32).to_le_bytes());
    let chunks = data.chunks(262144);
    out.extend((chunks.len() as u32).to_le_bytes());
    for chunk in chunks {
        out.extend((chunk.len() as u32).to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend(Sha256::digest(chunk))
    }
    out.extend(data);
    out
}
#[test]
fn nwz_partial_reads_and_integrity() {
    let data: Vec<_> = (0..270000).map(|i| i as u8).collect();
    let mut file = nwz(&data);
    let mut reader = Reader::open(Cursor::new(&file)).unwrap();
    assert_eq!(reader.range(262140, 10).unwrap(), data[262140..262150]);
    assert!(reader.range(1, usize::MAX).is_err());
    *file.last_mut().unwrap() ^= 1;
    let mut bad = Reader::open(Cursor::new(&file)).unwrap();
    assert!(bad.range(269999, 1).is_err());
    file.push(0);
    assert!(Reader::open(Cursor::new(file)).is_err());
}
#[test]
fn eq_bass_and_stereo() {
    let rms = |hz: f64| {
        let mut eq = Eq::default();
        eq.prepare(48000., 2, [6., 0., 0., 0., 0.], 60., 0.);
        let mut power = 0.;
        for i in 0..48000 {
            let input = 0.1 * (std::f64::consts::TAU * hz * i as f64 / 48000.).sin();
            let y = eq.sample(input, 0);
            assert_eq!(eq.sample(0., 1), 0.);
            if i > 24000 {
                power += y * y
            }
        }
        eq.prepare(48000., 2, [6.; 5], 60., 61.);
        assert_eq!(eq.sample(0.25, 0), 0.25);
        (power / 23999.).sqrt()
    };
    assert!(rms(60.) > rms(1000.) * 1.7)
}
#[test]
fn room_has_bounded_independent_channels() {
    let mut room = Room::default();
    room.configure(8000., 2);
    room.set(70.);
    room.sample(1., 0);
    let mut echo = false;
    for _ in 0..2000 {
        let s = room.sample(0., 0);
        assert!(s.abs() <= 1.);
        echo |= s != 0.;
        assert_eq!(room.sample(0., 1), 0.)
    }
    assert!(echo)
}
#[test]
fn envelope_accepts_short_buffers() {
    let mut env = Envelope::analyze(&[0.5; 16000], 8000., 2).unwrap();
    assert_eq!(env.rms, Some(0.5));
    env.levels = vec![0.2, 0.6];
    assert!((env.level(0.9, true) - 0.6).abs() < 0.0001);
    env.fps = f64::INFINITY;
    assert_eq!(env.level(0.1, true), 0.);
}
#[test]
fn strong_literal_stops_provider_polling() {
    assert!(variants("ghbdtn").contains(&"привет".into()));
    let mut p = Plan::new("грустный дэнс");
    let step = p.next(0.).unwrap();
    assert_eq!(step.provider, "soundcloud");
    p.received(step.priority, ids(&["a"]), true, false, None, 0.);
    assert!(p.next(0.).is_none());
}
#[test]
fn pending_retains_rows_and_reserves_backup() {
    let mut p = Plan::new("привет");
    let mut calls = 0;
    let mut backup = false;
    while let Some(step) = p.next(0.) {
        backup |= step.provider == "audius";
        assert!(step.wait <= 4.);
        p.received(
            step.priority,
            if calls == 0 { ids(&["a"]) } else { vec![] },
            false,
            true,
            Some(12.),
            0.,
        );
        calls += 1;
        assert!(calls <= 12);
    }
    assert!(backup);
    assert_eq!(p.results(), ["a"]);
}
#[test]
fn checkpoint_only_applies_to_matching_track() {
    let root = std::env::temp_dir().join(format!("nw-checkpoint-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let mut db = Library::default();
    db.queue.start(&ids(&["a", "b"]), 0, false);
    db.save(&root).unwrap();
    db.queue.position = 65.;
    db.checkpoint(&root).unwrap();
    assert_eq!(Library::load(&root).unwrap().queue.position, 65.);
    db.queue.select(1);
    db.queue.position = 40.;
    db.checkpoint(&root).unwrap();
    assert_eq!(Library::load(&root).unwrap().queue.position, 0.);
    fs::remove_dir_all(root).unwrap()
}
#[test]
fn legacy_acoustic_profile_preserves_transport() {
    let s = SoundProfile {
        bands: [2., -1.5, 1., 2.5, 2.],
        speed: 1.25,
        volume: 0.75,
        pitch: f64::NAN,
        ..Default::default()
    }
    .safe();
    assert_eq!(s.bands, [0.; 5]);
    assert_eq!(s.acoustic_mix, Some(45.));
    assert_eq!(s.speed, 1.25);
    assert_eq!(s.volume, 0.75);
    assert_eq!(s.pitch, 0.);
}

#[test]
fn mini_progress_switches_from_loading_to_playback() {
    assert_eq!(mini_progress(20., 0., Some(5.)), (0.22, true));
    assert_eq!(mini_progress(20., 100., Some(0.5)), (0.22, true));
    assert_eq!(mini_progress(20., 100., Some(f64::NAN)), (0.22, true));
    assert_eq!(mini_progress(20., 100., Some(1.)), (0.01, false));
    assert_eq!(mini_progress(20., 100., Some(120.)), (1., false));
    assert_eq!(mini_progress(20., 100., None), (0.2, false));
}

#[test]
fn prepared_tracks_preserve_playlist_metadata_and_artist_attribution() {
    let source = json!({"tracks":[{"id":"a","artist":"Artist","title":"Song.mp3"}],
        "playlist_order_version":52,"search_pending":true});
    for job in [
        Job::Tracks,
        Job::Artist("Artist".into()),
        Job::Search("song".into()),
        Job::Playlist("p".into()),
    ] {
        let mut reply = source.clone();
        let rows = job.take_tracks(&mut reply).unwrap();
        assert_eq!(rows[0].metadata["_artist_attribution_version"], 4);
        let mut a = Library::default();
        let mut b = Library::default();
        a.merge(rows);
        b.merge(serde_json::from_value(source["tracks"].clone()).unwrap());
        assert_eq!(a.tracks["a"].display(), b.tracks["a"].display());
        assert_eq!(reply["playlist_order_version"], 52);
        assert_eq!(reply["search_pending"], true);
    }
    let mut reply = source.clone();
    assert!(Job::Daily.take_tracks(&mut reply).is_none());
    assert_eq!(reply, source);
}

use nightwell_ios::{library::Track, playback::Queue, stream::*};
use std::time::{Duration, Instant};

fn queue() -> Queue {
    Queue {
        ids: ["a", "b", "c", "d"].map(String::from).to_vec(),
        position: 95.,
        ..Default::default()
    }
}
#[test]
fn fallback_uses_each_route_once_and_never_targets_a_local_file() {
    let mut at = Some(Route::High);
    let mut urls = vec![];
    while let Some(route) = at {
        assert!(route.url("local_example").is_none());
        assert!(route.url("").is_none());
        let url = route.url("a/b ?").unwrap();
        assert!(url.starts_with("https://music.nightwell.fun/api/"));
        assert!(url.contains("a%2Fb%20%3F"));
        urls.push(url);
        at = route.fallback();
        assert!(urls.len() <= 4)
    }
    assert!(urls[0].ends_with("?quality=high&format=hls"));
    assert!(urls[1].ends_with("?cache=1&format=file"));
    assert!(urls[2].ends_with("?cache=1&format=hls"));
    assert!(urls[3].ends_with("?cache=1"));
    assert!(Route::Economy.url("1").unwrap().contains("quality=economy"));
}
#[test]
fn quality_requires_supported_track_and_server() {
    let mut track = Track {
        source: Some("SoundCloud".into()),
        ..Default::default()
    };
    for (quality, route) in [Route::File, Route::Economy, Route::High, Route::High]
        .into_iter()
        .enumerate()
    {
        assert_eq!(Route::first(Some(&track), quality, true), route);
        assert_eq!(Route::first(Some(&track), quality, false), Route::File);
        assert_eq!(Route::first(None, quality, true), Route::File);
    }
    track.source = Some("Audius".into());
    assert_eq!(Route::first(Some(&track), 1, true), Route::File);
    track
        .metadata
        .insert("source_url".into(), "https://soundcloud.com/track".into());
    assert_eq!(Route::first(Some(&track), 1, true), Route::Economy);
}
#[test]
fn transient_errors_require_the_correct_domain_and_code() {
    for code in [-1001, -1003, -1004, -1005, -1006, -1009, -1018, -1020] {
        assert!(transient("NSURLErrorDomain", code));
        assert!(!transient("AVFoundationErrorDomain", code));
    }
    for code in [-999, -1200, 403, 404] {
        assert!(!transient("NSURLErrorDomain", code))
    }
}
#[test]
fn buffer_follows_measured_bandwidth_and_respects_user_settings() {
    for (ratio, seconds) in [(0., 0), (1.99, 8), (2., 6), (3.99, 6), (4., 4), (8., 4)] {
        assert_eq!(target_buffer(0, false, ratio * 100., 100.), seconds);
        assert_eq!(target_buffer(0, true, ratio, 1.), 8);
        for manual in [4, 8, 12] {
            assert_eq!(target_buffer(manual, true, ratio, 1.), manual);
        }
    }
    for invalid in [0., -1., f64::INFINITY, f64::NAN] {
        assert_eq!(target_buffer(0, false, invalid, 1.), 0);
        assert_eq!(target_buffer(0, false, 1., invalid), 0);
    }
}
#[test]
fn discontinuities_do_not_count_toward_available_audio() {
    assert_eq!(ahead(15., 10., 20.), 15.);
    assert_eq!(ahead(15., 15.25, 8.), 8.25);
    assert_eq!(ahead(15., 15.26, 20.), 0.);
    assert_eq!(ahead(15., 5., 4.), 0.);
    assert_eq!(ahead(15., f64::NAN, 4.), 0.);
    assert_eq!(ahead(f64::INFINITY, 0., 4.), 0.);
    assert_eq!(ahead(15., 5., f64::INFINITY), 0.);
}
fn timeline() -> impl Fn(u64) -> Instant {
    let base = Instant::now();
    move |n| base + Duration::from_secs(n)
}
#[test]
fn startup_requires_actual_buffer_growth_and_has_a_hard_deadline() {
    let at = timeline();
    let mut m = Monitor::default();
    assert_eq!(m.poll(at(0), false, 0.), State::Loading);
    assert_eq!(m.poll(at(2), false, 0.), State::Buffering);
    assert_eq!(m.poll(at(30), false, 0.2), State::Timeout);
    m.reset_wait();
    m.poll(at(60), false, 0.);
    assert_eq!(m.poll(at(90), false, 1.), State::Buffering);
    assert_eq!(m.poll(at(100), false, 1.1), State::Timeout);
    m.reset_wait();
    m.poll(at(101), false, 0.);
    for n in [30, 40, 50] {
        assert_eq!(m.poll(at(101 + n), false, n as f64), State::Buffering)
    }
    assert_eq!(m.poll(at(161), false, 60.), State::Timeout);
}
#[test]
fn user_pause_resets_waiting_and_stalls_are_bounded_after_startup() {
    let at = timeline();
    let mut m = Monitor::default();
    m.poll(at(0), false, 0.);
    m.reset_wait();
    assert_eq!(m.poll(at(200), false, 0.), State::Loading);
    assert_eq!(m.poll(at(201), true, 1.), State::Playing);
    m.poll(at(202), false, 0.);
    assert!(!m.stalled);
    assert_eq!(m.poll(at(204), false, 0.), State::Buffering);
    assert!(m.stalled);
    assert_eq!(m.poll(at(205), true, 0.), State::Playing);
    m.poll(at(211), false, 0.);
    assert_eq!(m.poll(at(241), false, 20.), State::Timeout);
}
#[test]
fn preparation_follows_same_destination_as_cover_swipe_and_auto_advance() {
    let mut q = queue();
    q.shuffle = true;
    q.smart_shuffle = true;
    for seed in 0..10 {
        let next = upcoming(&q, seed, 100.).unwrap();
        let preview = *q.swipe_pages(seed).last().unwrap();
        assert_eq!(q.ids[preview], next);
        let mut copy = q.clone();
        assert!(copy.advance(true, seed));
        assert_eq!(copy.current(), Some(next));
    }
    q.insert("added", true);
    assert_eq!(upcoming(&q, 77, 100.), Some("added"));
    q.remove(1);
    assert_ne!(upcoming(&q, 77, 100.), Some("added"));
}
#[test]
fn manual_next_can_be_prepared_early_during_repeats_and_offline() {
    let mut q = queue();
    for duration in [0., f64::NAN, f64::INFINITY, 80.] {
        assert!(upcoming(&q, 0, duration).is_none())
    }
    q.position = 0.;
    assert!(upcoming(&q, 0, 600.).is_none());
    q.position = 0.25;
    assert_eq!(upcoming(&q, 0, 600.), Some("b"));
    q.repeat = 2;
    assert_eq!(upcoming(&q, 0, 100.), Some("b"));
    q.repeat = 0;
    q.remaining = 2;
    assert_eq!(upcoming(&q, 0, 100.), Some("b"));
    let mut automatic = q.clone();
    assert!(automatic.advance(true, 0));
    assert_eq!(automatic.current(), Some("a"));
    q.remaining = 1;
    q.insert("local_secret", true);
    assert_eq!(upcoming(&q, 0, 100.), Some("local_secret"));
    q.index = q.ids.len() - 1;
    q.repeat = 1;
    assert_eq!(upcoming(&q, 0, 100.), Some("a"));
    q.wave = true;
    assert!(upcoming(&q, 0, 100.).is_none());
}
#[test]
fn warm_player_is_bound_to_session_url_preference_and_lifetime() {
    let key = Preparation {
        url: Route::File.url("a").unwrap(),
        epoch: 9,
        buffer: 4,
    };
    assert!(key.reusable(&key, Duration::from_secs(44)));
    assert!(!key.reusable(&key, Duration::from_secs(45)));
    for changed in [
        Preparation {
            epoch: 10,
            ..key.clone()
        },
        Preparation {
            buffer: 12,
            ..key.clone()
        },
        Preparation {
            url: Route::File.url("b").unwrap(),
            ..key.clone()
        },
        Preparation {
            url: Route::Hls.url("a").unwrap(),
            ..key.clone()
        },
    ] {
        assert!(!key.reusable(&changed, Duration::ZERO));
    }
}

#[test]
fn short_buffer_and_a_complete_tail_can_start_preparation() {
    assert!(!can_prepare(3., 25., 4));
    assert!(can_prepare(4., 25., 4));
    assert!(!can_prepare(5., 25., 0));
    assert!(can_prepare(8., 25., 0));
    assert!(can_prepare(2., 2., 12));
    assert!(!can_prepare(0., 0.1, 8));
    assert!(can_prepare(f64::INFINITY, 20., 0));
}
#[test]
fn replacement_player_cannot_erase_the_playhead_before_seek_completes() {
    assert!(!reached(0., 57., 240.));
    assert!(!reached(f64::NAN, 57., 240.));
    assert!(!reached(1., 57., f64::NAN));
    assert!(reached(56.9, 57., 240.));
    assert!(reached(57.5, 57., f64::NAN));
    assert!(reached(55., 57., 55.));
}

#[test]
fn diagnostics_keep_only_codes_and_the_last_error_per_route() {
    let mut d = Diagnostics::default();
    assert!(d.summary().is_none());
    d.record(Route::File, 401, "ignored", 4);
    d.record(Route::Hls, 0, "https://host/path?token=secret", -1009);
    d.record(Route::Legacy, 0, "AVFoundationErrorDomain", -11800);
    d.record(Route::File, 503, "ignored", 5);
    let s = d.summary().unwrap();
    assert_eq!(s.lines().count(), 3);
    assert!(s.contains("HTTP 503") && s.contains("AVFoundationErrorDomain -11800"));
    assert!(!s.contains("secret") && !s.contains("401"));
}

#[test]
fn timeline_shows_only_the_contiguous_loaded_endpoint() {
    let end = 35. + ahead(35., 30., 17.5);
    let status = BufferDisplay::new(35., 100., end, false);
    assert_eq!(status.fraction, 0.475);
    assert!(!status.show_shimmer());
    assert!(!BufferDisplay::new(35., 100., end, true).show_shimmer());
    assert_eq!(BufferDisplay::new(97., 100., 110., false).fraction, 1.);
    assert_eq!(BufferDisplay::new(70., 100., end, false).fraction, 0.);
    assert_eq!(ahead(35., 60., 20.), 0.);
}

#[test]
fn startup_and_unknown_duration_never_display_made_up_progress() {
    for end in [0., f64::NAN, f64::INFINITY] {
        let preparing = BufferDisplay::new(12., 120., end, true);
        assert_eq!(preparing.fraction, 0.);
        assert!(preparing.show_shimmer());
    }
    let unknown = BufferDisplay::new(12., 0., 17., true);
    assert_eq!(unknown.fraction, 0.);
    assert!(unknown.show_shimmer());
    assert!(!BufferDisplay::default().show_shimmer());
}

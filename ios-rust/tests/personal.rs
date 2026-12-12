use nightwell_ios::{
    api::{Job, Request},
    dsp::SoundProfile,
    library::Library,
    personal::{frames, timestamp, ActiveClip, Editor, Parameter::*},
};
use std::fs;

#[test]
fn effect_routing_and_presets_keep_volume_and_other_effects() {
    let mut e = Editor::new(200., SoundProfile::default());
    e.change(Volume, 0.312);
    e.change(Speed, 1.14);
    e.profile.enabled = true;
    assert_eq!(e.value(Speed), 1.15);
    assert!(!e.profile.needs_engine());
    for (i, speed, pitch) in [(1, 0.8, -2.), (2, 1.25, 2.), (0, 1., 0.)] {
        e.profile.preset(i);
        assert_eq!(
            (e.value(Speed), e.value(Pitch), e.value(Volume)),
            (speed, pitch, 0.31)
        );
        assert_eq!(e.profile.needs_engine(), pitch != 0.);
    }
    e.change(Band(2), -4.3);
    assert!(e.profile.needs_engine());
    assert_eq!(e.profile.bands, [0., 0., -4.5, 0., 0.]);
    e.change(Band(2), 0.);
    e.change(Depth, 140.);
    assert_eq!(e.value(Depth), 70.);
    assert!(e.profile.needs_engine());
    e.profile.enabled = false;
    assert!(!e.profile.needs_engine());
}
#[test]
fn slider_limits_and_unknown_durations() {
    let mut e = Editor::new(f64::NAN, SoundProfile::default());
    assert!(e.clip().is_none());
    for (p, n, expected) in [
        (Speed, 5., 2.),
        (Pitch, -66., -12.),
        (Volume, -1., 0.),
        (Depth, 23.1, 23.),
        (Band(0), 7., 6.),
    ] {
        e.change(p, n);
        e.change(p, f64::INFINITY);
        e.change(p, f64::NAN);
        assert_eq!(e.value(p), expected)
    }
    assert!(Editor::new(0.999, e.profile).clip().is_none());
}
#[test]
fn handles_cannot_cross_and_clip_stays_within_audio() {
    let mut e = Editor::new(80.99, SoundProfile::default());
    assert_eq!(e.end, 15.);
    e.change(Start, 39.12);
    assert_eq!(e.clip().unwrap().range(), "0:39,1 – 0:40,1");
    e.change(End, 2.2);
    assert_eq!(e.clip().unwrap().range(), "0:01,2 – 0:02,2");
    e.at(80.9);
    assert_eq!(e.clip().unwrap().range(), "1:19,9 – 1:20,9");
    assert_eq!(timestamp(59.99), "1:00,0");
    e.name = "  Припев   ".into();
    assert_eq!(e.clip().unwrap().name, "Припев");
}
#[test]
fn clip_end_can_loop_or_stop_and_seeking_outside_releases_it() {
    let mut e = Editor::new(180., SoundProfile::default());
    e.at(40.);
    let mut a = ActiveClip {
        clip: e.clip().unwrap(),
        looping: true,
    };
    assert_eq!(a.boundary(180.), (55., Some(40.)));
    assert_eq!(a.boundary(50.), (50., Some(40.)));
    assert_eq!(a.boundary(38.), (38., None));
    assert!(a.contains(40.) && a.contains(54.99));
    assert!(!a.contains(39.99) && !a.contains(55.));
    a.looping = false;
    assert_eq!(a.boundary(0.), (55., None));
}
#[test]
fn sample_frame_limits_and_invalid_segments() {
    assert_eq!(
        frames(48000., 480000, 1.1, Some(3.2)),
        Some((52800, 100800))
    );
    assert_eq!(frames(44100., 441000, 9., Some(11.)), Some((396900, 44100)));
    assert_eq!(frames(44100., 441000, 10., None), Some((440999, 1)));
    assert_eq!(frames(48000., i64::MAX, 0., None), None);
    assert_eq!(frames(48000., 1, 2., Some(1.)), None);
    assert_eq!(frames(48000., 0, 0., None), None);
    assert_eq!(frames(48000., 10, f64::NAN, None), None);
    assert_eq!(frames(0., 100, 0., None), None);
}
#[test]
fn existing_bookmarks_survive_and_drafts_do_not_leak_into_library() {
    let id = "local_test";
    let dir = std::env::temp_dir().join(format!("nw-personal-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(
        dir.join("library.json"),
        r#"{"moments":{"local_test":[42]}}"#,
    )
    .unwrap();
    let mut db = Library::load(&dir).unwrap();
    let mut editor = Editor::new(200., SoundProfile::default());
    editor.profile.enabled = true;
    editor.profile.preset(1);
    db.sound.insert(id.into(), editor.profile);
    let clip = editor.clip().unwrap();
    let mut bad = clip.clone();
    bad.end = 0.;
    db.clips.insert(id.into(), vec![bad, clip.clone()]);
    editor.name = "Черновик".into();
    db.session.editor = editor;
    db.save(&dir).unwrap();
    let mut restored = Library::load(&dir).unwrap();
    assert!(restored.session.editor.name.is_empty());
    assert_eq!(restored.moments[id], vec![42]);
    assert_eq!(restored.clips[id], vec![clip]);
    assert_eq!(restored.sound[id].pitch, -2.);
    restored.forget_audio(id);
    assert!(restored.clips.is_empty() && restored.sound.is_empty() && restored.moments.is_empty());
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn temporary_export_uses_only_track_id() {
    let r = Request::new(
        Job::Effects("a/b".into(), "unique-key".into()),
        serde_json::Value::Null,
    );
    let d = Request::new(Job::Download("a/b".into()), serde_json::Value::Null);
    assert_eq!(r.path, d.path);
    assert!(!r.path.contains("unique-key"));
}

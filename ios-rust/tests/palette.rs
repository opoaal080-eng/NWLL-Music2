use nightwell_ios::palette::{extract, Placement, SIDE};
#[test]
fn artwork_clusters_keep_hues_and_ignore_a_white_logo() {
    let n = SIDE * SIDE;
    let mut image = [175, 23, 19, 255].repeat(n / 2);
    image.extend([8, 45, 177, 255].repeat(n / 3));
    image.extend([255, 255, 255, 255].repeat(n / 6));
    let [a, b] = extract(&image).unwrap();
    assert!(a[0] > 0.6 && a[2] < 0.1);
    assert!(b[2] > 0.6 && b[0] < 0.1);
    let [a, b] = extract(&[8, 45, 177, 255].repeat(n)).unwrap();
    assert_eq!(b, a.map(|x| x * 0.66));
}
#[test]
fn neutral_and_transparent_artwork_do_not_gain_unrelated_hues() {
    for grey in [0, 15, 127, 255] {
        let [a, b] = extract(&[grey, grey, grey, 255].repeat(SIDE * SIDE)).unwrap();
        assert_eq!(a, [a[0]; 3]);
        assert_eq!(b, a.map(|x| x * 0.68));
    }
    assert!(extract(&[255, 0, 0, 10].repeat(SIDE * SIDE)).is_none());
    assert!(extract(&[]).is_none());
}
#[test]
fn swift_end_lights_are_mirrored_and_home_follows_the_perimeter() {
    use Placement::*;
    for (w, h) in [(393., 852.), (852., 393.), (1024., 1366.)] {
        for tick in 0..96 {
            let t = tick as f64 / 96.;
            for i in 0..6 {
                let [x, y] = Perimeter.light(i, w, h, t, false).center;
                assert!(x == 0. || x == w || y == 0. || y == h);
            }
            for i in 0..4 {
                let [x, y] = Top.light(i, w, h, t, false).center;
                let [u, v] = Bottom.light(i, w, h, t, false).center;
                assert_eq!(x, u);
                assert!((h - y - v).abs() < 0.0001);
                assert!(y < h * 0.18);
            }
        }
        assert_eq!(Top.light(0, w, h, 0.2, true).center, [0.5 * w, 0.]);
        assert_eq!(Bottom.light(0, w, h, 0.4, true).center, [0.5 * w, h]);
    }
}

#[test]
fn only_home_animates_the_backdrop() {
    use nightwell_ios::ui::Page::*;
    use Placement::*;
    assert_eq!(Home.backdrop_lighting(), Some(Perimeter));
    assert!(Perimeter.animated(false));
    assert!(!Perimeter.animated(true));
    for page in [
        Search,
        Library,
        Likes,
        Lists,
        List("a".into()),
        Artist("A".into()),
        History,
        Downloads,
        Selection("a".into()),
        Rule("1".into()),
    ] {
        assert_eq!(page.backdrop_lighting(), Some(Top));
    }
    for page in [Full, Karaoke] {
        assert_eq!(page.backdrop_lighting(), Some(Bottom));
    }
    for page in [
        Account,
        Menu,
        Services,
        Lyrics("a".into()),
        Track("a".into()),
    ] {
        assert_eq!(page.backdrop_lighting(), None);
    }
    for mode in [Top, Bottom] {
        assert!(!mode.animated(false));
        assert!(!mode.animated(true));
    }
}

#[test]
fn static_lights_never_jump_when_a_screen_is_redrawn() {
    use Placement::*;
    for (w, h) in [(393., 852.), (852., 393.), (1024., 1366.)] {
        for mode in [Top, Bottom, Perimeter] {
            for i in 0..mode.count() {
                let initial = mode.light(i, w, h, 0., false).center;
                let later = mode.light(i, w, h, 0.37, false).center;
                assert_eq!(initial != later, mode == Perimeter && i < 6);
                assert_eq!(initial, mode.light(i, w, h, 0.37, true).center);
            }
        }
    }
}

#[test]
fn orbit_resumes_at_the_same_phase_after_interruptions() {
    use nightwell_ios::palette::OrbitClock;
    use std::time::{Duration, Instant};
    let mut clock = OrbitClock::default();
    let t = Instant::now();
    let sec = Duration::from_secs;
    assert!(!clock.resume(t));
    assert_eq!(clock.phase(t), 0.);
    let before = clock.phase(t + sec(4));
    assert!(before > 0.);
    clock.pause(t + sec(4));
    clock.pause(t + sec(5));
    assert!(clock.paused());
    assert_eq!(clock.phase(t + sec(900)), before);
    assert!(clock.resume(t + sec(901)));
    assert_eq!(clock.phase(t + sec(901)), before);
    assert!(!clock.resume(t + sec(902)));
    assert!((clock.phase(t + sec(902)) - before - 0.085).abs() < 1e-8);
}

#[test]
fn orbit_recovers_missing_and_stalled_but_not_healthy_layers() {
    use nightwell_ios::palette::OrbitProbe;
    let mut probe = OrbitProbe::default();
    assert!(probe.needs_restart(false, None));
    for n in 0..500 {
        let light = Placement::Perimeter.light(1, 393., 852., n as f64 * 0.35 * 0.085, false);
        assert!(!probe.needs_restart(true, Some(light.center)));
    }
    let frozen = Some([40., 0.]);
    assert!(!probe.needs_restart(true, frozen));
    assert!(!probe.needs_restart(true, frozen));
    assert!(probe.needs_restart(true, frozen));
    assert!(!probe.needs_restart(true, Some([75., 0.])));
}

//! Device-local teaching overlay, independent of the signed-in account.
use super::{Action, Frame, Item, Nodes, Scene};
use std::path::Path;

pub const MARKER: &str = "home-gestures-v1";
pub const STEPS: usize = 3;

pub fn advance(step: &mut usize, skip: bool, root: &Path) {
    *step = if skip { STEPS } else { (*step + 1).min(STEPS) };
    if *step == STEPS {
        let _ = std::fs::write(root.join(MARKER), b"1");
    }
}

pub fn play_button(scene: &Scene) -> Option<Frame> {
    scene.content.iter().find_map(|(f, item)| {
        matches!(item, Item::Tap(Action::StartWave | Action::Toggle, _)).then_some([
            scene.viewport[0] + f[0],
            scene.viewport[1] + f[1],
            f[2],
            f[3],
        ])
    })
}

pub fn overlay(step: usize, w: f64, h: f64, play: Frame, mini: Frame, has_track: bool) -> Nodes {
    let (title, first, second) = match step {
        0 => (
            "Новая подборка",
            "Удерживай кнопку «Твой ритм»,",
            "чтобы начать новую подборку.",
        ),
        1 => (
            "Настройки подборки",
            "Вниз — настроить подборку.",
            "Вверх — открыть ленту.",
        ),
        2 if has_track => (
            "Миниплеер",
            "Нажми, чтобы открыть плеер.",
            "Потяни вниз, чтобы свернуть.",
        ),
        2 => (
            "Миниплеер",
            "Нажми здесь и выбери трек.",
            "Сверни плеер свайпом вниз.",
        ),
        _ => return vec![],
    };
    let white = 0xffffffff;
    let muted = 0xffffffbf;
    let panel = |r, c, b| Item::Panel(c, r, b);
    let text = |s: &str, size, weight, c| Item::Text(s.into(), size, weight, c, false);
    let target = match step {
        0 => [play[0] - 6., play[1] - 6., play[2] + 12., play[3] + 12.],
        1 => [
            (play[0] + play[2] + 18.).min(w - 70.),
            play[1] - 4.,
            52.,
            play[3] + 8.,
        ],
        _ => mini,
    };
    let [tx, ty, tw, th] = target;
    let mut n = vec![([0., 0., w, h], Item::CoachSpot(target))];
    n.push((target, panel(th.min(tw) * 0.5, 0xffffff0d, 0xffffffbb)));
    if step == 1 {
        for i in 0..3 {
            n.push((
                [tx, ty + th / 2. - 28. + i as f64 * 15., tw, 26.],
                Item::Symbol("chevron.down", 20., [0xffffff66, 0xffffffaa, white][i]),
            ));
        }
    }
    // In landscape the space above and below the play button is often
    // shorter than the card. Use the wider free side of the spotlight.
    let ch = 164.;
    let right = w - tx - tw;
    let room = tx.max(right);
    let side = step < 2 && room >= 282. && h < 520.;
    let cw = (if side { room } else { w } - 32.).min(324.);
    let x = if side {
        if tx >= right {
            (tx - cw) / 2.
        } else {
            tx + tw + (right - cw) / 2.
        }
    } else {
        (w - cw) / 2.
    };
    let y = if side {
        (h - ch) / 2.
    } else if ty > ch + 68. || step == 2 {
        (ty - ch - 22.).max(8.)
    } else if ty + th + ch + 40. < h {
        ty + th + 20.
    } else {
        (h - ch) / 2.
    };
    let left = x + 18.;
    n.extend([
        ([x, y, cw, ch], panel(26., 0x24242cfb, 0xffffff33)),
        (
            [left, y + 11., cw - 80., 30.],
            text(title, 17., 0.35, white),
        ),
        (
            [x + cw - 48., y + 11., 40., 30.],
            text(&format!("{}/{}", step + 1, STEPS), 12., 0.13, muted),
        ),
        ([left, y + 47., cw - 36., 21.], text(first, 14., 0., muted)),
        ([left, y + 68., cw - 36., 21.], text(second, 14., 0., muted)),
    ]);
    let next = if step + 1 == STEPS {
        "Понятно"
    } else {
        "Далее"
    };
    let button = [x + cw - 123., y + 105., 108., 44.];
    n.push((button, panel(22., 0xffffff22, 0xffffff23)));
    n.push((button, Item::Text(next.into(), 15., 0.3, white, true)));
    n.push((button, Item::Tap(Action::Coach(false), next.into())));
    if step + 1 < STEPS {
        let skip = [left, y + 105., (button[0] - left - 6.).min(112.), 44.];
        n.push((skip, text("Пропустить", 14., 0.1, muted)));
        n.push((skip, Item::Tap(Action::Coach(true), "Пропустить".into())));
    } else {
        for i in 0..STEPS {
            n.push((
                [
                    left + i as f64 * 12.,
                    y + 124.,
                    if i == step { 18. } else { 5. },
                    5.,
                ],
                panel(2.5, if i == step { white } else { 0xffffff55 }, 0),
            ));
        }
    }
    n
}

pub fn preview(db: &super::MusicDb, playing: bool, width: f64, height: f64) -> Nodes {
    let Some(id) = db.queue.current() else {
        return vec![];
    };
    let (title, artist) = super::track_names(db, id);
    let mid = height / 2.;
    vec![
        (
            [10., mid - 19., 38., 38.],
            Item::Symbol(
                if playing { "pause.fill" } else { "play.fill" },
                20.,
                0xffffffff,
            ),
        ),
        (
            [54., mid - 21., width - 76., 22.],
            Item::Text(title, 14., 0.35, 0xffffffff, false),
        ),
        (
            [54., mid + 1., width - 76., 19.],
            Item::Text(artist, 12., 0., 0xffffffaa, false),
        ),
    ]
}

/// Destination when the full player hides the dock, including after rotation.
pub fn dock_frame(width: f64, height: f64, bottom: f64) -> Frame {
    let w = width.min(700.);
    let (h, offset) = if height < 510. { (54., 0.) } else { (68., 6.) };
    [
        (width - w) / 2. + 16.,
        height - bottom - 53. - h + offset,
        w - 32.,
        h,
    ]
}

/// Use the same travel time in either direction, including a partial drag.
pub fn sheet_duration(from: f64, to: f64) -> f64 {
    0.16 + 0.16 * (to - from).abs().min(1.)
}

/// Run through the drag geometry in reverse, easing into the full screen.
pub fn expansion_progress(elapsed: f64) -> f64 {
    let t = (elapsed / sheet_duration(1., 0.)).clamp(0., 1.);
    (1. - t).powi(3)
}

// The sheet's top follows the finger. Its lower edge stays near the
// navigation bar while the full player gives way to the live mini player.
pub fn sheet(w: f64, h: f64, mini: Frame, p: f64) -> (Frame, f64, f64, f64) {
    let t = p.clamp(0., 1.);
    let [x, y, mw, mh] = mini;
    let top = y * t;
    let bottom = h + (y + mh - h) * t;
    let inset = t * t;
    let fade = ((t - 0.82) / 0.18).clamp(0., 1.);
    (
        [x * inset, top, w + (mw - w) * inset, bottom - top],
        (mh * 0.5) * (t * 1.6).min(1.),
        (t * 1.25).min(1.),
        1. - fade * fade * (3. - 2. * fade),
    )
}
pub fn dismiss(progress: f64, velocity: f64) -> bool {
    velocity > -600. && (progress >= 0.30 || progress > 0.035 && velocity > 720.)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expansion_has_visible_intermediate_frames_at_60_and_120_hz() {
        for hz in [60., 120.] {
            let mini = dock_frame(393., 852., 34.);
            let mut last_top = mini[1];
            let mut visible = 0;
            for step in 1..=48 {
                let p = expansion_progress(step as f64 / hz);
                let (frame, _, _, opacity) = sheet(393., 852., mini, p);
                assert!(frame[1] <= last_top);
                if frame[1] > 1. && opacity > 0.5 {
                    visible += 1;
                }
                last_top = frame[1];
            }
            assert!(visible > 10);
            assert_eq!(last_top, 0.);
        }
    }

    #[test]
    fn expanding_retraces_the_dock_in_both_orientations() {
        assert_eq!(sheet_duration(1., 0.), 0.32);
        assert_eq!(sheet_duration(1., 0.), sheet_duration(0., 1.));
        assert_eq!(sheet_duration(0.75, 1.), sheet_duration(0.25, 0.));
        for (w, h) in [(390., 844.), (844., 390.), (1024., 1366.)] {
            let dock = dock_frame(w, h, 32.);
            assert_eq!(sheet(w, h, dock, 1.).0, dock);
            let mut last = dock;
            for step in 1..=16 {
                let (frame, ..) = sheet(w, h, dock, 1. - step as f64 / 16.);
                assert!(frame[0] <= last[0] && frame[1] < last[1]);
                assert!(frame[2] >= last[2] && frame[3] > last[3]);
                last = frame;
            }
            assert_eq!(last, [0., 0., w, h]);
        }
    }

    #[test]
    fn drag_follows_finger_and_finishes_at_dock() {
        let mini = [16., 650., 358., 68.];
        assert_eq!(sheet(390., 800., mini, 0.).0, [0., 0., 390., 800.]);
        assert_eq!(sheet(390., 800., mini, 0.5).0[1], 325.);
        assert_eq!(sheet(390., 800., mini, 1.).0, mini);
        assert_eq!(sheet(390., 800., mini, 1.).3, 0.);
        assert!(!dismiss(0.1, 0.));
        assert!(dismiss(0.1, 900.));
        assert!(dismiss(0.6, 0.));
        assert!(!dismiss(0.6, -900.));
    }
    #[test]
    fn guide_matches_the_empty_and_populated_player() {
        for has_track in [false, true] {
            let nodes = overlay(
                2,
                390.,
                844.,
                [151., 370., 88., 88.],
                [16., 690., 358., 68.],
                has_track,
            );
            assert!(nodes.iter().any(|(_,item)| matches!(item, Item::Text(s,..) if s.contains(if has_track {"открыть плеер"}else{"выбери трек"}))));
        }
    }

    #[test]
    fn landscape_card_does_not_cover_the_play_button() {
        for width in [667., 736., 844.] {
            let play = [(width - 68.) / 2., 110., 68., 68.];
            let nodes = overlay(0, width, 375., play, [16., 230., width - 32., 54.], true);
            let card = nodes[2].0;
            assert!(card[0] >= 0. && card[0] + card[2] <= play[0] - 6.);
            let buttons: Vec<_> = nodes
                .iter()
                .filter(|(_, item)| matches!(item, Item::Tap(..)))
                .collect();
            assert!(buttons[1].0[0] + buttons[1].0[2] <= buttons[0].0[0]);
        }
    }

    #[test]
    fn finish_and_skip_are_device_local() {
        let dir = std::env::temp_dir().join(format!("nw-guide-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut step = 0;
        advance(&mut step, false, &dir);
        assert!(!dir.join(MARKER).exists());
        advance(&mut step, true, &dir);
        assert!(dir.join(MARKER).exists());
        assert_eq!(step, STEPS);
        assert!(overlay(step, 390., 800., [0.; 4], [0.; 4], false).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

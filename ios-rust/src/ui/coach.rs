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

pub fn overlay(step: usize, w: f64, h: f64, play: Frame, mini: Frame) -> Nodes {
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
        2 => (
            "Миниплеер",
            "Нажми на миниплеер. Чтобы",
            "свернуть, потяни плеер вниз.",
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
    let cw = (w - 32.).min(324.);
    let ch = 164.;
    let side = step < 2 && tx > cw + 32. && h < 520.;
    let x = if side { (tx - cw) / 2. } else { (w - cw) / 2. };
    let y = if side {
        (h - ch) / 2.
    } else if ty > ch + 68. {
        ty - ch - 22.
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
        let skip = [left, y + 105., 112., 44.];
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
    fn finish_and_skip_are_device_local() {
        let dir = std::env::temp_dir().join(format!("nw-guide-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut step = 0;
        advance(&mut step, false, &dir);
        assert!(!dir.join(MARKER).exists());
        advance(&mut step, true, &dir);
        assert!(dir.join(MARKER).exists());
        assert_eq!(step, STEPS);
        assert!(overlay(step, 390., 800., [0.; 4], [0.; 4]).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

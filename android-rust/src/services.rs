//! Services is an overlay. Its gesture and animation never own the library
//! page's navigation entry, scroll offset, search field or touch targets.
use super::*;
use std::time::Instant;

pub(super) struct Sheet {
    pub owner: Page,
    pub progress: f64,
    pub frame: Frame,
    pub buttons: Vec<(Frame, Action)>,
    motion: Option<(Instant, f64, f64)>,
    touch: Option<(f64, f64, f64, bool)>,
}
fn contains([x, y, w, h]: Frame, px: f64, py: f64) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}
impl Sheet {
    pub fn new(owner: Page, at: Instant) -> Self {
        Self {
            owner,
            progress: 0.,
            frame: [0.; 4],
            buttons: vec![],
            motion: Some((at, 0., 1.)),
            touch: None,
        }
    }

    pub fn close(&mut self, at: Instant) {
        self.touch = None;
        self.motion = Some((at, self.progress, 0.));
    }

    pub fn moving(&self) -> bool {
        self.motion.is_some()
    }

    // True when the closing animation has finished.
    pub fn step(&mut self, at: Instant) -> bool {
        let Some((start, from, to)) = self.motion else {
            return false;
        };
        let duration = if to == 0. { 0.16 } else { 0.25 };
        let t = (at.saturating_duration_since(start).as_secs_f64() / duration).min(1.);
        self.progress = to + (from - to) * (1. - t).powi(3);
        if t >= 1. {
            self.motion = None;
            return to == 0.;
        }
        false
    }

    // The entire gesture belongs to the panel, even if it ends outside.
    pub fn input(&mut self, kind: i32, x: f64, y: f64, at: Instant) -> Option<Action> {
        if matches!(self.motion, Some((_, _, 0.))) {
            return None;
        }
        if kind == 0 {
            self.touch = Some((x, y, self.progress, contains(self.frame, x, y)));
            return None;
        }
        let (sx, sy, initial, inside) = self.touch?;
        let dy = y - sy;
        let tap = (x - sx).abs() < 10. && dy.abs() < 10.;
        if kind == 3 {
            self.touch = None;
            self.motion = Some((at, self.progress, 1.));
        } else if kind == 2 && inside && (dy > 0. || self.motion.is_none()) {
            self.motion = None;
            self.progress = (initial - dy.max(0.) / (self.frame[3] + 8.)).clamp(0., 1.);
        } else if kind == 1 {
            self.touch = None;
            if dy > 56. || (!inside && tap && !contains(self.frame, x, y)) {
                self.close(at);
            } else {
                if self.progress < 1. {
                    self.motion = Some((at, self.progress, 1.));
                }
                if inside && tap {
                    return self
                        .buttons
                        .iter()
                        .find(|(f, _)| contains(*f, x, y) && contains(*f, sx, sy))
                        .map(|(_, a)| a.clone());
                }
            }
        }
        None
    }
}
impl App {
    pub(super) fn service_scene(&self, w: f64, h: f64) -> ui::Scene {
        let mut model = self.model(&[]);
        model.page = &Page::Services;
        model.notice = "";
        ui::scene(&model, w, h, 35., 32.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn opening_and_dismissing_keeps_collection_and_its_search_and_offset() {
        for page in [Page::Likes, Page::List("1".into()), Page::Library] {
            let mut app = App::new(std::env::temp_dir(), true);
            app.act(Action::Go(Page::Library));
            app.act(Action::Go(page.clone()));
            app.scroll = 123.5;
            app.db.session.browse.query = Some("свет".into());
            let stack = app.history.clone();
            app.act(Action::Go(Page::Services));
            assert_eq!(app.page, page);
            let scene = app.service_scene(411., 914.);
            assert_eq!(
                scene
                    .content
                    .iter()
                    .filter(|(_, i)| matches!(i, Item::Tap(..)))
                    .count(),
                3
            );
            app.act(Action::Back);
            let panel = app.services.as_mut().unwrap();
            assert!(panel.step(Instant::now() + Duration::from_secs(1)));
            assert_eq!(app.page, page);
            assert_eq!(app.scroll, 123.5);
            assert_eq!(app.history, stack);
            assert_eq!(app.db.session.browse.query.as_deref(), Some("свет"));
        }
    }
    #[test]
    fn outside_tap_swipe_and_cancel_are_isolated_from_underlying_list() {
        let start = Instant::now();
        let now = start + Duration::from_millis(300);
        let mut p = Sheet::new(Page::Likes, start);
        p.frame = [8., 400., 384., 446.];
        p.buttons
            .push(([18., 460., 364., 46.], Action::Go(Page::Together)));
        p.step(now);
        p.input(0, 40., 470., now);
        assert!(matches!(
            p.input(1, 40., 471., now),
            Some(Action::Go(Page::Together))
        ));
        for cancel in [true, false] {
            p.input(0, 40., 470., now);
            p.input(2, 40., 645., now);
            assert!(p.progress < 1.);
            assert!(p
                .input(if cancel { 3 } else { 1 }, 40., 645., now)
                .is_none());
            assert_eq!(p.step(now + Duration::from_secs(1)), !cancel);
        }
        let mut p = Sheet::new(Page::Likes, start);
        p.frame = [8., 400., 384., 446.];
        p.step(now);
        p.input(0, 40., 110., now);
        assert!(p.input(1, 40., 110., now).is_none());
        assert!(p.step(now + Duration::from_secs(1)));
    }
    #[test]
    fn service_destination_returns_directly_to_likes() {
        let mut app = App::new(std::env::temp_dir(), true);
        app.act(Action::Go(Page::Likes));
        app.scroll = 137.;
        app.act(Action::Go(Page::Services));
        app.act(Action::Go(Page::Together));
        assert!(app.services.is_none());
        app.act(Action::Back);
        assert_eq!(app.page, Page::Likes);
        assert_eq!(app.scroll, 137.);
    }
}

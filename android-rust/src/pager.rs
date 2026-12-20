use super::*;
use std::time::Instant;

/// Resolve shuffle once, then commit exactly the song shown under the finger.
pub(crate) struct Pager {
    origin: String,
    index: usize,
    generation: u64,
    width: f64,
    prev: Option<(usize, String)>,
    next: Option<(usize, String)>,
    pub offset: f64,
    settling: Option<(Instant, f64, f64)>,
}

impl Pager {
    pub fn new(app: &App, width: f64) -> Option<Self> {
        let q = &app.db.queue;
        let origin = q.current()?;
        let song = |i: usize| q.ids.get(i).map(|id| (i, id.clone()));
        Some(Self {
            origin: origin.to_owned(),
            index: q.index,
            generation: app.gen,
            width: width.max(1.),
            prev: q.index.checked_sub(1).and_then(song),
            next: q
                .next_index(random())
                .filter(|&i| i != q.index)
                .and_then(song),
            offset: 0.,
            settling: None,
        })
    }

    pub fn drag(&mut self, dx: f64, release: bool, at: Instant) {
        let available = if dx < 0. {
            self.next.is_some()
        } else {
            self.prev.is_some()
        };
        self.offset = if available {
            (-dx / self.width).clamp(-1., 1.)
        } else {
            0.
        };
        if release {
            let target = if dx.abs() >= 54. {
                self.offset.signum()
            } else {
                0.
            };
            self.settling = Some((at, self.offset, if available { target } else { 0. }));
        }
    }

    pub fn neighbour(&self) -> Option<&str> {
        self.target().map(|(_, id)| id.as_str())
    }

    fn target(&self) -> Option<&(usize, String)> {
        if self.offset > 0. {
            self.next.as_ref()
        } else if self.offset < 0. {
            self.prev.as_ref()
        } else {
            None
        }
    }

    /// False when cancelled, stale or finished.
    pub fn advance(&mut self, app: &mut App, at: Instant) -> bool {
        let q = &app.db.queue;
        if app.gen != self.generation
            || q.index != self.index
            || q.current() != Some(&self.origin)
            || self
                .target()
                .is_some_and(|(i, id)| q.ids.get(*i) != Some(id))
        {
            return false;
        }
        let Some((start, from, to)) = self.settling else {
            return true;
        };
        let t = (at.saturating_duration_since(start).as_secs_f64() / 0.18).min(1.);
        if t < 1. {
            self.offset = to + (from - to) * (1. - t).powi(3);
            return true;
        }
        self.offset = to;
        if let Some((i, _)) = self.target() {
            app.db.queue.select(*i);
            app.start();
            app.save = true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn preview_matches_shuffle_and_cancel_never_plays() {
        let mut a = App::new(std::env::temp_dir(), true);
        let at = Instant::now();
        let end = at + Duration::from_millis(200);
        let mut p = Pager::new(&a, 240.).unwrap();
        p.drag(-35., true, at);
        assert!(!p.advance(&mut a, end));
        assert_eq!(a.db.queue.index, 0);
        assert!(!a.playing);
        a.db.queue.shuffle = true;
        let mut p = Pager::new(&a, 240.).unwrap();
        p.drag(-90., true, at);
        let shown = p.neighbour().unwrap().to_owned();
        assert!(p.advance(&mut a, at + Duration::from_millis(90)));
        assert!(!p.advance(&mut a, end));
        assert_eq!(a.db.queue.current(), Some(shown.as_str()));
        let mut p = Pager::new(&a, 240.).unwrap();
        p.drag(110., true, at);
        a.db.queue.select(0);
        assert!(!p.advance(&mut a, end));
        assert_eq!(a.db.queue.index, 0);
    }
}

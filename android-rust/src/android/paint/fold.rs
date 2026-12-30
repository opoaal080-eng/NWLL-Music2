use super::*;
use ui::coach;

pub(in crate::android) struct Fold {
    player: Layer,
    progress: f64,
    mini: Frame,
    last: Option<(Instant, f64)>,
    speed: f64,
    settle: Option<(Instant, f64, bool)>,
}
impl Fold {
    pub(in crate::android) fn settling(&self) -> bool {
        self.settle.is_some()
    }
    pub(in crate::android) fn release(&mut self, close: bool) {
        self.settle = Some((Instant::now(), self.progress, close));
    }
}
impl Native {
    pub(in crate::android) fn start_fold(&mut self) -> bool {
        if self.fold.is_some()
            || self.app.page != Page::Full
            || !self.menu.is_empty()
            || self
                .app
                .history
                .last()
                .is_some_and(|(p, _)| p.modal() || p.is_player())
            || !self
                .layer
                .as_ref()
                .is_some_and(|l| l.page == Page::Full && l.dock.is_none())
        {
            return false;
        }
        let player = self.layer.take().unwrap();
        let (w, h) = player.size;
        let mini = coach::dock_frame(w, h, 32.);
        self.fold = Some(Fold {
            player,
            progress: 0.,
            mini,
            last: None,
            speed: 0.,
            settle: None,
        });
        self.layout = None;
        self.dirty = true;
        self.interaction();
        true
    }
    pub(super) fn expand(&mut self) -> bool {
        if !self.start_fold() {
            return false;
        }
        let fold = self.fold.as_mut().unwrap();
        fold.progress = 1.;
        fold.release(false);
        true
    }
    pub(in crate::android) fn pull_player(&mut self, kind: i32, y: f64) {
        let Some(fold) = self.fold.as_mut() else {
            return;
        };
        if fold.settling() {
            return;
        }
        let Some((_, start, _, time, _)) = self.drag else {
            fold.release(false);
            return;
        };
        let now = Instant::now();
        let (prev, py) = fold.last.unwrap_or((time, start));
        let dt = now.duration_since(prev).as_secs_f64();
        if dt >= 0.008 {
            fold.speed = if dt > 0.14 && (y - py).abs() < 4. {
                0.
            } else {
                (y - py) / dt
            };
            fold.last = Some((now, y));
        }
        fold.progress = ((y - start) / fold.mini[1].max(1.)).clamp(0., 1.);
        if kind == 1 || kind == 3 {
            self.drag = None;
            fold.release(kind == 1 && coach::dismiss(fold.progress, fold.speed));
        }
        self.overlay_frame = true;
    }
    pub(in crate::android) fn step_fold(&mut self) {
        let Some(fold) = self.fold.as_mut() else {
            return;
        };
        if self.app.page != Page::Full || !self.active {
            self.fold = None;
            self.drag = None;
            self.dirty = true;
            return;
        }
        let Some((start, from, close)) = fold.settle else {
            return;
        };
        let to = if close { 1. } else { 0. };
        let t = (start.elapsed().as_secs_f64() / coach::sheet_duration(from, to)).min(1.);
        fold.progress = to + (from - to) * (1. - t).powi(3);
        if t >= 1. {
            self.fold = None;
            self.layer = None;
            self.layout = None;
            self.dirty = true;
            if close {
                self.app.act(Action::Back)
            }
        }
    }

    pub(super) fn draw_fold_and_guide(&mut self, b: &mut Brush, w: f64, h: f64) -> Result<()> {
        if let Some(mut fold) = self.fold.take() {
            if fold.player.size != (w, h) {
                self.drag = None;
                self.dirty = true;
                return Ok(());
            }
            if let Some(dock) = self.layer.as_ref().and_then(|l| l.dock) {
                fold.mini[1] = dock.middle - dock.fade;
                fold.mini[3] = 2. * dock.fade;
            }
            let p = fold.progress;
            let (card, r, dark, opacity) = coach::sheet(w, h, fold.mini, p);
            let [x, y, cw, ch] = card;
            b.round_clip(card, r, false)?;
            b.e.call_method(b.canvas, "translate", "(FF)V", &[f(x), f(y)])?;
            if opacity < 1. {
                b.e.call_method(
                    b.canvas,
                    "saveLayerAlpha",
                    "(FFFFI)I",
                    &[f(0.), f(0.), f(cw), f(ch), I((opacity * 255.) as i32)],
                )?;
            }
            if dark < 1. {
                b.e.call_method(
                    b.canvas,
                    "drawPicture",
                    "(Landroid/graphics/Picture;)V",
                    &[O(&fold.player.picture)],
                )?;
                let count = self.hits.len();
                self.draw_overlays(b, &fold.player)?;
                self.hits.truncate(count);
            }
            b.rect([0., 0., cw, ch], 0., 0x17171b00 | (dark * 255.) as u32)?;
            if p > 0.64 {
                b.opacity = ((p - 0.64) / 0.23).min(1.);
                for (area, node) in
                    coach::preview(&self.app.db, self.app.playing, fold.mini[2], fold.mini[3])
                {
                    self.item(b, area, node)?;
                }
                b.opacity = 1.;
            }
            if opacity < 1. {
                b.restore()?;
            }
            b.restore()?;
            self.fold = Some(fold);
        } else if let Some((play, mini)) = self
            .guide
            .filter(|_| self.app.page == Page::Home && self.app.coach < coach::STEPS)
        {
            self.hits.clear();
            for (area, node) in coach::overlay(
                self.app.coach,
                w,
                h,
                play,
                mini,
                self.app.db.queue.current().is_some(),
            ) {
                self.item(b, area, node)?;
            }
        }
        Ok(())
    }
}
impl Brush<'_, '_> {
    pub(super) fn round_clip(&mut self, [x, y, w, h]: Frame, r: f64, outside: bool) -> Result<()> {
        let path = self.e.new_object("android/graphics/Path", "()V", &[])?;
        let dir = self
            .e
            .get_static_field(
                "android/graphics/Path$Direction",
                "CW",
                "Landroid/graphics/Path$Direction;",
            )?
            .l()?;
        self.e.call_method(
            &path,
            "addRoundRect",
            "(FFFFFFLandroid/graphics/Path$Direction;)V",
            &[f(x), f(y), f(x + w), f(y + h), f(r), f(r), O(&dir)],
        )?;
        self.e.call_method(self.canvas, "save", "()I", &[])?;
        self.e.call_method(
            self.canvas,
            if outside { "clipOutPath" } else { "clipPath" },
            "(Landroid/graphics/Path;)Z",
            &[O(&path)],
        )?;
        Ok(())
    }
    pub(super) fn spot(&mut self, area: Frame, target: Frame) -> Result<()> {
        self.round_clip(target, target[2].min(target[3]) * 0.5, true)?;
        self.rect(area, 0., 0x030308b8)?;
        self.restore()
    }
}

use super::*;

impl Native {
    /// Keep the previous library picture outside the growing heart. The new
    /// scene owns input throughout, and a touch immediately finishes the reveal.
    pub(super) fn draw_reveal(&mut self, b: &mut Brush, w: f64, h: f64) -> Result<()> {
        let Some((old, start)) = self.reveal.take() else {
            return Ok(());
        };
        let Some(frame @ [x, y, width, height]) = old.heart else {
            return Ok(());
        };
        let t = start.elapsed().as_secs_f64();
        if self.app.page != Page::Likes || old.size != (w, h) || t >= 1. {
            return Ok(());
        }
        let end = ui::heart_reveal_scale(frame, w, h);
        let scale = (1. + (end - 1.) * t * t * (3. - 2. * t)) * width * 1.09 / 24.;
        let (sin, cos) = (-11f64).to_radians().sin_cos();
        let point = |a: f64, b: f64| {
            let (dx, dy) = ((a - 12.) * scale, (b - 12.) * scale);
            [
                f(x + width / 2. + cos * dx - sin * dy),
                f(y + height / 2. + sin * dx + cos * dy),
            ]
        };
        let path = b.e.new_object("android/graphics/Path", "()V", &[])?;
        b.e.call_method(&path, "moveTo", "(FF)V", &point(12., 5.6))?;
        for [ax, ay, bx, by, cx, cy] in [
            [8., -0.1, 1.4, 3.2, 1.4, 9.],
            [1.4, 13.7, 6.2, 17.8, 11.1, 21.1],
            [11.7, 21.5, 12.3, 21.5, 12.9, 21.1],
            [17.8, 17.8, 22.6, 13.7, 22.6, 9.],
            [22.6, 3.2, 16., -0.1, 12., 5.6],
        ] {
            let [a, b1] = point(ax, ay);
            let [c, d] = point(bx, by);
            let [e, g] = point(cx, cy);
            b.e.call_method(&path, "cubicTo", "(FFFFFF)V", &[a, b1, c, d, e, g])?;
        }
        b.e.call_method(&path, "close", "()V", &[])?;
        if t < 0.5 {
            b.rect(
                [0., 0., w, h],
                0.,
                0xb366ed00 | (255. * (1. - 2. * t)) as u32,
            )?;
        }
        b.e.call_method(b.canvas, "save", "()I", &[])?;
        let visible =
            b.e.call_method(
                b.canvas,
                "clipOutPath",
                "(Landroid/graphics/Path;)Z",
                &[O(&path)],
            )?
            .z()?;
        if visible {
            b.e.call_method(
                b.canvas,
                "drawPicture",
                "(Landroid/graphics/Picture;)V",
                &[O(&old.picture)],
            )?;
            let hits = self.hits.len();
            for (area, item) in &old.overlays {
                if !matches!(item, Item::Tap(..)) {
                    self.item(b, *area, item.clone())?;
                }
            }
            self.hits.truncate(hits);
            self.reveal = Some((old, start));
        }
        b.restore()
    }
}

//! Android and UIKit both index styled ranges in UTF-16. Keep the shaped
//! line alive, moving just one color span when playback crosses a cue.
use super::*;
use music::lyrics::{Cues, Lyrics};

#[derive(PartialEq)]
struct Shape {
    width: i32,
    height: i32,
    size: f64,
    kinetic: bool,
    index: usize,
    duration: f64,
}

pub(in crate::android) struct Words {
    shape: Shape,
    text: String,
    id: String,
    cues: Cues,
    layout: GlobalRef,
    content: GlobalRef,
    highlight: GlobalRef,
    height: f64,
    prefix: usize,
    scroll: f64,
}

impl Words {
    fn new(e: &mut JNIEnv, id: &str, lyrics: &Lyrics, shape: Shape) -> Result<Self> {
        let line = &lyrics.timed()[shape.index];
        let raw = e.new_string(&line.text)?;
        let content = e.new_object(
            "android/text/SpannableString",
            "(Ljava/lang/CharSequence;)V",
            &[O(&raw)],
        )?;
        let paint = e.new_object("android/text/TextPaint", "(I)V", &[I(1)])?;
        e.call_method(&paint, "setFakeBoldText", "(Z)V", &[Z(1)])?;
        let base = if shape.kinetic {
            0xffffff8c
        } else {
            0xffffffeb
        };
        e.call_method(&paint, "setColor", "(I)V", &[I(color(base))])?;
        let center = e
            .get_static_field(
                "android/text/Layout$Alignment",
                "ALIGN_CENTER",
                "Landroid/text/Layout$Alignment;",
            )?
            .l()?;
        let spacing = ui::LyricStyle::spacing(shape.kinetic);
        // Only remeasure when a new line or a new viewport arrives.
        let mut size = shape.size;
        let minimum = size * ui::LyricStyle::MIN_SCALE;
        let (layout, height) = loop {
            e.call_method(&paint, "setTextSize", "(F)V", &[f(size)])?;
            let layout = e.new_object("android/text/StaticLayout",
                "(Ljava/lang/CharSequence;Landroid/text/TextPaint;ILandroid/text/Layout$Alignment;FFZ)V",
                &[O(&content), O(&paint), I(shape.width), O(&center), f(1.), f(spacing), Z(0)])?;
            let height = e.call_method(&layout, "getHeight", "()I", &[])?.i()?;
            if height <= shape.height || size <= minimum {
                break (layout, height as f64);
            }
            size = (size * 0.88).max(minimum);
        };
        let highlight = e.new_object(
            "android/text/style/ForegroundColorSpan",
            "(I)V",
            &[I(color(WHITE))],
        )?;
        Ok(Self {
            cues: lyrics.cues(shape.index, shape.duration),
            shape,
            text: line.text.clone(),
            id: id.into(),
            layout: e.new_global_ref(layout)?,
            content: e.new_global_ref(content)?,
            highlight: e.new_global_ref(highlight)?,
            height,
            prefix: 0,
            scroll: 0.,
        })
    }

    fn update(&mut self, e: &mut JNIEnv, position: f64) -> Result<()> {
        let end = self.cues.highlighted(position);
        if !self.shape.kinetic || end == self.prefix {
            return Ok(());
        }
        if end == 0 {
            e.call_method(
                &self.content,
                "removeSpan",
                "(Ljava/lang/Object;)V",
                &[O(&self.highlight)],
            )?;
        } else {
            e.call_method(
                &self.content,
                "setSpan",
                "(Ljava/lang/Object;III)V",
                &[O(&self.highlight), I(0), I(end as i32), I(0x21)],
            )?;
        }
        // Long lines may still exceed the lyric slot at the smallest font.
        // Follow the active word in both directions, including after a seek.
        if self.height > self.shape.height as f64 {
            let line = e
                .call_method(
                    &self.layout,
                    "getLineForOffset",
                    "(I)I",
                    &[I(end.saturating_sub(1) as i32)],
                )?
                .i()?;
            let bottom = e
                .call_method(&self.layout, "getLineBottom", "(I)I", &[I(line)])?
                .i()?;
            self.scroll = (bottom - self.shape.height).max(0) as f64;
        }
        self.prefix = end;
        Ok(())
    }
}

impl Brush<'_, '_> {
    pub(super) fn words(
        &mut self,
        area: Frame,
        app: &App,
        id: &str,
        index: usize,
        size: f64,
    ) -> Result<()> {
        let [x, y, w, h] = area;
        if self.opacity <= 0. || w < 1. || h < 1. {
            return Ok(());
        }
        let lyrics = &app.db.lyrics[id];
        let shape = Shape {
            width: w.floor() as i32,
            height: h.floor() as i32,
            size,
            index,
            kinetic: !app.db.settings.static_text,
            duration: app.observed_duration(),
        };
        if self.labels.words.as_ref().is_none_or(|old| {
            old.shape != shape || old.id != id || old.text != lyrics.timed()[index].text
        }) {
            self.labels.words = Some(Words::new(self.e, id, lyrics, shape)?);
        }
        if self.opacity < 1. {
            self.e.call_method(
                self.canvas,
                "saveLayerAlpha",
                "(FFFFI)I",
                &[
                    f(x),
                    f(y),
                    f(x + w),
                    f(y + h),
                    I((255. * self.opacity) as i32),
                ],
            )?;
        } else {
            self.clip(area)?;
        }
        let words = self.labels.words.as_mut().unwrap();
        words.update(self.e, app.db.queue.position)?;
        self.e.call_method(
            self.canvas,
            "translate",
            "(FF)V",
            &[
                f(x),
                f(y + ((h - words.height) / 2.).max(0.) - words.scroll),
            ],
        )?;
        self.e.call_method(
            &words.layout,
            "draw",
            "(Landroid/graphics/Canvas;)V",
            &[O(self.canvas)],
        )?;
        self.restore()
    }
}

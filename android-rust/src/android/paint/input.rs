//! The IME reports UTF-16 offsets. Draw the caret independently of the
//! characters, using the same shaped line that supplies the text pixels.
use super::*;

pub(in crate::android) struct InputLayout {
    layout: GlobalRef,
    x: f64,
    y: f64,
}

impl InputLayout {
    pub(in crate::android) fn offset(&self, e: &mut JNIEnv, x: f64, y: f64) -> Result<usize> {
        let line = e
            .call_method(
                &self.layout,
                "getLineForVertical",
                "(I)I",
                &[I((y - self.y) as i32)],
            )?
            .i()?;
        Ok(e.call_method(
            &self.layout,
            "getOffsetForHorizontal",
            "(IF)I",
            &[I(line), f(x - self.x)],
        )?
        .i()?
        .max(0) as usize)
    }
}

impl Brush<'_, '_> {
    pub(super) fn input(
        &mut self,
        frame: Frame,
        text: &str,
        offset: usize,
        multiline: bool,
        scroll: &mut f64,
    ) -> Result<Option<InputLayout>> {
        let [x, y, w, h] = frame;
        if w < 2. || h < 1. {
            return Ok(None);
        }
        let value = self.e.new_string(text)?;
        let paint = self
            .e
            .new_object("android/text/TextPaint", "(I)V", &[I(0x81)])?;
        self.e
            .call_method(&paint, "setTextSize", "(F)V", &[f(16.)])?;
        self.e
            .call_method(&paint, "setColor", "(I)V", &[I(color(self.faded(WHITE)))])?;
        let align = self
            .e
            .get_static_field(
                "android/text/Layout$Alignment",
                "ALIGN_NORMAL",
                "Landroid/text/Layout$Alignment;",
            )?
            .l()?;
        let width = if multiline {
            w.floor() as i32
        } else {
            // Reserve enough space to shape a single line without wrapping.
            let extent = self
                .e
                .call_method(&paint, "measureText", "(Ljava/lang/String;)F", &[O(&value)])?
                .f()?;
            (extent.ceil() as i32 + 2).max(w.floor() as i32)
        };
        let layout = self.e.new_object("android/text/StaticLayout",
            "(Ljava/lang/CharSequence;Landroid/text/TextPaint;ILandroid/text/Layout$Alignment;FFZ)V",
            &[O(&value), O(&paint), I(width), O(&align), f(1.), f(0.), Z(0)])?;
        let at = offset.min(text.encode_utf16().count()) as i32;
        let caret = self
            .e
            .call_method(&layout, "getPrimaryHorizontal", "(I)F", &[I(at)])?
            .f()? as f64;
        let line = self
            .e
            .call_method(&layout, "getLineForOffset", "(I)I", &[I(at)])?
            .i()?;
        let baseline = self
            .e
            .call_method(&layout, "getLineBaseline", "(I)I", &[I(line)])?
            .i()? as f64;
        let (dx, dy) = if multiline {
            *scroll = scroll.max(baseline + 5. - h).min(baseline - 15.).max(0.);
            (0., -*scroll)
        } else {
            // Keep the viewport steady when moving the cursor inside a long field.
            *scroll = scroll
                .max(caret + 2. - w)
                .min(caret)
                .min(width as f64 - w)
                .max(0.);
            (-*scroll, h * 0.5 + 5.6 - baseline)
        };
        self.clip(frame)?;
        self.e
            .call_method(self.canvas, "translate", "(FF)V", &[f(x + dx), f(y + dy)])?;
        self.e.call_method(
            &layout,
            "draw",
            "(Landroid/graphics/Canvas;)V",
            &[O(self.canvas)],
        )?;
        self.rect(
            [
                (caret - 0.65).clamp(-dx, w - dx - 1.3),
                baseline - 14.6,
                1.3,
                18.,
            ],
            0.65,
            WHITE,
        )?;
        self.restore()?;
        Ok(Some(InputLayout {
            layout: self.e.new_global_ref(layout)?,
            x: x + dx,
            y: y + dy,
        }))
    }
}

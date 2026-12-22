use super::*;

// Record the fixed contents once. On drag and during the slide only the
// backdrop opacity and the translation of this picture change.
pub(in crate::android) struct Panel {
    size: (f64, f64),
    online: bool,
    picture: GlobalRef,
    frame: Frame,
    buttons: Vec<(Frame, Action)>,
}

impl Native {
    fn record_panel(&mut self, b: &mut Brush, w: f64, h: f64) -> Result<Panel> {
        let scene = self.app.service_scene(w, h);
        let frame = scene.sheet.expect("Services is a sheet");
        let [x, y, width, height] = frame;
        let picture = b.e.new_object("android/graphics/Picture", "()V", &[])?;
        let canvas =
            b.e.call_method(
                &picture,
                "beginRecording",
                "(II)Landroid/graphics/Canvas;",
                &[I(width.ceil() as i32), I(height.ceil() as i32)],
            )?
            .l()?;
        let mut brush = Brush {
            p: b.e.new_object("android/graphics/Paint", "(I)V", &[I(7)])?,
            resources: b.e.new_local_ref(&b.resources)?,
            e: &mut *b.e,
            canvas: &canvas,
            opacity: 1.,
            icons: std::mem::take(&mut b.icons),
            labels: std::mem::take(&mut b.labels),
        };
        let clamp = brush
            .e
            .get_static_field(
                "android/graphics/Shader$TileMode",
                "CLAMP",
                "Landroid/graphics/Shader$TileMode;",
            )?
            .l()?;
        let shader = brush.e.new_object(
            "android/graphics/LinearGradient",
            "(FFFFIILandroid/graphics/Shader$TileMode;)V",
            &[
                f(0.),
                f(0.),
                f(width * 0.68),
                f(height * 0.48),
                I(color(0x363638fd)),
                I(color(0x070709fc)),
                O(&clamp),
            ],
        )?;
        brush.e.call_method(
            &brush.p,
            "setShader",
            "(Landroid/graphics/Shader;)Landroid/graphics/Shader;",
            &[O(&shader)],
        )?;
        brush.rect([0., 0., width, height], 42., WHITE)?;
        brush.e.call_method(
            &brush.p,
            "setShader",
            "(Landroid/graphics/Shader;)Landroid/graphics/Shader;",
            &[O(&JObject::null())],
        )?;
        brush.rect([(width - 56.) / 2., 7., 56., 4.], 2., 0xffffff64)?;
        let mut buttons = vec![];
        for (mut a, node) in scene.content {
            a[0] += scene.viewport[0] - x;
            a[1] += scene.viewport[1] - y;
            if let Item::Tap(action, _) = node {
                buttons.push((a, action));
            } else {
                self.item(&mut brush, a, node)?;
            }
        }
        b.icons = brush.icons;
        b.labels = brush.labels;
        b.e.call_method(&picture, "endRecording", "()V", &[])?;
        Ok(Panel {
            size: (w, h),
            online: self.app.online,
            picture: b.e.new_global_ref(picture)?,
            frame,
            buttons,
        })
    }
    pub(super) fn draw_services(&mut self, b: &mut Brush, w: f64, h: f64) -> Result<()> {
        if self.app.services.is_none() {
            self.panel = None;
            return Ok(());
        }
        if self
            .panel
            .as_ref()
            .is_none_or(|p| p.size != (w, h) || p.online != self.app.online)
        {
            self.panel = Some(self.record_panel(b, w, h)?);
        }
        let panel = self.panel.as_ref().unwrap();
        let sheet = self.app.services.as_mut().unwrap();
        let [x, top, width, height] = panel.frame;
        let y = top + (h - top) * (1. - sheet.progress);
        sheet.frame = [x, y, width, height];
        sheet.buttons.clear();
        sheet.buttons.extend(
            panel
                .buttons
                .iter()
                .map(|(f, a)| ([f[0] + x, f[1] + y, f[2], f[3]], a.clone())),
        );
        b.rect([0., 0., w, h], 0., (122. * sheet.progress).round() as u32)?;
        b.e.call_method(b.canvas, "save", "()I", &[])?;
        b.e.call_method(b.canvas, "translate", "(FF)V", &[f(x), f(y)])?;
        b.e.call_method(
            b.canvas,
            "drawPicture",
            "(Landroid/graphics/Picture;)V",
            &[O(&panel.picture)],
        )?;
        b.restore()
    }
}

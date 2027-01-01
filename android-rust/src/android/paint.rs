use super::*;
use music::ui::Page;
mod style;
use style::Align;
mod input;
pub(super) use input::InputLayout;
mod fold;
mod reveal;
pub(super) use fold::Fold;
mod services;
mod words;
pub(super) use services::Panel;
const WHITE: u32 = 0xffffffff;
const SOFT: u32 = 0xffffffaa;
const DIM: u32 = 0xffffff45;
fn color(c: u32) -> i32 {
    c.rotate_right(8) as i32
}
fn f(n: f64) -> jni::objects::JValue<'static, 'static> {
    F(n as f32)
}
// A drag may translate the same batch of rows for many frames. Store row
// geometry relative to the list origin, never old screen-space hit rectangles.
pub(super) struct ScrollLayout {
    scene: ui::Scene,
    ids: Vec<String>,
    windows: HashMap<(usize, usize), RowBlock>,
}

struct RowBlock {
    nodes: ui::Nodes,
    // Invalidate only the recorded block whose artwork changed.
    covers: Vec<(String, Option<u64>, i32)>,
    painted: Option<(GlobalRef, Vec<(Frame, Target)>)>,
}

// Only timer-only frames may replay a picture. Input, navigation, artwork,
// session and layout changes all take the normal rendering path.
pub(super) struct Layer {
    picture: GlobalRef,
    heart: Option<Frame>,
    size: (f64, f64),
    dock: Option<crate::dock::Dock>,
    page: Page,
    inline: Option<(ui::PlayerArt, f64, f64)>,
    artwork: Option<(Frame, f64)>,
    palette: music::palette::Palette,
    overlays: ui::Nodes,
    hit_count: usize,
    generation: u64,
    playing: bool,
}

#[derive(Default)]
pub(super) struct Labels {
    styles: style::Styles,
    // All list thumbnails of a given size share one rounded clip.
    masks: HashMap<[u64; 3], (GlobalRef, GlobalRef)>,
    pub(super) words: Option<words::Words>,
    // Strings include artist and track names. Limit retained JNI references
    // and drop them on account switch.
    current: HashMap<String, Label>,
    old: HashMap<String, Label>,
}
impl Layer {
    pub(super) fn has_lyrics(&self) -> bool {
        self.overlays.iter().any(|(_, node)| {
            matches!(
                node,
                Item::InlineLyric(_) | Item::LiveLine | Item::LyricLine(0)
            )
        })
    }
    pub(super) fn artwork_width(&self) -> Option<f64> {
        self.artwork.map(|(frame, _)| frame[2])
    }
}
struct Label {
    shape: (u64, u64, i32, Align),
    text: GlobalRef,
    width: f64,
}
struct Brush<'a, 'b> {
    e: &'a mut JNIEnv<'b>,
    canvas: &'a JObject<'b>,
    p: JObject<'b>,
    resources: JObject<'b>,
    icons: HashMap<&'static str, GlobalRef>,
    opacity: f64,
    labels: Labels,
}
impl Brush<'_, '_> {
    fn faded(&self, c: u32) -> u32 {
        (c & 0xffffff00) | ((c & 255) as f64 * self.opacity).round() as u32
    }
    fn tint(&mut self, c: u32) -> Result<()> {
        let c = self.faded(c);
        self.e
            .call_method(&self.p, "setColor", "(I)V", &[I(color(c))])?;
        Ok(())
    }
    fn rect(&mut self, [x, y, w, h]: Frame, r: f64, c: u32) -> Result<()> {
        if w <= 0. || h <= 0. {
            return Ok(());
        }
        self.tint(c)?;
        self.e.call_method(
            self.canvas,
            "drawRoundRect",
            "(FFFFFFLandroid/graphics/Paint;)V",
            &[f(x), f(y), f(x + w), f(y + h), f(r), f(r), O(&self.p)],
        )?;
        Ok(())
    }
    fn style(&mut self, stroke: bool, width: f64) -> Result<()> {
        let t = self
            .e
            .get_static_field(
                "android/graphics/Paint$Style",
                if stroke { "STROKE" } else { "FILL" },
                "Landroid/graphics/Paint$Style;",
            )?
            .l()?;
        self.e.call_method(
            &self.p,
            "setStyle",
            "(Landroid/graphics/Paint$Style;)V",
            &[O(&t)],
        )?;
        self.e
            .call_method(&self.p, "setStrokeWidth", "(F)V", &[f(width)])?;
        Ok(())
    }
    fn outline(&mut self, a: Frame, r: f64, c: u32, width: f64) -> Result<()> {
        self.style(true, width)?;
        self.rect(a, r, c)?;
        self.style(false, 1.)
    }
    fn clip(&mut self, [x, y, w, h]: Frame) -> Result<()> {
        self.e.call_method(self.canvas, "save", "()I", &[])?;
        self.e.call_method(
            self.canvas,
            "clipRect",
            "(FFFF)Z",
            &[f(x), f(y), f(x + w), f(y + h)],
        )?;
        Ok(())
    }
    fn restore(&mut self) -> Result<()> {
        self.e.call_method(self.canvas, "restore", "()V", &[])?;
        Ok(())
    }
    fn text(
        &mut self,
        area: Frame,
        value: &str,
        size: f64,
        bold: bool,
        c: u32,
        center: bool,
    ) -> Result<()> {
        self.label(
            area,
            value,
            size,
            if bold { 0.3 } else { 0. },
            c,
            if center { Align::Center } else { Align::Left },
        )
    }
    fn label(
        &mut self,
        [x, y, w, h]: Frame,
        value: &str,
        size: f64,
        weight: f64,
        c: u32,
        align: Align,
    ) -> Result<()> {
        if value.is_empty() || w < 2. || h <= 0. {
            return Ok(());
        }
        self.tint(c)?;
        self.e
            .call_method(&self.p, "setTextSize", "(F)V", &[f(size)])?;
        let weight = self.font(weight)?;
        let max_lines = ((h / (size * 1.23)).floor() as usize).clamp(1, 8);
        let shape = (size.to_bits(), w.to_bits(), weight, align);
        let cache = max_lines == 1 && value.len() <= 384;
        if cache {
            if let Some(label) = self
                .labels
                .current
                .get(value)
                .or_else(|| self.labels.old.get(value))
                .filter(|l| l.shape == shape)
            {
                let dx = align.offset(w - label.width);
                self.e.call_method(
                    self.canvas,
                    "drawText",
                    "(Ljava/lang/String;FFLandroid/graphics/Paint;)V",
                    &[
                        O(&label.text),
                        f(x + dx),
                        f(y + h * 0.5 + size * 0.35),
                        O(&self.p),
                    ],
                )?;
                return Ok(());
            }
        }
        let mut lines = vec![];
        let mut rest = value;
        while !rest.is_empty() && lines.len() < max_lines {
            let mut line = rest.split('\n').next().unwrap_or("").to_string();
            let s = self.e.new_string(&line)?;
            let width = self
                .e
                .call_method(&self.p, "measureText", "(Ljava/lang/String;)F", &[O(&s)])?
                .f()? as f64;
            if width > w {
                let last = lines.len() + 1 == max_lines;
                let fit = self
                    .e
                    .call_method(
                        &self.p,
                        "breakText",
                        "(Ljava/lang/String;ZF[F)I",
                        &[
                            O(&s),
                            Z(1),
                            f(if last { w - size } else { w }),
                            O(&JObject::null()),
                        ],
                    )?
                    .i()? as usize;
                let mut used = 0;
                let mut cut = 0;
                for ch in line.chars() {
                    used += ch.len_utf16();
                    if used > fit {
                        break;
                    }
                    cut += ch.len_utf8()
                }
                if !last {
                    cut = line[..cut].rfind(' ').filter(|n| *n > 0).unwrap_or(cut)
                }
                if cut == 0 {
                    break;
                }
                line.truncate(cut);
                rest = rest[cut..].trim_start();
                if last {
                    line.push('…')
                }
            } else {
                rest = rest[line.len()..].trim_start()
            }
            let (s, width) = if width > w {
                let clipped = self.e.new_string(&line)?;
                let width = if align != Align::Left {
                    self.e
                        .call_method(
                            &self.p,
                            "measureText",
                            "(Ljava/lang/String;)F",
                            &[O(&clipped)],
                        )?
                        .f()? as f64
                } else {
                    0.
                };
                (clipped, width)
            } else {
                (s, width)
            };
            lines.push((s, width))
        }
        let top = y + (h - lines.len() as f64 * size * 1.2) / 2.;
        for (i, (s, width)) in lines.into_iter().enumerate() {
            if cache {
                if self.labels.current.len() >= 128 {
                    self.labels.old = std::mem::take(&mut self.labels.current);
                }
                self.labels.current.insert(
                    value.to_owned(),
                    Label {
                        shape,
                        width,
                        text: self.e.new_global_ref(&s)?,
                    },
                );
            }
            let dx = align.offset(w - width);
            self.e.call_method(
                self.canvas,
                "drawText",
                "(Ljava/lang/String;FFLandroid/graphics/Paint;)V",
                &[
                    O(&s),
                    f(x + dx),
                    f(top + size * (0.95 + 1.2 * i as f64)),
                    O(&self.p),
                ],
            )?;
        }
        Ok(())
    }
    // Resources are resolved once per activity, never per row on scroll.
    // The canvas already has the device density transform.
    fn icon(&mut self, [x, y, w, h]: Frame, name: &'static str, size: f64, c: u32) -> Result<()> {
        if !self.icons.contains_key(name) {
            let resource = self
                .e
                .new_string(format!("nw_{}", name.replace('.', "_")))?;
            let kind = self.e.new_string("drawable")?;
            let package = self.e.new_string("fun.nightwell.music")?;
            let id = self
                .e
                .call_method(
                    &self.resources,
                    "getIdentifier",
                    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
                    &[O(&resource), O(&kind), O(&package)],
                )?
                .i()?;
            if id == 0 {
                // A future shared scene may introduce a new symbol.
                if name != "questionmark.circle" {
                    return self.icon([x, y, w, h], "questionmark.circle", size, c);
                }
                return Ok(());
            }
            let drawable = self
                .e
                .call_method(
                    &self.resources,
                    "getDrawable",
                    "(I)Landroid/graphics/drawable/Drawable;",
                    &[I(id)],
                )?
                .l()?;
            let drawable = self
                .e
                .call_method(
                    drawable,
                    "mutate",
                    "()Landroid/graphics/drawable/Drawable;",
                    &[],
                )?
                .l()?;
            self.icons.insert(name, self.e.new_global_ref(drawable)?);
        }
        let drawable = self.icons[name].as_obj();
        let c = self.faded(c);
        if name != "favorite" {
            self.e
                .call_method(drawable, "setTint", "(I)V", &[I(color(c))])?;
        }
        let side = size.round().max(1.) as i32;
        let left = (x + (w - side as f64) / 2.).round() as i32;
        let top = (y + (h - side as f64) / 2.).round() as i32;
        self.e.call_method(
            drawable,
            "setBounds",
            "(IIII)V",
            &[I(left), I(top), I(left + side), I(top + side)],
        )?;
        self.e.call_method(
            drawable,
            "draw",
            "(Landroid/graphics/Canvas;)V",
            &[O(self.canvas)],
        )?;
        Ok(())
    }
    fn image(&mut self, a: Frame, rad: f64, bitmap: &GlobalRef) -> Result<()> {
        let [x, y, w, h] = a;
        let rect = if rad > 0. {
            let key = [w.to_bits(), h.to_bits(), rad.to_bits()];
            if !self.labels.masks.contains_key(&key) {
                if self.labels.masks.len() >= 24 {
                    self.labels.masks.clear();
                }
                let rect = self.e.new_object(
                    "android/graphics/RectF",
                    "(FFFF)V",
                    &[f(0.), f(0.), f(w), f(h)],
                )?;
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
                    "(Landroid/graphics/RectF;FFLandroid/graphics/Path$Direction;)V",
                    &[O(&rect), f(rad), f(rad), O(&dir)],
                )?;
                self.labels.masks.insert(
                    key,
                    (self.e.new_global_ref(rect)?, self.e.new_global_ref(path)?),
                );
            }
            let (rect, path) = &self.labels.masks[&key];
            self.e.call_method(self.canvas, "save", "()I", &[])?;
            self.e
                .call_method(self.canvas, "translate", "(FF)V", &[f(x), f(y)])?;
            self.e.call_method(
                self.canvas,
                "clipPath",
                "(Landroid/graphics/Path;)Z",
                &[O(path)],
            )?;
            self.e.new_local_ref(rect)?
        } else {
            self.e.new_object(
                "android/graphics/RectF",
                "(FFFF)V",
                &[f(x), f(y), f(x + w), f(y + h)],
            )?
        };
        self.tint(WHITE)?;
        self.e.call_method(self.canvas,"drawBitmap","(Landroid/graphics/Bitmap;Landroid/graphics/Rect;Landroid/graphics/RectF;Landroid/graphics/Paint;)V",&[O(bitmap.as_obj()),O(&JObject::null()),O(&rect),O(&self.p)])?;
        if rad > 0. {
            self.restore()?;
        }
        Ok(())
    }
    fn timeline(
        &mut self,
        [x, y, w, h]: Frame,
        p: f64,
        buffer: music::stream::BufferDisplay,
        elapsed: f64,
    ) -> Result<()> {
        let cy = y + h / 2.;
        let played = p.clamp(0., 1.) * w;
        self.rect([x, cy - 2., w, 4.], 2., 0xffffff21)?;
        if buffer.show_shimmer() {
            let span = (w * 0.32).min(94.);
            let left = (elapsed / 1.45).fract() * (w + span) - span;
            let start = left.max(0.);
            let end = (left + span).min(w);
            self.rect([x + start, cy - 2., end - start, 4.], 2., 0xffffff62)?;
        } else {
            self.rect([x, cy - 2., buffer.fraction * w, 4.], 2., 0xffffff5c)?;
        }
        self.rect([x, cy - 2., played, 4.], 2., WHITE)?;
        self.rect([x + played - 4., cy - 4., 8., 8.], 4., WHITE)
    }
    fn slider(&mut self, [x, y, w, h]: Frame, p: f64) -> Result<()> {
        let y = y + h / 2.;
        let a = p.clamp(0., 1.) * w;
        self.rect([x, y - 2., w, 4.], 2., DIM)?;
        self.rect([x, y - 2., a, 4.], 2., WHITE)?;
        self.rect([x + a - 4., y - 4., 8., 8.], 4., WHITE)
    }
}
// A smooth background needs no screen-resolution texture. Keep one
// downsampled bitmap and rebuild it only when its palette or orbit changes.
#[derive(Default)]
pub(super) struct Lighting {
    pub(super) blend: performance::PaletteBlend,
    key: Option<(
        i32,
        i32,
        music::palette::Placement,
        music::palette::Palette,
        u32,
    )>,
    bitmap: Option<GlobalRef>,
    pixels: Vec<i32>,
    array: Option<GlobalRef>,
}
impl Lighting {
    fn draw(
        &mut self,
        b: &mut Brush,
        w: f64,
        h: f64,
        placement: music::palette::Placement,
        colors: music::palette::Palette,
        phase: f64,
    ) -> Result<()> {
        let cell = if placement.animated(false) { 7. } else { 5. };
        let width = (w / cell).ceil().clamp(1., 256.) as i32;
        let height = (h / cell).ceil().clamp(1., 320.) as i32;
        let (colors, frame) = if placement.animated(false) {
            (
                self.blend.sample(colors, Instant::now()),
                (phase * 1024.).floor() as u32,
            )
        } else {
            (colors, 0)
        };
        let key = (width, height, placement, colors, frame);
        if self.key != Some(key) {
            let e = &mut *b.e;
            if self.key.is_none_or(|k| (k.0, k.1) != (width, height)) {
                let cfg = e
                    .get_static_field(
                        "android/graphics/Bitmap$Config",
                        "ARGB_8888",
                        "Landroid/graphics/Bitmap$Config;",
                    )?
                    .l()?;
                let bitmap = e
                    .call_static_method(
                        "android/graphics/Bitmap",
                        "createBitmap",
                        "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
                        &[I(width), I(height), O(&cfg)],
                    )?
                    .l()?;
                self.bitmap = Some(e.new_global_ref(bitmap)?);
                self.pixels.resize((width * height) as usize, 0);
                self.array = Some(e.new_global_ref(e.new_int_array(width * height)?)?);
            }
            performance::glow(
                &mut self.pixels,
                width as usize,
                colors,
                placement,
                frame as f64 / 1024.,
            );
            let data: &jni::objects::JIntArray = self.array.as_ref().unwrap().as_obj().into();
            e.set_int_array_region(data, 0, &self.pixels)?;
            e.call_method(
                self.bitmap.as_ref().unwrap(),
                "setPixels",
                "([IIIIIII)V",
                &[O(data), I(0), I(width), I(0), I(0), I(width), I(height)],
            )?;
            self.key = Some(key);
        }
        b.image([0., 0., w, h], 0., self.bitmap.as_ref().unwrap())
    }
}
#[derive(Default)]
pub(super) struct Frost {
    sampled: Option<Instant>,
    bitmap: Option<GlobalRef>,
    size: (i32, i32),
    pixels: Vec<i32>,
    scratch: Vec<i32>,
    array: Option<GlobalRef>,
    target: Option<GlobalRef>,
}

impl Frost {
    // Replay the background and scrolling content only. The live controls
    // are painted afterwards at full resolution, never into this texture.
    fn draw(
        &mut self,
        b: &mut Brush,
        scene: &JObject,
        dock: crate::dock::Dock,
        w: f64,
        h: f64,
        home: bool,
    ) -> Result<()> {
        let span = h - dock.middle;
        if span <= 0. {
            return Ok(());
        }
        let width = (w * 0.28).ceil().clamp(1., 360.) as i32;
        let height = (span * 0.28).ceil().clamp(1., 100.) as i32;
        let e = &mut *b.e;
        if self.size != (width, height) {
            let config = e
                .get_static_field(
                    "android/graphics/Bitmap$Config",
                    "ARGB_8888",
                    "Landroid/graphics/Bitmap$Config;",
                )?
                .l()?;
            let value = e
                .call_static_method(
                    "android/graphics/Bitmap",
                    "createBitmap",
                    "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
                    &[I(width), I(height), O(&config)],
                )?
                .l()?;
            let target = e.new_object(
                "android/graphics/Canvas",
                "(Landroid/graphics/Bitmap;)V",
                &[O(&value)],
            )?;
            self.target = Some(e.new_global_ref(target)?);
            self.array = Some(e.new_global_ref(e.new_int_array(width * height)?)?);
            self.bitmap = Some(e.new_global_ref(value)?);
            self.size = (width, height);
            self.pixels.resize((width * height) as usize, 0);
            self.scratch.resize(self.pixels.len(), 0);
        }
        let bitmap = self.bitmap.as_ref().unwrap();
        let target = self.target.as_ref().unwrap().as_obj();
        e.call_method(target, "save", "()I", &[])?;
        e.call_method(target, "drawColor", "(I)V", &[I(0xff08080cu32 as i32)])?;
        e.call_method(
            target,
            "scale",
            "(FF)V",
            &[f(width as f64 / w), f(height as f64 / span)],
        )?;
        e.call_method(target, "translate", "(FF)V", &[f(0.), f(-dock.middle)])?;
        e.call_method(
            target,
            "drawPicture",
            "(Landroid/graphics/Picture;)V",
            &[O(scene)],
        )?;
        e.call_method(target, "restore", "()V", &[])?;
        let data: &jni::objects::JIntArray = self.array.as_ref().unwrap().as_obj().into();
        let region = [O(&**data), I(0), I(width), I(0), I(0), I(width), I(height)];
        e.call_method(bitmap, "getPixels", "([IIIIIII)V", &region)?;
        e.get_int_array_region(data, 0, &mut self.pixels)?;
        crate::dock::frost(
            &mut self.pixels,
            &mut self.scratch,
            width as usize,
            dock.fade * height as f64 / span,
            home,
        );
        e.set_int_array_region(data, 0, &self.pixels)?;
        e.call_method(bitmap, "setPixels", "([IIIIIII)V", &region)?;
        self.sampled = Some(Instant::now());
        b.image([0., dock.middle, w, span], 0., bitmap)
    }
}
impl Brush<'_, '_> {
    fn wordmark(&mut self, a: Frame, dot: ui::ConnectionDot, theme: ui::Theme) -> Result<()> {
        let [x, y, w, h] = a;
        let name = ui::WORDMARK.replace('\u{0307}', "");
        let (prefix, _) = name.split_once('ı').unwrap();
        let ink = if theme == ui::Theme::Vice {
            0xffc457ff
        } else {
            theme.accent()
        };
        let size = 25.0_f64.min(w / 4.7);
        self.label(a, &name, size, 0.4, ink, Align::Left)?;
        let e = &mut *self.e;
        let n = e.new_string(prefix)?;
        let advance = e
            .call_method(&self.p, "measureText", "(Ljava/lang/String;)F", &[O(&n)])?
            .f()? as f64;
        let rect = e.new_object("android/graphics/Rect", "()V", &[])?;
        let mut bounds = |letter: &str| -> Result<[f64; 3]> {
            let s = e.new_string(letter)?;
            e.call_method(
                &self.p,
                "getTextBounds",
                "(Ljava/lang/String;IILandroid/graphics/Rect;)V",
                &[O(&s), I(0), I(1), O(&rect)],
            )?;
            Ok([
                e.get_field(&rect, "left", "I")?.i()? as f64,
                e.get_field(&rect, "right", "I")?.i()? as f64,
                e.get_field(&rect, "top", "I")?.i()? as f64,
            ])
        };
        let [left, right, stem] = bounds("ı")?;
        let [_, _, top] = bounds("i")?;
        let radius = ((right - left) * 0.54).clamp(size * 0.073, size * 0.093);
        let cx = x + advance + (left + right) * 0.5;
        let cy = y + h / 2. + size * 0.35 + top.min(stem - 2. * radius - 1.3) + radius;
        self.tint(match dot {
            ui::ConnectionDot::Online => 0x34c759ff,
            ui::ConnectionDot::Limited => 0xff9500ff,
            ui::ConnectionDot::Checking => 0x007affff,
            ui::ConnectionDot::Offline => 0x8e8e93ff,
        })?;
        self.e.call_method(
            self.canvas,
            "drawCircle",
            "(FFFLandroid/graphics/Paint;)V",
            &[f(cx), f(cy), f(radius), O(&self.p)],
        )?;
        Ok(())
    }
}

impl Native {
    fn request_cover(&mut self, id: &str, size: i32) {
        if self.app.preview {
            return;
        }
        let track = self.app.db.tracks.get(id);
        if let Some(ticket) = self.art.request(id, size, track.is_some()) {
            let url = track
                .and_then(music::covers::server_url)
                .unwrap_or_else(|| Request::new(Job::Cover(id.into()), Value::Null).path);
            self.task(Work::Art(
                id.to_owned(),
                url,
                track.cloned().map(Box::new),
                size,
                ticket,
                self.art.lease(id),
            ));
        }
    }
    fn cover(&mut self, b: &mut Brush, a: Frame, id: &str, r: f64) -> Result<()> {
        self.request_cover(
            id,
            performance::cover_size(a[2], self.app.db.queue.current() == Some(id)),
        );
        if let Some(bitmap) = self.art.get(id) {
            return b.image(a, r, bitmap);
        }
        b.rect(a, r, 0x353544ff)?;
        b.icon(a, "brand", a[2] * 0.33, 0xffffff60)
    }
    // A regular play button can also open Full. Only the fixed dock
    // supports paging and expansion gestures.
    fn fixed_item(&mut self, b: &mut Brush, a: Frame, item: Item) -> Result<()> {
        if matches!(item, Item::Tap(Action::Go(Page::Full), _)) {
            self.hits.push((a, Target::Mini));
            Ok(())
        } else {
            self.item(b, a, item)
        }
    }

    fn draw_overlays(&mut self, b: &mut Brush, layer: &Layer) -> Result<()> {
        self.hits.truncate(layer.hit_count);
        let mut opacity = 1.;
        if let Some((mut frame, mut radius)) = layer.artwork {
            if let Some((art, offset_x, offset_y)) = layer.inline {
                if let Some(id) = self.app.db.queue.current().map(str::to_owned) {
                    let show = self.app.db.lyrics.get(&id).is_some_and(|l| {
                        l.inline_visible(self.app.db.queue.position, self.app.playing)
                    });
                    let progress = self.cover_motion.update(self.app.gen, show, Instant::now());
                    frame = performance::cover_frame(art, progress);
                    frame[0] += offset_x;
                    frame[1] += offset_y;
                    radius = radius.min(frame[2] * 0.12);
                    // Only reveal text once the bottom edge has cleared the lyric slot.
                    opacity = ((progress - 0.80) * 5.).clamp(0., 1.);
                }
            }
            if let Some(id) = self.app.db.queue.current().map(str::to_owned) {
                let other = self
                    .pager
                    .as_ref()
                    .and_then(|p| Some((p.neighbour()?.to_owned(), p.offset)));
                if let Some((song, offset)) = other {
                    b.clip(frame)?;
                    let (left, right) = pager::artwork_pages(frame, offset);
                    self.cover(b, left, &id, radius)?;
                    self.cover(b, right, &song, radius)?;
                    b.restore()?;
                } else {
                    self.cover(b, frame, &id, radius)?;
                }
            }
        }
        for (area, node) in &layer.overlays {
            if matches!(node, Item::InlineLyric(_)) {
                b.opacity = opacity;
            }
            self.fixed_item(b, *area, node.clone())?;
            b.opacity = 1.;
        }
        Ok(())
    }

    pub(super) fn draw(&mut self, e: &mut JNIEnv, clock_only: bool) -> Result<()> {
        let surface = self.surface.as_ref().unwrap().clone();
        let canvas = if self.hardware {
            match e.call_method(
                &surface,
                "lockHardwareCanvas",
                "()Landroid/graphics/Canvas;",
                &[],
            ) {
                Ok(value) => Some(value.l()?),
                Err(_) => {
                    clear(e);
                    self.hardware = false;
                    None
                }
            }
        } else {
            None
        };
        let canvas = match canvas {
            Some(canvas) => canvas,
            None => e
                .call_method(
                    &surface,
                    "lockCanvas",
                    "(Landroid/graphics/Rect;)Landroid/graphics/Canvas;",
                    &[O(&JObject::null())],
                )?
                .l()?,
        };
        if canvas.is_null() {
            return Ok(());
        }
        let result = self.draw_layers(e, &canvas, clock_only);
        if result.is_err() {
            let _ = e.exception_describe();
            clear(e)
        }
        e.call_method(
            &surface,
            "unlockCanvasAndPost",
            "(Landroid/graphics/Canvas;)V",
            &[O(&canvas)],
        )?;
        result
    }
    fn draw_layers<'j>(
        &mut self,
        e: &mut JNIEnv<'j>,
        canvas: &JObject<'j>,
        clock_only: bool,
    ) -> Result<()> {
        if std::mem::take(&mut self.expand_mini) && self.app.page == Page::Full {
            // Record the incoming player and draw its first folded frame under
            // one surface lock. Never post a fullscreen frame before opening.
            e.call_method(canvas, "save", "()I", &[])?;
            let previous = self.layer.take();
            self.draw_scene(e, canvas, false)?;
            e.call_method(canvas, "restore", "()V", &[])?;
            if !self.expand() {
                return Ok(());
            }
            // Reuse the outgoing scene if its cached picture is still valid.
            self.layer = previous;
        }
        if self.fold.is_none() || self.app.page != Page::Full {
            return self.draw_scene(e, canvas, clock_only);
        }
        // Render the actual destination at its saved scroll position. Leave
        // navigation and playback untouched until the release is committed.
        let (page, scroll) = self.app.history.last().cloned().unwrap_or((Page::Home, 0.));
        let current = std::mem::replace(&mut self.app.page, page);
        let offset = std::mem::replace(&mut self.app.scroll, scroll);
        let result = self.draw_scene(e, canvas, true);
        self.app.page = current;
        self.app.scroll = offset;
        result
    }
    fn draw_scene<'j>(
        &mut self,
        e: &mut JNIEnv<'j>,
        canvas: &JObject<'j>,
        clock_only: bool,
    ) -> Result<()> {
        e.with_local_frame(256, |e| {
            let canvas = e.new_local_ref(canvas)?;
            let width = e.call_method(&canvas, "getWidth", "()I", &[])?.i()? as f64;
            let height = e.call_method(&canvas, "getHeight", "()I", &[])?.i()? as f64;
            let res = e
                .call_method(
                    &self.activity,
                    "getResources",
                    "()Landroid/content/res/Resources;",
                    &[],
                )?
                .l()?;
            let dm = e
                .call_method(
                    &res,
                    "getDisplayMetrics",
                    "()Landroid/util/DisplayMetrics;",
                    &[],
                )?
                .l()?;
            self.scale = (e.get_field(dm, "density", "F")?.f()? as f64)
                .min(width / 350.)
                .max(0.5);
            let (w, h) = (width / self.scale, height / self.scale);
            e.call_method(&canvas, "scale", "(FF)V", &[f(self.scale), f(self.scale)])?;
            e.call_method(&canvas, "drawColor", "(I)V", &[I(0xff08080cu32 as i32)])?;
            let p = e.new_object("android/graphics/Paint", "(I)V", &[I(7)])?;
            let mut b = Brush {
                e,
                canvas: &canvas,
                resources: res,
                opacity: 1.,
                labels: std::mem::take(&mut self.labels),
                icons: std::mem::take(&mut self.icons),
                p,
            };
            let home = self.app.page == Page::Home;
            let phase = self.orbit.phase(Instant::now());
            if let Some(layer) = self.layer.take().filter(|l| {
                clock_only
                    && l.size == (w, h)
                    && l.page == self.app.page
                    && l.generation == self.app.gen
                    && l.playing == self.app.playing
                    && self.menu.is_empty()
                    && self.edit.is_none()
            }) {
                if home {
                    self.lights.draw(
                        &mut b,
                        w,
                        h,
                        music::palette::Placement::Perimeter,
                        layer.palette,
                        phase,
                    )?;
                }
                b.e.call_method(
                    &canvas,
                    "drawPicture",
                    "(Landroid/graphics/Picture;)V",
                    &[O(&layer.picture)],
                )?;
                if let Some(dock) = layer.dock.filter(|_| !home) {
                    if let Some(bitmap) = self.frost.bitmap.as_ref() {
                        b.image([0., dock.middle, w, h - dock.middle], 0., bitmap)?;
                    }
                }
                self.draw_overlays(&mut b, &layer)?;
                self.draw_reveal(&mut b, w, h)?;
                self.draw_services(&mut b, w, h)?;
                self.draw_fold_and_guide(&mut b, w, h)?;
                self.icons = b.icons;
                self.labels = b.labels;
                self.layer = Some(layer);
                return Ok(());
            }
            let moving = (self.drag.is_some() && self.pager.is_none() && self.fold.is_none())
                || self.fling.is_some()
                || self.snap.is_some();
            let reuse = moving
                && self.edit.is_none()
                && (self.app.page.collection()
                    || home && self.app.scroll > 0.
                    || matches!(
                        self.app.page,
                        Page::Queue | Page::Search | Page::Catalog | Page::Track(_)
                    ));
            let ScrollLayout {
                scene,
                ids,
                mut windows,
            } = self.layout.take().filter(|_| reuse).unwrap_or_else(|| {
                self.app.db.session.services.now = now();
                let ids = self.app.ids();
                self.app.db.session.home.defer_shelves =
                    self.app.page == Page::Home && self.app.scroll <= 0.;
                let scene = ui::scene(&self.app.model(&ids), w, h, 35., 32.);
                self.app.db.session.home.defer_shelves = false;
                ScrollLayout {
                    scene,
                    ids,
                    windows: HashMap::new(),
                }
            });
            self.art.begin_frame();
            if let Some(key) = scene.background.as_deref() {
                self.request_cover(key, performance::LARGE);
            }
            let dock = crate::dock::Dock::from_nodes(&scene.fixed);
            self.guide =
                if home
                    && self.app.signed()
                    && self.app.coach < ui::coach::STEPS
                    && self.app.scroll <= 1.
                    && self.fold.is_none()
                {
                    ui::coach::play_button(&scene).zip(scene.fixed.iter().find_map(|(f, item)| {
                        matches!(item, Item::MiniPlayerOutline).then_some(*f)
                    }))
                } else {
                    None
                };
            let cacheable = !moving
                && self.edit.is_none()
                && self.menu.is_empty()
                && (if home {
                    self.app.scroll == 0.
                } else {
                    self.app.page.collection()
                        || matches!(
                            self.app.page,
                            Page::Library
                                | Page::Search
                                | Page::Queue
                                | Page::Catalog
                                | Page::Lists
                                | Page::Track(_)
                        )
                });
            // The player has no dock. Keep transport buttons, labels and
            // backdrop in one Picture while the clock and lyrics advance.
            let player = self.app.page.is_player()
                && self.menu.is_empty()
                && self.edit.is_none()
                && dock.is_none()
                && scene.height <= scene.viewport[3] + 0.5;
            let inline = if player {
                scene.content.iter().find_map(|(_, item)| match item {
                    Item::InlineLyric(art) => Some((*art, scene.viewport[0], scene.viewport[1])),
                    _ => None,
                })
            } else {
                None
            };
            if inline.is_none() {
                self.cover_motion = Default::default();
            }
            let mut artwork = None;
            let mut overlays = vec![];
            // The blurred strip changes slowly. During motion send most frames
            // straight to the hardware canvas, avoiding a full Picture replay
            // on the CPU. Always resample on release and on navigation.
            let reuse_frost = moving
                && !home
                && self.frost.bitmap.is_some()
                && self
                    .frost
                    .sampled
                    .is_some_and(|t| t.elapsed().as_millis() < 80);
            let recording = if player || dock.is_some() && (!home || cacheable) && !reuse_frost {
                let e = &mut *b.e;
                let picture = e.new_object("android/graphics/Picture", "()V", &[])?;
                let plane = e
                    .call_method(
                        &picture,
                        "beginRecording",
                        "(II)Landroid/graphics/Canvas;",
                        &[I(w.ceil() as i32), I(h.ceil() as i32)],
                    )?
                    .l()?;
                Some((picture, plane))
            } else {
                None
            };
            self.hits.clear();
            self.viewport = scene.viewport[3];
            self.max_scroll = (scene.height - self.viewport).max(0.);
            if let Some(offset) = scene.queue_focus {
                let index = self.app.db.queue.index;
                if self.queue_index != Some(index) {
                    self.app.scroll = offset;
                }
                self.queue_index = Some(index);
            } else if !matches!(
                self.app.page,
                Page::Track(_) | Page::SaveQueue | Page::ClearQueue
            ) {
                self.queue_index = None;
            }
            self.app.scroll = self.app.scroll.clamp(0., self.max_scroll);
            let vice = self.app.db.theme == ui::Theme::Vice;
            use music::palette::Placement;
            let position = if home {
                Placement::Perimeter
            } else if self.app.page.is_player() {
                Placement::Bottom
            } else {
                Placement::Top
            };
            let palette = scene
                .background
                .as_deref()
                .and_then(|id| self.art.palette(id))
                .unwrap_or(if vice {
                    [[1., 0.26, 0.62], [0.49, 0.19, 1.]]
                } else {
                    music::palette::FALLBACK
                });
            if !home {
                if let Some((_, plane)) = &recording {
                    b.canvas = plane;
                }
            }
            if self.app.db.theme == ui::Theme::Standard
                && matches!(
                    self.app.page,
                    Page::Account
                        | Page::Devices
                        | Page::Identity
                        | Page::Widgets
                        | Page::Features
                        | Page::Equalizer
                )
            {
                b.gradient(
                    [0., 0., w, h],
                    0.,
                    [0x292929ff, 0x070707ff, 0x000000ff],
                    true,
                )?;
            } else if !home
                && self.app.db.theme == ui::Theme::Standard
                && scene.background.is_none()
                && self.app.page.backdrop_lighting().is_some()
            {
                let base = if player { 0x161616ff } else { 0x0e1013ff };
                b.gradient([0., 0., w, h], 0., [base, 0x060606ff, 0x000000ff], true)?;
            } else {
                self.lights.draw(&mut b, w, h, position, palette, phase)?;
            }
            if home {
                if let Some((_, plane)) = &recording {
                    b.canvas = plane;
                }
                let mut stars = [0f32; 116];
                let mut n = 0;
                for i in 0..58 {
                    let x = (i * 317 % 997) as f64 * w / 997. + 0.6;
                    let y = (i * 379 % 977) as f64 * h / 977. + 0.6;
                    if let Some(panel) = dock {
                        let t = ((y - panel.middle) / panel.fade.max(1.)).clamp(0., 1.);
                        if t > 0. {
                            let alpha = (73. * (1. - t * t * (3. - 2. * t))).round() as u32;
                            if alpha > 0 {
                                b.rect([x - 0.6, y - 0.6, 1.2, 1.2], 0.6, 0xffffff00 | alpha)?;
                            }
                            continue;
                        }
                    }
                    stars[n] = x as f32;
                    stars[n + 1] = y as f32;
                    n += 2;
                }
                let points = b.e.new_float_array(n as i32)?;
                b.e.set_float_array_region(&points, 0, &stars[..n])?;
                b.tint(0xffffff49)?;
                b.e.call_method(&b.p, "setStrokeWidth", "(F)V", &[f(1.2)])?;
                b.e.call_method(
                    b.canvas,
                    "drawPoints",
                    "([FLandroid/graphics/Paint;)V",
                    &[O(&points), O(&b.p)],
                )?;
            }
            if let Some(sheet) = scene.sheet {
                if self.app.page.tall_sheet() {
                    let [x, y, sw, sh] = sheet;
                    let top_round = [x, y, sw, sh + 30.];
                    if matches!(self.app.page, Page::Identity | Page::TransferList) {
                        b.gradient(top_round, 30., [0x202020ff, 0x101010ff, 0x000000ff], true)?;
                        b.rect([x + (sw - 60.) * 0.5, y + 6., 60., 4.], 2., 0xffffff55)?;
                    } else {
                        b.rect(top_round, 30., 0x0b0b0bff)?;
                    }
                } else if self.app.page.settings() || self.app.page.support_panel() {
                    let r = if self.app.page.settings() { 35. } else { 32. };
                    b.rect(sheet, r, 0x28282eef)?;
                    b.outline(sheet, r, 0xffffff55, 0.7)?;
                } else {
                    b.gradient(sheet, 42., [0x303030ee, 0x070707f4, 0x101010fa], true)?;
                }
            }
            let [vx, vy, _, _] = scene.viewport;
            let mut viewport = match dock {
                Some(dock) if self.max_scroll > 0. => {
                    dock.content_viewport(scene.viewport, home, h)
                }
                _ => scene.viewport,
            };
            // Leave the animated backdrop intact under the pinned filter row.
            // Clip both the shelves and their hit areas below it.
            let pinned = home
                .then(|| {
                    scene.content.iter().rev().find_map(|(f, item)| match item {
                        Item::HomeFilters(k) if self.app.scroll >= f[1] => Some((f[3], *k)),
                        _ => None,
                    })
                })
                .flatten();
            if let Some((height, _)) = pinned {
                viewport[1] += height;
                viewport[3] = (viewport[3] - height).max(0.);
            }
            let visible = viewport[3];
            let top = viewport[1];
            b.clip(viewport)?;
            self.field_index = 0;
            for (section, (frame, item)) in scene.content.iter().enumerate() {
                let mut a = *frame;
                if let Item::Input(_, value, _) | Item::TextArea(value, true) = item {
                    if self.app.fields.len() == self.field_index {
                        self.app.fields.push(value.clone());
                    }
                    self.field_index += 1;
                }
                a[0] += vx;
                a[1] += vy - self.app.scroll;
                if pinned.is_some() && matches!(item, Item::HomeFilters(_)) {
                    continue;
                }
                if a[1] + a[3] < top || a[1] >= top + visible {
                    continue;
                }
                let (rows, positions) = match item {
                    Item::Rows(rows) => (rows, None),
                    Item::PlayedRows(rows, map) => (rows, Some(map)),
                    Item::HomeShelf(row) => {
                        self.shelf(&mut b, a, row)?;
                        continue;
                    }
                    Item::Cover(_, radius) if player && self.app.page == Page::Full => {
                        artwork = Some((a, *radius));
                        continue;
                    }
                    Item::Timeline
                    | Item::Time(_)
                    | Item::InlineLyric(_)
                    | Item::LyricLine(_)
                    | Item::Spinner
                        if player =>
                    {
                        overlays.push((a, item.clone()));
                        continue;
                    }
                    Item::LiveLine | Item::Spinner if home && recording.is_some() => {
                        overlays.push((a, item.clone()));
                        continue;
                    }
                    other => {
                        if let Some(panel) = dock.filter(|_| !home && self.max_scroll > 0.) {
                            b.opacity = crate::dock::opacity(panel, a);
                        }
                        self.item(&mut b, a, other.clone())?;
                        b.opacity = 1.;
                        continue;
                    }
                };
                let indices = rows.window(top - a[1], visible);
                windows.retain(|(s, first), _| *s != section || indices.contains(first));
                for range in rows.blocks(indices) {
                    let [left, y, width, height] = rows.block_frame(a, &range);
                    if y + height < top || y >= top + visible {
                        continue;
                    }
                    let block = windows.entry((section, range.start)).or_insert_with(|| {
                        let mut nodes = rows.paint_mapped(
                            &self.app.model(&ids),
                            [0., 0., width, height],
                            range,
                            positions.map(Vec::as_slice),
                        );
                        for (f, _) in &mut nodes {
                            f[1] -= y - a[1];
                        }
                        let covers = nodes
                            .iter()
                            .filter_map(|(frame, node)| match node {
                                Item::Cover(id, _) => Some((
                                    id.clone(),
                                    None,
                                    performance::cover_size(
                                        frame[2],
                                        self.app.db.queue.current() == Some(id),
                                    ),
                                )),
                                _ => None,
                            })
                            .collect();
                        RowBlock {
                            nodes,
                            covers,
                            painted: None,
                        }
                    });
                    // Retain three rows at a time during a drag. Rows entering
                    // the dock still use per-element opacity and the live blur.
                    let cache = reuse
                        && rows.columns == 1
                        && dock.is_none_or(|d| y + height <= d.middle - d.fade - 12.);
                    if cache {
                        for (id, version, size) in &mut block.covers {
                            self.request_cover(id, *size);
                            let current = self.art.image_version(id);
                            if current != *version {
                                *version = current;
                                block.painted = None;
                            }
                        }
                        if block.painted.is_none() {
                            let picture = b.e.new_object("android/graphics/Picture", "()V", &[])?;
                            let plane =
                                b.e.call_method(
                                    &picture,
                                    "beginRecording",
                                    "(II)Landroid/graphics/Canvas;",
                                    &[I(width.ceil() as i32), I(height.ceil() as i32)],
                                )?
                                .l()?;
                            let mut block_brush = Brush {
                                p: b.e.new_local_ref(&b.p)?,
                                resources: b.e.new_local_ref(&b.resources)?,
                                e: &mut *b.e,
                                canvas: &plane,
                                opacity: 1.,
                                labels: std::mem::take(&mut b.labels),
                                icons: std::mem::take(&mut b.icons),
                            };
                            let first_hit = self.hits.len();
                            for (frame, node) in &block.nodes {
                                self.item(&mut block_brush, *frame, node.clone())?;
                            }
                            b.icons = block_brush.icons;
                            b.labels = block_brush.labels;
                            b.e.call_method(&picture, "endRecording", "()V", &[])?;
                            block.painted = Some((
                                b.e.new_global_ref(picture)?,
                                self.hits.split_off(first_hit),
                            ));
                        }
                        if let Some((picture, hits)) = &block.painted {
                            b.e.call_method(b.canvas, "save", "()I", &[])?;
                            b.e.call_method(b.canvas, "translate", "(FF)V", &[f(left), f(y)])?;
                            b.e.call_method(
                                b.canvas,
                                "drawPicture",
                                "(Landroid/graphics/Picture;)V",
                                &[O(picture)],
                            )?;
                            b.restore()?;
                            for (frame, hit) in hits {
                                let mut frame = *frame;
                                frame[0] += left;
                                frame[1] += y;
                                if frame[1] < top {
                                    frame[3] -= top - frame[1];
                                    frame[1] = top;
                                }
                                if frame[3] > 0. {
                                    self.hits.push((frame, hit.clone()));
                                }
                            }
                        }
                        continue;
                    }
                    for (frame, node) in &block.nodes {
                        let mut cell = *frame;
                        cell[0] += left;
                        cell[1] += y;
                        if cell[1] + cell[3] >= top && cell[1] < top + visible {
                            if let Some(panel) = dock {
                                b.opacity = crate::dock::opacity(panel, cell);
                            }
                            self.item(&mut b, cell, node.clone())?;
                            b.opacity = 1.;
                        }
                    }
                }
            }
            b.restore()?;
            if let Some((height, filter)) = pinned {
                for (f, _) in &mut self.hits {
                    if f[1] < top {
                        f[3] -= top - f[1];
                        f[1] = top;
                    }
                }
                self.hits.retain(|(f, _)| f[3] > 0.);
                self.item(
                    &mut b,
                    [vx, vy, viewport[2], height],
                    Item::HomeFilters(filter),
                )?;
            }
            if let (Some((picture, _)), Some(dock)) = (&recording, dock.filter(|_| !home)) {
                b.e.call_method(picture, "endRecording", "()V", &[])?;
                b.canvas = &canvas;
                b.e.call_method(
                    &canvas,
                    "drawPicture",
                    "(Landroid/graphics/Picture;)V",
                    &[O(picture)],
                )?;
                self.frost.draw(&mut b, picture, dock, w, h, home)?;
            } else if let Some(panel) = dock.filter(|_| reuse_frost) {
                if let Some(bitmap) = self.frost.bitmap.as_ref() {
                    b.image([0., panel.middle, w, h - panel.middle], 0., bitmap)?;
                }
            }
            if let Some(dock) = dock {
                // Underlapping rows must never steal a touch from the dock.
                let top = dock.middle - dock.fade;
                self.hits.retain(|(f, _)| f[1] < top);
                for (f, _) in &mut self.hits {
                    f[3] = f[3].min(top - f[1]);
                }
            }
            let content_hits = self.hits.len();
            for (a, item) in &scene.fixed {
                if home
                    && recording.is_some()
                    && (matches!(item, Item::Ring | Item::Spinner)
                        || self.pager.is_some() && matches!(item, Item::MiniPlayerOutline))
                {
                    overlays.push((*a, item.clone()));
                } else {
                    self.fixed_item(&mut b, *a, item.clone())?
                }
            }
            if let Some((picture, _)) = recording.as_ref().filter(|_| cacheable || player) {
                let hit_count = if home || player {
                    self.hits.len()
                } else {
                    content_hits
                };
                if home || player {
                    b.e.call_method(picture, "endRecording", "()V", &[])?;
                    b.canvas = &canvas;
                    b.e.call_method(
                        &canvas,
                        "drawPicture",
                        "(Landroid/graphics/Picture;)V",
                        &[O(picture)],
                    )?;
                } else {
                    overlays = scene.fixed.clone();
                }
                let layer = Layer {
                    picture: b.e.new_global_ref(picture)?,
                    heart: if self.app.page == Page::Library {
                        scene.content.iter().find_map(|([x, y, w, h], item)| {
                            matches!(item, Item::FavoriteHeart).then_some([
                                x + vx,
                                y + vy - self.app.scroll,
                                *w,
                                *h,
                            ])
                        })
                    } else {
                        None
                    },
                    size: (w, h),
                    page: self.app.page.clone(),
                    inline,
                    artwork,
                    dock,
                    palette,
                    overlays,
                    hit_count,
                    generation: self.app.gen,
                    playing: self.app.playing,
                };
                if home || player {
                    self.draw_overlays(&mut b, &layer)?;
                }
                self.layer = Some(layer);
            }
            if reuse {
                self.layout = Some(ScrollLayout {
                    scene,
                    ids,
                    windows,
                });
            }
            if !self.menu.is_empty() {
                self.hits.clear();
                b.rect([0., 0., w, h], 0., 0x000000aa)?;
                let y = h - 54. - self.menu.len() as f64 * 53.;
                b.rect([12., y - 10., w - 24., h - y - 2.], 26., 0x25252aff)?;
                for (i, (s, a)) in self.menu.iter().enumerate() {
                    let frame = [24., y + i as f64 * 53., w - 48., 50.];
                    b.text(frame, s, 17., true, WHITE, true)?;
                    self.hits.push((frame, Target::Cmd(a.clone())))
                }
            }
            self.draw_reveal(&mut b, w, h)?;
            self.draw_services(&mut b, w, h)?;
            self.draw_fold_and_guide(&mut b, w, h)?;
            self.dirty |= self.art.end_frame(self.app.db.queue.current());
            self.icons = b.icons;
            self.labels = b.labels;
            Ok(())
        })
    }
    fn shelf(&mut self, b: &mut Brush, a: Frame, row: &ui::HomeShelf) -> Result<()> {
        let [x, y, w, _] = a;
        let layout = crate::feed::Shelf::new(a, row.cards.len(), row.featured());
        let side = layout.side;
        let offset = self
            .app
            .db
            .session
            .home_offsets
            .get(&row.section)
            .copied()
            .unwrap_or_default();
        self.hits.push((a, Target::Shelf(row.section, layout.max)));
        for (i, card) in row.cards.iter().enumerate() {
            let frame = layout.card(i, offset);
            let [left, _, width, h] = frame;
            if left + width < x || left > x + w {
                continue;
            }
            let (ax, ay, tx, ty, tw) = if layout.featured {
                b.gradient(frame, 26., [0x514b5bde, 0x2a2732df, 0x1e1e27df], true)?;
                b.outline(frame, 26., 0xffffff25, 0.8)?;
                b.icon(
                    [left + width - 40., y, 30., h],
                    "chevron.right",
                    15.,
                    0xffffffbb,
                )?;
                (left + 14., y + 14., left + 124., y + 38., width - 161.)
            } else {
                (left, y, left, y + side + 7., side)
            };
            let art = [ax, ay, side, side];
            if matches!(card.action, Action::Go(Page::Likes)) {
                b.gradient(art, 20., [0x5833baff, 0xb583eaff, 0xf5c4e6ff], true)?;
                b.icon(art, "heart.fill", side * 0.40, WHITE)?;
            } else {
                if let Some(id) = &card.cover {
                    self.request_cover(
                        id,
                        performance::cover_size(side, self.app.db.queue.current() == Some(id)),
                    );
                }
                if let Some(bitmap) = card.cover.as_deref().and_then(|id| self.art.get(id)) {
                    b.image(art, 20., bitmap)?;
                } else {
                    let colors = [
                        [0x552c69ff, 0x353363ff, 0x16223cff],
                        [0x335064ff, 0x24465eff, 0x191535ff],
                        [0x96475aff, 0x673058ff, 0x321f39ff],
                    ];
                    b.gradient(art, 20., colors[i % 3], true)?;
                    b.icon(art, "music.note.list", side * 0.32, 0xffffffab)?;
                }
                if let Action::Go(ref page) = card.action {
                    b.round_clip(art, 20., false)?;
                    b.gradient(
                        [ax, ay + side * 0.52, side, side * 0.48],
                        0.,
                        [0x07070a00, 0x07070a64, 0x07070ac9],
                        false,
                    )?;
                    b.restore()?;
                    b.icon(
                        [ax + 10., ay + side - 36., 26., 26.],
                        if matches!(page, Page::Mix(_)) {
                            "waveform"
                        } else {
                            "music.note.list"
                        },
                        18.,
                        WHITE,
                    )?;
                } else if card.cover.is_some()
                    && card.cover.as_deref() == self.app.db.queue.current()
                {
                    let badge = [ax + 10., ay + side - 42., 32., 32.];
                    b.rect(badge, 16., 0x121217c0)?;
                    b.outline(badge, 16., 0xffffff33, 0.8)?;
                    b.icon(badge, "waveform", 16., WHITE)?;
                }
            }
            b.outline(art, 20., 0xffffff20, 0.7)?;
            b.label(
                [tx, ty, tw, 21.],
                &card.title,
                if layout.featured { 17. } else { 15. },
                0.34,
                WHITE,
                Align::Left,
            )?;
            b.label(
                [tx, ty + 23., tw, 19.],
                &card.subtitle,
                13.,
                0.06,
                0xffffff9e,
                Align::Left,
            )?;
            self.hits.push((frame, Target::Cmd(card.action.clone())));
        }
        Ok(())
    }
    fn item(&mut self, b: &mut Brush, a: Frame, item: Item) -> Result<()> {
        let [x, y, w, h] = a;
        let pos = self.app.db.queue.position;
        let duration = if matches!(
            item,
            Item::Ring | Item::Spinner | Item::Time(_) | Item::Timeline
        ) {
            self.app.observed_duration()
        } else {
            0.
        };
        let id = if matches!(
            item,
            MiniPlayerOutline | Deck | InlineLyric(_) | LiveLine | LyricLine(_)
        ) {
            self.app.db.queue.current().unwrap_or_default().to_owned()
        } else {
            String::new()
        };
        use Item::*;
        match item {
            CoachSpot(target) => b.spot(a, target)?,
            Panel(c, r, border) => {
                b.rect(a, r, c)?;
                if border != 0 {
                    b.outline(a, r, border, 0.8)?
                }
            }
            Wordmark(dot) => b.wordmark(a, dot, self.app.db.theme)?,
            Logo => {
                b.rect(a, 12., 0x131313ff)?;
                b.outline(a, 12., 0xffffff32, 0.8)?;
                b.label(a, "N", 28., 0.62, WHITE, Align::Center)?
            }
            Avatar => {
                if self.app.signed() && !self.app.preview {
                    if let Some(ticket) = self.art.request("@avatar", performance::SMALL, false) {
                        self.task(Work::Art(
                            "@avatar".into(),
                            Request::new(Job::Avatar, serde_json::Value::Null).path,
                            None,
                            performance::SMALL,
                            ticket,
                            self.art.lease("@avatar"),
                        ));
                    }
                    if let Some(bitmap) = self.art.get("@avatar") {
                        return b.image(a, w / 2., bitmap);
                    }
                }
                b.rect(a, w / 2., 0x000000ff)?;
                b.outline(a, w / 2., 0xffffff20, 0.8)?;
                b.label(a, "N", w * 0.48, 0.62, WHITE, Align::Center)?
            }
            FavoriteHeart => b.icon(a, "favorite", w * 1.09, WHITE)?,
            Symbol(name, sz, c) => {
                let scale = match name {
                    "house" | "house.fill" => 1.23,
                    "heart" | "heart.fill" | "play.fill" | "forward.end" | "backward.end"
                    | "line.3.horizontal" => 1.13,
                    "magnifyingglass" => 1.07,
                    _ => 1.,
                };
                let glyph = if name == "pause.fill" && sz == 17. {
                    "pause"
                } else {
                    name
                };
                b.icon(a, glyph, sz * scale, c)?
            }
            SectionIcon(_, name, sz) => b.icon(a, name, sz * 1.12, 0xffffffeb)?,
            Text(s, size, weight, c, center) => b.label(
                a,
                if s == music::preferences::VERSION {
                    concat!("Nightwell Music ", env!("CARGO_PKG_VERSION"), " (101)")
                } else {
                    &s
                },
                size,
                weight,
                c,
                if center { Align::Center } else { Align::Left },
            )?,
            Value(s, size, c) => b.label(a, &s, size, 0., c, Align::Right)?,
            LibraryIcon(c) => b.icon(a, "library", 24., c)?,
            // The dock is composited before the fixed controls.
            MiniBackdropBlur | DockShade { .. } => (),
            MiniPlayerOutline => {
                let theme = self.app.db.theme;
                let terminal = theme == ui::Theme::Terminal;
                let radius = if terminal { 3. } else { h * 0.5 };
                if self.app.page != Page::Home && !terminal {
                    b.rect(a, radius, 0x1010141f)?;
                }
                let rim = match theme {
                    ui::Theme::Terminal => {
                        [theme.accent() & 0xffffff33, theme.accent() & 0xffffff18, 0]
                    }
                    ui::Theme::Vice => [0xff30a8bf, 0x24f2ff6b, 0xff30a829],
                    _ => [0xffffff57, 0xffffff57, 0xffffff24],
                };
                b.style(true, 1.1)?;
                b.gradient(
                    [x + 0.55, y + 0.55, w - 1.1, h - 1.1],
                    radius - 0.55,
                    rim,
                    true,
                )?;
                b.style(false, 1.)?;
                if !id.is_empty() {
                    let offset = self.pager.as_ref().map_or(0., |p| p.offset);
                    let neighbour = self
                        .pager
                        .as_ref()
                        .and_then(|p| p.neighbour())
                        .map(str::to_owned);
                    let compact = w < 350. || h < 60.;
                    let width = w - if h < 60. {
                        104.
                    } else if compact {
                        106.
                    } else {
                        111.
                    };
                    // Move text inside its own window. Both full thumbnails
                    // cross-fade within the capsule, away from the buttons.
                    for (song, distance) in
                        [(Some(id), -offset), (neighbour, offset.signum() - offset)]
                    {
                        let Some(song) = song else { continue };
                        let page = ui::mini_page(width, h, distance, false);
                        if page.opacity <= 0.001 {
                            continue;
                        }
                        let [ax, ay, side, _] = page.artwork;
                        b.opacity = page.opacity;
                        self.cover(
                            b,
                            [x + ax, y + ay, side, side],
                            &song,
                            if terminal { 3. } else { 14. },
                        )?;
                        let [left, _, tw, _] = page.text_window;
                        let tx = x + left + page.text_x;
                        let (title, artist) = ui::track_names(&self.app.db, &song);
                        if offset != 0. {
                            b.clip([x + left, y, tw, h])?;
                        }
                        b.label(
                            [tx, y + h / 2. - if compact { 19. } else { 20. }, tw, 20.],
                            &title,
                            if compact { 12. } else { 14. },
                            0.3,
                            if terminal { theme.accent() } else { WHITE },
                            Align::Left,
                        )?;
                        b.label(
                            [tx, y + h / 2. + if compact { 0. } else { 1. }, tw, 20.],
                            &artist,
                            if compact { 10. } else { 12. },
                            0.,
                            0xffffffa6,
                            Align::Left,
                        )?;
                        if offset != 0. {
                            b.restore()?;
                        }
                        b.opacity = 1.;
                    }
                }
            }
            Ring | Spinner => {
                b.outline(a, w / 2., 0xffffff38, 2.2)?;
                b.style(true, 2.7)?;
                b.tint(match self.app.db.theme {
                    ui::Theme::Vice => 0x24f2ffff,
                    ui::Theme::Terminal => self.app.db.theme.accent(),
                    _ => 0xfffffff5,
                })?;
                let loading = self.app.loading || self.app.playing && self.mix.waiting;
                let (progress, pending) = music::playback::mini_progress(
                    pos,
                    duration,
                    loading.then_some(self.mix.buffered * duration),
                );
                let spin = matches!(item, Spinner) || pending;
                let turn = if spin {
                    (self.animation_start.elapsed().as_secs_f64() * 300.) % 360.
                } else {
                    -90.
                };
                b.e.call_method(
                    b.canvas,
                    "drawArc",
                    "(FFFFFFZLandroid/graphics/Paint;)V",
                    &[
                        f(x),
                        f(y),
                        f(x + w),
                        f(y + h),
                        f(turn),
                        f(if spin { 95. } else { progress * 360. }),
                        Z(0),
                        O(&b.p),
                    ],
                )?;
                b.style(false, 1.)?
            }
            TrackOutline(state) => {
                let active = state == ui::TrackState::Playing;
                let border = [x + 3., y + 3., w - 6., h - 6.];
                let tint = self.app.db.theme.accent() & 0xffffff00;
                if active {
                    b.style(true, 1.45)?;
                    b.gradient(border, 15., [tint | 0x24, tint | 0xe0, tint | 0x24], true)?;
                    b.style(false, 1.)?;
                } else {
                    b.outline(border, 15., tint | 0x30, 0.75)?;
                }
                if active {
                    for (i, height) in [7., 15., 11.].into_iter().enumerate() {
                        b.rect(
                            [x + 2. + i as f64 * 2.7, y + (h - height) / 2., 1.5, height],
                            0.75,
                            WHITE,
                        )?;
                    }
                }
            }
            ScrollTitle(s) => {
                if self.app.scroll
                    > if matches!(self.app.page, Page::Artist(_)) {
                        80.
                    } else {
                        12.
                    }
                {
                    b.text(a, &s, 20., true, WHITE, true)?
                }
            }
            Cover(key, r) => self.cover(b, a, &key, r)?,
            Portrait(name) => {
                let key = format!("portrait:{name}");
                if !self.app.preview && !name.trim().is_empty() {
                    let size = performance::cover_size(w, false);
                    if let Some(ticket) = self.art.request(&key, size, false) {
                        self.task(Work::Art(
                            key.clone(),
                            Request::new(Job::Portrait(name.clone()), serde_json::Value::Null).path,
                            None,
                            size,
                            ticket,
                            self.art.lease(&key),
                        ));
                    }
                }
                if let Some(bitmap) = self.art.get(&key) {
                    return b.image(a, w / 2., bitmap);
                }
                b.rect(a, w / 2., 0x30374eff)?;
                b.text(
                    a,
                    &name.chars().take(1).collect::<String>(),
                    w * 0.4,
                    true,
                    WHITE,
                    true,
                )?
            }
            Tap(Action::SaveNickname, label) => {
                let enabled =
                    music::preferences::nickname_changed(&self.app.db.nickname, &self.app.input(0));
                b.rect(a, 15., if enabled { 0xffffff34 } else { 0xffffff10 })?;
                b.outline(a, 15., 0xffffff29, 0.7)?;
                b.text(
                    a,
                    &label,
                    15.,
                    true,
                    if enabled { WHITE } else { SOFT },
                    true,
                )?;
                if enabled {
                    self.hits.push((a, Target::Cmd(Action::SaveNickname)))
                }
            }
            Tap(action, _) => self.hits.push((a, Target::Cmd(action))),
            TextArea(value, false) => b.text(a, &value, 16., false, WHITE, false)?,
            Input(_, _, _) | TextArea(..) => {
                let (label, secret, multiline) = match item {
                    Input(l, _, b) => (l, b, false),
                    TextArea(..) => ("Сообщение", false, true),
                    _ => unreachable!(),
                };
                let i = self.field_index.saturating_sub(1);
                let s = self.app.input(i);
                let shown = if secret {
                    "•".repeat(s.chars().count())
                } else if multiline {
                    s.replace('\r', "\n")
                } else {
                    s.replace(['\r', '\n'], " ")
                };
                if let Some(editor) = self.edit.as_mut().filter(|v| v.index == i) {
                    let offset = if secret {
                        // Each mask glyph represents one Unicode scalar, even
                        // when Android counted two UTF-16 units for that scalar.
                        s.encode_utf16()
                            .take(editor.cursor)
                            .filter(|v| !(0xdc00..=0xdfff).contains(v))
                            .count()
                    } else {
                        editor.cursor
                    };
                    editor.layout = b.input(a, &shown, offset, multiline, &mut editor.scroll)?;
                } else {
                    b.text(
                        a,
                        if s.is_empty() { label } else { &shown },
                        16.,
                        false,
                        if s.is_empty() { SOFT } else { WHITE },
                        false,
                    )?;
                }
                self.hits.push((a, Target::Edit(i, label.into(), secret)))
            }
            Time(end) => b.label(
                a,
                &if end {
                    timeline::remaining(duration, pos)
                } else {
                    music::playback::clock(pos)
                },
                12.,
                0.2,
                0xffffffbe,
                if end { Align::Right } else { Align::Left },
            )?,
            Timeline => {
                let buffer = music::stream::BufferDisplay::new(
                    pos,
                    duration,
                    self.mix.buffered * duration,
                    self.app.loading || self.app.playing && self.mix.waiting,
                );
                b.timeline(
                    a,
                    music::playback::fraction(pos, duration),
                    buffer,
                    self.animation_start.elapsed().as_secs_f64(),
                )?;
                self.hits.push((a, Target::Seek))
            }
            Adjust(key) => {
                let (min, max) = key.range();
                let settings = &self.app.db.settings;
                b.text(
                    [x + w - 70., y, 70., 26.],
                    &key.label(settings),
                    14.,
                    true,
                    SOFT,
                    true,
                )?;
                let track = [x, y + 26., w, h - 26.];
                b.slider(track, ((key.read(settings) - min) / (max - min)) as f64)?;
                self.hits.push((track, Target::Slider(key)))
            }
            Parameter(key) => {
                let ed = &self.app.db.session.editor;
                let (min, max, _) = ed.range(key);
                b.text([x, y, w - 88., 21.], key.title(), 14., false, SOFT, false)?;
                b.text(
                    [x + w - 86., y, 86., 21.],
                    &key.detail(ed.value(key)),
                    13.,
                    true,
                    WHITE,
                    true,
                )?;
                b.slider(
                    [x, y + 19., w, h - 19.],
                    (ed.value(key) - min) / (max - min).max(0.01),
                )?;
                self.hits.push((a, Target::Param(key)))
            }
            Route => {
                let name = self
                    .app
                    .live
                    .remote()
                    .map(|d| d.label(None))
                    .unwrap_or_else(|| self.output.local_label().to_owned());
                let caption = if self.app.notice.is_empty() {
                    self.app.model(&[]).playing_caption()
                } else {
                    None
                };
                let title_h = if caption.is_some() || !self.app.notice.is_empty() {
                    23.
                } else {
                    h
                };
                b.text([x, y, w, title_h], &name, 14., true, WHITE, true)?;
                if let Some(caption) = caption {
                    b.text([x, y + 23., w, 20.], &caption, 12.5, false, SOFT, true)?
                }
            }
            SleepClock => b.text(
                a,
                &music::playback::clock(self.app.sleep.saturating_sub(now()) as f64),
                18.,
                true,
                WHITE,
                true,
            )?,
            InlineLyric(_) | LiveLine | LyricLine(_) => {
                let pos = self.lyric_time();
                if let Some(l) = self.app.db.lyrics.get(&id) {
                    // InlineLyric is a layout slot, even while the large cover
                    // occupies it on pause or during remote playback.
                    if matches!(item, InlineLyric(_) | LiveLine)
                        && !l.inline_visible(pos, self.app.playing)
                    {
                        return Ok(());
                    }
                    let n = if let LyricLine(i) = item { i } else { 0 };
                    if n == 0 {
                        if let Some(index) = l.active(pos) {
                            let size = match self.app.page {
                                Page::Home => ui::LyricStyle::HOME.0,
                                Page::Karaoke => (w / 12.).clamp(20., 28.),
                                _ => ui::LyricStyle::INLINE.0,
                            };
                            b.words(a, &self.app, &id, index, size, pos)?;
                            if matches!(item, InlineLyric(_)) && b.opacity > 0.5 {
                                self.hits.push((a, Target::Cmd(Action::ToggleLyrics)));
                            }
                        }
                    } else if let Some(line) = l
                        .active(pos)
                        .map_or_else(|| usize::try_from(n - 1).ok(), |i| i.checked_add_signed(n))
                        .and_then(|i| l.timed().get(i))
                    {
                        b.text(
                            a,
                            &line.text,
                            (w / 16.).clamp(16., 22.),
                            true,
                            0xffffff66,
                            true,
                        )?;
                    }
                }
            }
            HomeFilters(filter) => {
                for (key, name, frame) in crate::feed::filters(a) {
                    let active = key == filter;
                    if active {
                        b.rect(frame, 16., 0xffffff22)?;
                        b.outline(frame, 16., 0xffffff14, 0.7)?;
                    }
                    b.label(
                        frame,
                        name,
                        14.,
                        if active { 0.28 } else { 0.14 },
                        if active { 0xfffffff0 } else { 0xffffffa8 },
                        Align::Center,
                    )?;
                    self.hits.push((
                        [frame[0], y + 6., frame[2], 46.],
                        Target::Cmd(Action::HomeFilterChoice(key)),
                    ));
                }
            }
            HomeShelf(row) => self.shelf(b, a, &row)?,
            Story(card) => {
                b.rect(a, 24., 0x212232ff)?;
                b.text(
                    [x + 12., y + h * 0.29, w - 24., 45.],
                    card.title,
                    20.,
                    true,
                    SOFT,
                    true,
                )?;
                b.text(
                    [x + 12., y + h * 0.48, w - 24., 70.],
                    &card.value,
                    26.,
                    true,
                    card.tint,
                    true,
                )?
            }
            ThemeArt(t, selected) => {
                b.rect(a, 18., t.accent() & 0xffffff56)?;
                if selected {
                    b.outline(a, 18., WHITE, 2.)?
                }
            }
            Deck => self.cover(b, a, &id, 20.)?,
            Fragment => {
                let ed = &self.app.db.session.editor;
                b.text(
                    a,
                    &format!(
                        "Фрагмент · {}",
                        music::personal::timestamp(ed.end - ed.start)
                    ),
                    15.,
                    false,
                    SOFT,
                    true,
                )?
            }
            Rows(_) | PlayedRows(..) => (),
        }
        Ok(())
    }
}

pub(super) fn cards(
    e: &mut JNIEnv,
    ctx: &JObject,
    rows: Vec<music::identity::Card>,
) -> Result<Vec<u8>> {
    let config = e
        .get_static_field(
            "android/graphics/Bitmap$Config",
            "ARGB_8888",
            "Landroid/graphics/Bitmap$Config;",
        )?
        .l()?;
    let height = 208 + rows.len() as i32 * 320;
    let bmp = e
        .call_static_method(
            "android/graphics/Bitmap",
            "createBitmap",
            "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
            &[I(1080), I(height), O(&config)],
        )?
        .l()?;
    let canvas = e.new_object(
        "android/graphics/Canvas",
        "(Landroid/graphics/Bitmap;)V",
        &[O(&bmp)],
    )?;
    let resources = e
        .call_method(
            ctx,
            "getResources",
            "()Landroid/content/res/Resources;",
            &[],
        )?
        .l()?;
    let p = e.new_object("android/graphics/Paint", "(I)V", &[I(7)])?;
    let mut b = Brush {
        e,
        canvas: &canvas,
        p,
        resources,
        opacity: 1.,
        labels: Default::default(),
        icons: HashMap::new(),
    };
    b.rect([0., 0., 1080., height as f64], 0., 0x0d0c14ff)?;
    b.icon([48., 40., 96., 96.], "brand", 72., WHITE)?;
    b.text(
        [166., 40., 870., 96.],
        &format!("Nightwell  ·  {}", rows[0].period),
        46.,
        true,
        WHITE,
        false,
    )?;
    for (i, row) in rows.iter().enumerate() {
        let y = 160. + 320. * i as f64;
        b.rect([48., y, 984., 296.], 52., (row.tint & 0xffffff00) | 0x78)?;
        b.icon([92., y + 40., 60., 60.], row.icon, 52., WHITE)?;
        b.text(
            [174., y + 34., 800., 72.],
            row.title,
            42.,
            true,
            SOFT,
            false,
        )?;
        b.text(
            [98., y + 108., 888., 162.],
            &row.value,
            58.,
            true,
            WHITE,
            false,
        )?;
    }
    files::encode_bitmap(e, &bmp, "PNG")
}

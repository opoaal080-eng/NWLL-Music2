use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Align {
    Left,
    Center,
    Right,
}
impl Align {
    pub(super) fn offset(self, space: f64) -> f64 {
        match self {
            Self::Left => 0.,
            Self::Center => space * 0.5,
            Self::Right => space,
        }
    }
}

#[derive(Default)]
pub(super) struct Styles {
    fonts: HashMap<i32, GlobalRef>,
    gradients: HashMap<(u64, u64, [u32; 3]), GlobalRef>,
}

impl Brush<'_, '_> {
    // Match the UIKit weight scale with system fonts. The numeric overload
    // of Typeface.create was added in API 28.
    pub(super) fn font(&mut self, weight: f64) -> Result<i32> {
        let weight = if weight >= 0.55 {
            800
        } else if weight >= 0.35 {
            700
        } else if weight >= 0.25 {
            600
        } else if weight >= 0.1 {
            500
        } else {
            400
        };
        if let std::collections::hash_map::Entry::Vacant(slot) =
            self.labels.styles.fonts.entry(weight)
        {
            let e = &mut self.e;
            let sdk = e
                .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
                .i()?;
            let font = if sdk >= 28 {
                e.call_static_method(
                    "android/graphics/Typeface",
                    "create",
                    "(Landroid/graphics/Typeface;IZ)Landroid/graphics/Typeface;",
                    &[O(&JObject::null()), I(weight), Z(0)],
                )?
                .l()?
            } else {
                let name = e.new_string(if weight == 500 {
                    "sans-serif-medium"
                } else {
                    "sans-serif"
                })?;
                e.call_static_method(
                    "android/graphics/Typeface",
                    "create",
                    "(Ljava/lang/String;I)Landroid/graphics/Typeface;",
                    &[O(&name), I(i32::from(weight >= 600))],
                )?
                .l()?
            };
            slot.insert(e.new_global_ref(font)?);
        }
        self.e.call_method(
            &self.p,
            "setTypeface",
            "(Landroid/graphics/Typeface;)Landroid/graphics/Typeface;",
            &[O(&self.labels.styles.fonts[&weight])],
        )?;
        Ok(weight)
    }

    // Cache shaders in card-local coordinates so scrolling only translates
    // the canvas. A zero horizontal span gives a vertical fade.
    pub(super) fn gradient(
        &mut self,
        [x, y, w, h]: Frame,
        radius: f64,
        palette: [u32; 3],
        diagonal: bool,
    ) -> Result<()> {
        let dx = if diagonal { w } else { 0. };
        let key = (dx.to_bits(), h.to_bits(), palette);
        let cache = &mut self.labels.styles.gradients;
        if !cache.contains_key(&key) {
            if cache.len() >= 32 {
                cache.clear();
            }
            let e = &mut self.e;
            let clamp = e
                .get_static_field(
                    "android/graphics/Shader$TileMode",
                    "CLAMP",
                    "Landroid/graphics/Shader$TileMode;",
                )?
                .l()?;
            let colors = e.new_int_array(3)?;
            e.set_int_array_region(&colors, 0, &palette.map(color))?;
            let shader = e.new_object(
                "android/graphics/LinearGradient",
                "(FFFF[I[FLandroid/graphics/Shader$TileMode;)V",
                &[
                    f(0.),
                    f(0.),
                    f(dx),
                    f(h),
                    O(&colors),
                    O(&JObject::null()),
                    O(&clamp),
                ],
            )?;
            cache.insert(key, e.new_global_ref(shader)?);
        }
        let signature = "(Landroid/graphics/Shader;)Landroid/graphics/Shader;";
        self.e
            .call_method(&self.p, "setShader", signature, &[O(&cache[&key])])?;
        self.e.call_method(self.canvas, "save", "()I", &[])?;
        self.e
            .call_method(self.canvas, "translate", "(FF)V", &[f(x), f(y)])?;
        self.rect([0., 0., w, h], radius, WHITE)?;
        self.restore()?;
        self.e
            .call_method(&self.p, "setShader", signature, &[O(&JObject::null())])?;
        Ok(())
    }
}

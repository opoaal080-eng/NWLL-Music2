use super::*;
use crate::palette::{extract, OrbitClock, OrbitProbe, Palette, Placement, Rgb, FALLBACK, SIDE};
use std::ffi::c_void;

// Core Graphics only rasterizes the thumbnail. Hue grouping and animation
// paths are shared with the host-side Rust tests.
type Handle = *mut c_void;
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGColorSpaceCreateDeviceRGB() -> Handle;
    fn CGColorSpaceRelease(space: Handle);
    fn CGBitmapContextCreate(
        data: Handle,
        w: usize,
        h: usize,
        bits: usize,
        stride: usize,
        space: Handle,
        info: u32,
    ) -> Handle;
    fn CGContextSetInterpolationQuality(ctx: Handle, quality: i32);
    fn CGContextDrawImage(ctx: Handle, bounds: NSRect, image: Handle);
    fn CGContextRelease(ctx: Handle);
}
unsafe fn sample(path: &Path) -> Option<Palette> {
    let image: Obj =
        msg_send![class!(UIImage),imageWithContentsOfFile:&*ns(&path.to_string_lossy())];
    if image.is_null() {
        return None;
    }
    let thumb: Option<Owned> =
        msg_send![image,imageByPreparingThumbnailOfSize:NSSize::new(192.,192.)];
    let thumb = thumb?;
    let cg_image: Handle = msg_send![&*thumb, CGImage];
    if cg_image.is_null() {
        return None;
    }
    let mut pixels = vec![0u8; SIDE * SIDE * 4];
    let space = CGColorSpaceCreateDeviceRGB();
    if space.is_null() {
        return None;
    }
    // kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big.
    let ctx = CGBitmapContextCreate(
        pixels.as_mut_ptr().cast(),
        SIDE,
        SIDE,
        8,
        SIDE * 4,
        space,
        0x4001,
    );
    CGColorSpaceRelease(space);
    if ctx.is_null() {
        return None;
    }
    CGContextSetInterpolationQuality(ctx, 3);
    CGContextDrawImage(ctx, rect([0., 0., SIDE as f64, SIDE as f64]), cg_image);
    CGContextRelease(ctx);
    extract(&pixels)
}

struct Lamp {
    layer: Owned,
    probe: OrbitProbe,
    tint: usize,
    opacity: f64,
}
// A single paced path, with each lamp offset by one sixth of a lap.
// Reinstalling a single animation keeps it in phase with its neighbours.
unsafe fn orbit(layer: &AnyObject, i: usize, [w, h]: [f64; 2], phase: f64) {
    let path: Obj = msg_send![class!(NSMutableArray), array];
    for [x, y] in [[0., 0.], [w, 0.], [w, h], [0., h], [0., 0.]] {
        let point: Obj = msg_send![class!(NSValue),valueWithCGPoint:NSPoint::new(x,y)];
        let _: () = msg_send![path,addObject:point];
    }
    let a: Obj = msg_send![class!(CAKeyframeAnimation),animationWithKeyPath:&*ns("position")];
    let _: () = msg_send![a,setValues:path];
    let _: () = msg_send![a,setCalculationMode:&*ns("paced")];
    let _: () = msg_send![a,setDuration:OrbitClock::PERIOD];
    let _: () = msg_send![a,setTimeOffset:(phase + i as f64/6.).fract()*OrbitClock::PERIOD];
    let _: () = msg_send![a,setRepeatCount:f32::MAX];
    let _: () = msg_send![layer,addAnimation:a,forKey:&*ns("orbit")];
}

unsafe fn colors(rgb: Rgb, opacity: f64) -> Obj {
    let gradient: Obj = msg_send![class!(NSMutableArray), array];
    let [r, g, b] = rgb.map(|c| (c * 255.).round() as u8);
    for a in [1., 0.62, 0.19, 0.025, 0.] {
        let color = cg(u32::from_be_bytes([
            r,
            g,
            b,
            (a * opacity * 255.).round() as u8,
        ]));
        let _: () = msg_send![gradient,addObject:color];
    }
    gradient
}
#[derive(Default)]
pub(in crate::ios) struct Lighting {
    lamps: Vec<Lamp>,
    placement: Option<Placement>,
    pub(in crate::ios) clock: OrbitClock,
    orbit_size: Option<[f64; 2]>,
    current: Option<Palette>,
    active: Option<String>,
    cache: std::collections::HashMap<String, Palette>,
    pending: Option<(String, Receiver<Option<Palette>>)>,
}
impl Lighting {
    pub(in crate::ios) fn unmount(&mut self) {
        self.lamps.clear();
        self.orbit_size = None;
        self.active = None;
    }
    pub(super) unsafe fn mount(
        &mut self,
        parent: Obj,
        f: Frame,
        mode: Placement,
        track: Option<&str>,
        winter: bool,
    ) {
        let [_, _, w, h] = f;
        let reduce = UIAccessibilityIsReduceMotionEnabled().as_bool();
        let animated = mode.animated(reduce);
        self.orbit_size = animated.then_some([w, h]);
        let phase = if animated {
            self.clock.phase(Instant::now())
        } else {
            0.
        };
        let changed = self.placement.replace(mode) == Some(Placement::Bottom);
        self.active = track.map(str::to_owned);
        let palette = track.and(self.current).unwrap_or(FALLBACK);
        let host = panel(parent, f, 0., 0, 0);
        let _: () = msg_send![host,setClipsToBounds:true];
        let positions: Obj = msg_send![class!(NSMutableArray), array];
        for stop in [0., 0.24, 0.60, 0.86, 1.] {
            let value: Obj = msg_send![class!(NSNumber),numberWithDouble:stop];
            let _: () = msg_send![positions,addObject:value];
        }
        for i in 0..mode.count() {
            let light = mode.light(i, w, h, phase, reduce);
            let r = light.radius;
            let [x, y] = light.center;
            let opacity = light.opacity * if winter { 0.67 } else { 1. };
            let l: Owned = msg_send![class!(CAGradientLayer), layer];
            let _: () = msg_send![&*l,setFrame:rect([x-r,y-r,2.*r,2.*r])];
            let _: () = msg_send![&*l,setType:&*ns("radial")];
            let _: () = msg_send![&*l,setStartPoint:NSPoint::new(0.5,0.5)];
            let _: () = msg_send![&*l,setEndPoint:NSPoint::new(1.,1.)];
            let _: () = msg_send![&*l,setLocations:positions];
            let _: () = msg_send![&*l,setColors:colors(palette[light.tint],opacity)];
            let _: () = msg_send![layer(host),addSublayer:&*l];
            if animated && i < 6 {
                orbit(&l, i, [w, h], phase);
            }
            self.lamps.push(Lamp {
                layer: l,
                probe: OrbitProbe::default(),
                tint: light.tint,
                opacity,
            });
        }
        if animated && changed {
            animation(layer(host), "opacity", 0., 1., 0.65, false)
        }
    }
    // Called by the existing foreground tick, even with no track or pending artwork.
    pub(in crate::ios) unsafe fn check_orbits(&mut self) {
        let Some(size) = self.orbit_size else { return };
        if self.clock.paused() || UIAccessibilityIsReduceMotionEnabled().as_bool() {
            return;
        }
        let key = ns("orbit");
        let phase = self.clock.phase(Instant::now());
        for (i, lamp) in self.lamps.iter_mut().take(6).enumerate() {
            let layer = &*lamp.layer;
            let installed: Obj = msg_send![layer,animationForKey:&*key];
            let shown: Obj = msg_send![layer, presentationLayer];
            let position = (!shown.is_null()).then(|| {
                let p: NSPoint = msg_send![shown, position];
                [p.x, p.y]
            });
            if lamp.probe.needs_restart(!installed.is_null(), position) {
                orbit(layer, i, size, phase);
            }
        }
    }

    pub(in crate::ios) fn invalidate(&mut self, id: &str) {
        self.cache.remove(id);
        if self.pending.as_ref().is_some_and(|(key, _)| key == id) {
            self.pending = None
        }
    }
    pub(in crate::ios) unsafe fn update(&mut self, dir: &Path) {
        if let Some((id, rx)) = &self.pending {
            match rx.try_recv() {
                Ok(value) => {
                    if self.cache.len() >= 64 {
                        self.cache.clear()
                    }
                    self.cache.insert(id.clone(), value.unwrap_or(FALLBACK));
                    self.pending = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(_) => {}
            }
        }
        let Some(id) = &self.active else { return };
        let Some(&next) = self.cache.get(id) else {
            if self.pending.is_none() {
                let file = crate::covers::displayed(dir, id);
                if file.is_file() {
                    let (tx, rx) = channel();
                    self.pending = Some((id.clone(), rx));
                    std::thread::spawn(move || {
                        let value = objc2::rc::autoreleasepool(|_| sample(&file));
                        let _ = tx.send(value);
                    });
                }
            }
            return;
        };
        if self.current == Some(next) {
            return;
        }
        self.current = Some(next);
        let animated = self
            .placement
            .is_some_and(|mode| mode.animated(UIAccessibilityIsReduceMotionEnabled().as_bool()));
        let _: () = msg_send![class!(CATransaction), begin];
        let _: () = msg_send![class!(CATransaction),setDisableActions:true];
        for lamp in &self.lamps {
            let l = &*lamp.layer;
            let dest = colors(next[lamp.tint], lamp.opacity);
            if animated {
                let shown: Obj = msg_send![l, presentationLayer];
                let from: Obj = if shown.is_null() {
                    msg_send![l, colors]
                } else {
                    msg_send![shown, colors]
                };
                let a: Obj =
                    msg_send![class!(CABasicAnimation),animationWithKeyPath:&*ns("colors")];
                let _: () = msg_send![a,setFromValue:from];
                let _: () = msg_send![a,setToValue:dest];
                let _: () = msg_send![a,setDuration:1.25f64];
                let _: () = msg_send![l,addAnimation:a,forKey:&*ns("palette")];
            }
            let _: () = msg_send![l,setColors:dest];
        }
        let _: () = msg_send![class!(CATransaction), commit];
    }
}

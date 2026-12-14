use super::*;
use crate::ui::{ConnectionDot, TrackState, DOT_INDEX, WORDMARK};
use objc2_foundation::NSRange;
use std::ffi::c_void;

pub(super) unsafe fn wordmark(parent: Obj, f: Frame, dot: ConnectionDot, theme: Theme) {
    let tint: Obj = match dot {
        ConnectionDot::Online => msg_send![class!(UIColor), systemGreenColor],
        ConnectionDot::Limited => msg_send![class!(UIColor), systemOrangeColor],
        ConnectionDot::Offline => msg_send![class!(UIColor), systemGrayColor],
        ConnectionDot::Checking => msg_send![class!(UIColor), systemBlueColor],
    };
    let ink = if theme == Theme::Vice {
        0xffc457ff
    } else {
        theme.accent()
    };
    let v = label(parent, f, 25., 0.4, ink, 0);
    let raw: Obj = msg_send![class!(NSMutableAttributedString), alloc];
    let name: Owned = Retained::from_raw(msg_send![raw,initWithString:&*ns(WORDMARK)]).unwrap();
    let all = NSRange::new(0, WORDMARK.encode_utf16().count());
    let font: Obj = msg_send![v, font];
    let _: () = msg_send![&*name,addAttribute:NSFontAttributeName,value:font,range:all];
    let _: () =
        msg_send![&*name,addAttribute:NSForegroundColorAttributeName,value:color(ink),range:all];
    let _: () = msg_send![&*name,addAttribute:NSForegroundColorAttributeName,value:tint,range:NSRange::new(DOT_INDEX,1)];
    let _: () = msg_send![v,setMinimumScaleFactor:0.8f64];
    let _: () = msg_send![v,setAttributedText:&*name];
    let _: () = msg_send![v,setAccessibilityLabel:&*ns("Nightwell")];
}

unsafe fn stroke(host: Obj, bounds: Frame, path: *const c_void, width: f64, tint: u32) {
    let shape: Obj = msg_send![class!(CAShapeLayer), layer];
    let _: () = msg_send![shape,setFrame:rect(bounds)];
    let _: () = msg_send![shape,setPath:path];
    let _: () = msg_send![shape,setLineWidth:width];
    let _: () = msg_send![shape,setFillColor:cg(0)];
    let _: () = msg_send![shape,setStrokeColor:cg(tint)];
    let _: () = msg_send![host,addSublayer:shape];
}

// A single rounded path defines both the stroke mask and the paced animation.
// Core Animation moves the lights without timers or per-frame rasterization.
pub(super) unsafe fn outline(parent: Obj, f: Frame, state: TrackState, theme: Theme) {
    let [_, _, w, h] = f;
    if w.min(h) <= 8. {
        return;
    }
    let playing = state == TrackState::Playing;
    let (primary, secondary) = if theme == Theme::Vice {
        (0x24f2ffff, 0xff30a8ff)
    } else {
        (theme.accent(), theme.accent())
    };
    let host = layer(panel(parent, f, 0., 0, 0));
    let frame = [0., 0., w, h];
    let r = 15_f64.min(w.min(h) * 0.5 - 3.);
    let curve: Obj = msg_send![class!(UIBezierPath),bezierPathWithRoundedRect:rect([3.,3.,w-6.,h-6.]),cornerRadius:r];
    let path: *const c_void = msg_send![curve, CGPath];
    stroke(
        host,
        frame,
        path,
        0.75,
        (primary & 0xffffff00) | if playing { 18 } else { 48 },
    );
    if !playing {
        return;
    }
    let surface: Obj = msg_send![class!(CALayer), layer];
    let mask: Obj = msg_send![class!(CALayer), layer];
    let _: () = msg_send![surface,setFrame:rect(frame)];
    let _: () = msg_send![mask,setFrame:rect(frame)];
    for (width, alpha) in [(5., 26), (3., 61), (1.45, 255)] {
        stroke(mask, frame, path, width, 0xffffff00 | alpha);
    }
    let _: () = msg_send![surface,setMask:mask];
    let _: () = msg_send![host,addSublayer:surface];
    let perimeter = 2. * (w + h - 12. - 4. * r) + std::f64::consts::TAU * r;
    let length = (0.26 * perimeter).clamp(90., 220.);
    let reduce = UIAccessibilityIsReduceMotionEnabled().as_bool();
    for (index, tint) in [primary, secondary].into_iter().enumerate() {
        let light: Obj = msg_send![class!(CAGradientLayer), layer];
        let _: () = msg_send![light,setType:&*ns("radial")];
        let _: () = msg_send![light,setBounds:rect([0.,0.,length,72.])];
        let y = if index == 0 { 3. } else { h - 3. };
        let _: () = msg_send![light,setPosition:NSPoint::new(w/2.,y)];
        let _: () = msg_send![light,setStartPoint:NSPoint::new(0.5,0.5)];
        let _: () = msg_send![light,setEndPoint:NSPoint::new(1.,1.)];
        let colors: Obj = msg_send![class!(NSMutableArray), array];
        let stops: Obj = msg_send![class!(NSMutableArray), array];
        for (at, alpha) in [
            (0., 255),
            (0.14, 247),
            (0.28, 222),
            (0.43, 166),
            (0.58, 99),
            (0.73, 41),
            (0.88, 9),
            (1., 0),
        ] {
            let n: Obj = msg_send![class!(NSNumber),numberWithDouble:at as f64];
            let _: () = msg_send![stops,addObject:n];
            let _: () = msg_send![colors,addObject:cg((tint & 0xffffff00)|alpha)];
        }
        let _: () = msg_send![light,setColors:colors];
        let _: () = msg_send![light,setLocations:stops];
        let _: () = msg_send![surface,addSublayer:light];
        if !reduce {
            let motion: Obj =
                msg_send![class!(CAKeyframeAnimation),animationWithKeyPath:&*ns("position")];
            let _: () = msg_send![motion,setPath:path];
            let _: () = msg_send![motion,setCalculationMode:&*ns("paced")];
            let _: () = msg_send![motion,setRotationMode:&*ns("auto")];
            let _: () = msg_send![motion,setDuration:4.2f64];
            let _: () = msg_send![motion,setTimeOffset:index as f64*2.1];
            let _: () = msg_send![motion,setRepeatCount:f32::MAX];
            let _: () =
                msg_send![light,addAnimation:motion,forKey:&*ns("nightwell.track.perimeter")];
        }
    }
}

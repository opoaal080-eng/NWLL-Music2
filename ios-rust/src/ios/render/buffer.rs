use super::*;
use crate::stream::BufferDisplay;

pub(super) struct BufferTrack {
    fill: Obj,
    shimmer: Obj,
    width: f64,
    travel: f64,
    moving: bool,
}
impl BufferTrack {
    pub(super) unsafe fn mount(
        parent: Obj,
        slider: Obj,
        [x, y, _, _]: Frame,
        theme: Theme,
    ) -> Self {
        let bounds: NSRect = msg_send![slider, bounds];
        let track: NSRect = msg_send![slider,trackRectForBounds:bounds];
        let width = track.size.width;
        let vice = theme == Theme::Vice;
        let base = panel(
            parent,
            [
                x + track.origin.x,
                y + track.origin.y + (track.size.height - 4.) / 2.,
                width,
                4.,
            ],
            2.,
            if vice { 0xff53a32b } else { 0xffffff21 },
            0,
        );
        let fill = panel(
            base,
            [0., 0., 0., 4.],
            2.,
            if vice { 0x24f2ff33 } else { 0xffffff5c },
            0,
        );
        let span = (width * 0.38).min(94.);
        let shimmer = panel(base, [(width - span) / 2., 0., span, 4.], 2., 0, 0);
        surface::gradient_axis(
            shimmer,
            [0., 0., span, 4.],
            &[0, if vice { 0x24f2ff90 } else { 0xffffff7b }, 0],
            NSPoint::new(0., 0.5),
            NSPoint::new(1., 0.5),
        );
        let _: () = msg_send![shimmer,setHidden:true];
        let _: () = msg_send![parent,bringSubviewToFront:slider];
        Self {
            fill,
            shimmer,
            width,
            travel: (width + span) * 0.5,
            moving: false,
        }
    }
    pub(super) unsafe fn update(&mut self, display: BufferDisplay) {
        let _: () = msg_send![self.fill,setFrame:rect([0.,0.,self.width*display.fraction,4.])];
        let moving = display.show_shimmer();
        if moving == self.moving {
            return;
        }
        self.moving = moving;
        let _: () = msg_send![self.shimmer,setHidden:!moving];
        let l = layer(self.shimmer);
        let key = ns("transform.translation.x");
        if !moving {
            let _: () = msg_send![l,removeAnimationForKey:&*key];
        } else if !UIAccessibilityIsReduceMotionEnabled().as_bool() {
            // One horizontal pass, restarting only when both edges are outside the track.
            let a: Obj = msg_send![class!(CABasicAnimation),animationWithKeyPath:&*key];
            let start: Obj = msg_send![class!(NSNumber),numberWithDouble:-self.travel];
            let end: Obj = msg_send![class!(NSNumber),numberWithDouble:self.travel];
            let _: () = msg_send![a,setFromValue:start];
            let _: () = msg_send![a,setToValue:end];
            let _: () = msg_send![a,setDuration:1.45f64];
            let _: () = msg_send![a,setRepeatCount:f32::MAX];
            let _: () = msg_send![l,addAnimation:a,forKey:&*key];
        }
    }
}

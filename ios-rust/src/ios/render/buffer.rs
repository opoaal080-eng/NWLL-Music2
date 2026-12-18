use super::*;
use crate::stream::BufferDisplay;

pub(super) struct BufferTrack {
    fill: Obj,
    shimmer: Obj,
    caption: Obj,
    width: f64,
    previous: Option<(bool, u64)>,
    moving: bool,
}
impl BufferTrack {
    pub(super) unsafe fn mount(
        parent: Obj,
        slider: Obj,
        [x, y, w, h]: Frame,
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
        surface::gradient(
            shimmer,
            [0., 0., span, 4.],
            &[0, if vice { 0x24f2ff90 } else { 0xffffff7b }, 0],
            true,
        );
        let _: () = msg_send![shimmer,setHidden:true];
        let _: () = msg_send![parent,bringSubviewToFront:slider];
        let caption = label(
            parent,
            [x + 56., y + h - 2., (w - 112.).max(0.), 16.],
            11.,
            0.12,
            0xffffff99,
            1,
        );
        let font: Obj =
            msg_send![class!(UIFont),monospacedDigitSystemFontOfSize:11f64,weight:0.12f64];
        let _: () = msg_send![caption,setFont:font];
        Self {
            fill,
            shimmer,
            caption,
            width,
            previous: None,
            moving: false,
        }
    }
    pub(super) unsafe fn update(&mut self, display: BufferDisplay) {
        let _: () = msg_send![self.fill,setFrame:rect([0.,0.,self.width*display.fraction,4.])];
        let moving = display.preparing && display.fraction == 0.;
        if moving != self.moving {
            self.moving = moving;
            let _: () = msg_send![self.shimmer,setHidden:!moving];
            let l = layer(self.shimmer);
            if moving {
                animation(
                    l,
                    "transform.translation.x",
                    -self.width * 0.64,
                    self.width * 0.64,
                    1.45,
                    true,
                );
            } else {
                let _: () = msg_send![l,removeAnimationForKey:&*ns("transform.translation.x")];
            }
        }
        let key = (display.preparing, (display.seconds * 10.).round() as u64);
        if self.previous != Some(key) {
            self.previous = Some(key);
            let _: () = msg_send![self.caption,setText:&*ns(&display.caption())];
        }
    }
}

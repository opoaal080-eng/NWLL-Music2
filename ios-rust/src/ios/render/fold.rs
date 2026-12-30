use super::*;
use ui::coach;

#[link(name = "Foundation", kind = "framework")]
extern "C" {
    // Core Foundation identifies this special mode by the system constant.
    static NSRunLoopCommonModes: *const NSString;
}

#[derive(Default)]
pub(crate) struct Fold {
    pub(super) mini: Option<Frame>,
    pub(super) behind: Option<Owned>,
    dim: Option<Owned>,
    opening: Option<Opening>,
    pub(super) from_mini: bool,
    progress: f64,
}

// Hold the actual previous screen in place until the first full player
// frame. The snapshot is only needed for a later interactive dismissal.
struct Opening {
    link: Owned,
    player: Owned,
    background: Owned,
    shade: Owned,
    bounds: NSRect,
    mini: Frame,
    started: Option<f64>,
}

impl Drop for Opening {
    fn drop(&mut self) {
        unsafe {
            let _: () = msg_send![&*self.link, invalidate];
            let v = Retained::as_ptr(&self.player) as Obj;
            apply(v, &self.shade, self.bounds, self.mini, 0.);
            let _: () = msg_send![v,setClipsToBounds:false];
            let _: () = msg_send![v,setUserInteractionEnabled:true];
            let _: () = msg_send![&*self.shade, removeFromSuperview];
            let _: () = msg_send![&*self.background, removeFromSuperview];
        }
    }
}

pub(crate) extern "C" fn step(_: &AnyObject, _: Sel, link: Obj) {
    with_app(|app| unsafe {
        let Some(opening) = app.fold.opening.as_mut() else {
            return;
        };
        if !std::ptr::eq(Retained::as_ptr(&opening.link), link) {
            return;
        }
        let now: f64 = msg_send![link, timestamp];
        let first = *opening.started.get_or_insert(now);
        let progress = coach::expansion_progress(now - first);
        if progress <= 0. {
            app.fold.opening = None;
            return;
        }
        let v = Retained::as_ptr(&opening.player) as Obj;
        apply(v, &opening.shade, opening.bounds, opening.mini, progress);
    });
}

impl Fold {
    pub(crate) fn finish_opening(&mut self) {
        self.opening = None;
    }

    pub(super) fn dragging(&self) -> bool {
        self.dim.is_some()
    }

    pub(super) fn moving(&self) -> bool {
        self.dragging() || self.expanding()
    }

    pub(super) fn expanding(&self) -> bool {
        self.opening.is_some()
    }

    pub(super) unsafe fn cancel(&mut self, width: f64, height: f64, bottom: f64) {
        if let Some(behind) = self.behind.as_deref() {
            let _: () = msg_send![behind, removeFromSuperview];
        }
        self.dim = None;
        self.opening = None;
        self.progress = 0.;
        if self.mini.is_some() {
            self.mini = Some(coach::dock_frame(width, height, bottom));
        }
    }

    pub(super) unsafe fn reset(&mut self) {
        if let Some(behind) = self.behind.take() {
            let _: () = msg_send![&*behind, removeFromSuperview];
        }
        *self = Self::default();
    }

    pub(super) unsafe fn attach(&self, parent: Obj, delegate: Obj, cover: Obj) {
        if self.behind.is_none() || UIAccessibilityIsReduceMotionEnabled().as_bool() {
            gesture(parent, delegate, 8);
            return;
        }
        let raw: Obj = msg_send![class!(UIPanGestureRecognizer), alloc];
        let pan: Owned =
            Retained::from_raw(msg_send![raw,initWithTarget:delegate,action:sel!(foldPlayer:)])
                .unwrap();
        let _: () = msg_send![&*pan,setMaximumNumberOfTouches:1usize];
        let _: () = msg_send![&*pan,setDelegate:delegate];
        let _: () = msg_send![parent,addGestureRecognizer:&*pan];
        if !cover.is_null() {
            let horizontal: Obj = msg_send![cover, panGestureRecognizer];
            let _: () = msg_send![horizontal,requireGestureRecognizerToFail:&*pan];
        }
    }

    pub(super) unsafe fn expand(
        &mut self,
        delegate: Obj,
        player: Owned,
        background: Owned,
        mini: Frame,
    ) {
        let v = Retained::as_ptr(&player) as Obj;
        let bounds: NSRect = msg_send![v, bounds];
        let shade = shade(v);
        let _: () = msg_send![v,setUserInteractionEnabled:false];
        let _: () = msg_send![&*background,setUserInteractionEnabled:false];
        apply(v, &shade, bounds, mini, 1.);
        let link: Owned = msg_send![class!(CADisplayLink),displayLinkWithTarget:delegate,selector:sel!(expandPlayer:)];
        let main: Obj = msg_send![class!(NSRunLoop), mainRunLoop];
        let _: () = msg_send![&*link,addToRunLoop:main,forMode:NSRunLoopCommonModes];
        self.opening = Some(Opening {
            link,
            player,
            background,
            shade,
            bounds,
            mini,
            started: None,
        });
    }

    pub(super) unsafe fn finish(&mut self, root: &AnyObject, old: Owned, mini: Frame) {
        self.opening = None;
        let v = Retained::as_ptr(&old) as Obj;
        let _: () = msg_send![v,setUserInteractionEnabled:false];
        let _: () = msg_send![root,addSubview:v];
        let dim = self.dim.take().unwrap_or_else(|| shade(v));
        let duration = coach::sheet_duration(self.progress, 1.);
        self.progress = 0.;
        let bounds: NSRect = msg_send![root, bounds];
        motion::animate(
            duration,
            move || apply(v, &dim, bounds, mini, 1.),
            move || {
                let _: () = msg_send![&*old, removeFromSuperview];
            },
        );
    }
}
unsafe fn shade(v: Obj) -> Owned {
    let dim: Owned = msg_send![class!(UIView), new];
    let bounds: NSRect = msg_send![v, bounds];
    let _: () = msg_send![&*dim,setFrame:bounds];
    let _: () = msg_send![&*dim,setBackgroundColor:color(0x17171bff)];
    let _: () = msg_send![&*dim,setUserInteractionEnabled:false];
    let _: () = msg_send![&*dim,setAlpha:0f64];
    let _: () = msg_send![v,setClipsToBounds:true];
    let _: () = msg_send![v,addSubview:&*dim];
    dim
}
unsafe fn apply(v: Obj, dim: &AnyObject, bounds: NSRect, mini: Frame, p: f64) {
    let (frame, r, dark, opacity) = coach::sheet(bounds.size.width, bounds.size.height, mini, p);
    let _: () = msg_send![v,setFrame:rect(frame)];
    let _: () = msg_send![layer(v),setCornerRadius:r];
    let _: () = msg_send![dim,setAlpha:dark];
    let peek: Obj = msg_send![dim,viewWithTag:1731isize];
    if !peek.is_null() {
        let _: () = msg_send![peek,setAlpha:((p-0.64)/0.23).clamp(0.,1.)];
    }
    let _: () = msg_send![v,setAlpha:opacity];
}
pub(crate) extern "C" fn should_begin(_: &AnyObject, _: Sel, g: Obj) -> Bool {
    unsafe {
        let pan: bool = msg_send![g,isKindOfClass:class!(UIPanGestureRecognizer)];
        if !pan {
            return Bool::YES;
        }
        let view: Obj = msg_send![g, view];
        let speed: NSPoint = msg_send![g,velocityInView:view];
        Bool::new(speed.y > speed.x.abs())
    }
}
pub(crate) extern "C" fn pan(_: &AnyObject, _: Sel, g: Obj) {
    with_app(|a| unsafe {
        let v: Obj = msg_send![g, view];
        if a.page != Page::Full
            || !a
                .scroll
                .as_ref()
                .is_some_and(|s| std::ptr::eq(Retained::as_ptr(s), v))
        {
            return;
        }
        let Some(mini) = a.fold.mini else { return };
        let Some(behind) = a.fold.behind.clone() else {
            return;
        };
        let state: isize = msg_send![g, state];
        let bounds: NSRect = msg_send![&*a.root, bounds];
        if state == 1 {
            let _: () = msg_send![&*behind,setFrame:bounds];
            let _: () = msg_send![&*a.root,insertSubview:&*behind,belowSubview:v];
            let dim = shade(v);
            let peek = add(
                Retained::as_ptr(&dim) as Obj,
                msg_send![class!(UIView), new],
                [0., 0., mini[2], mini[3]],
            );
            let _: () = msg_send![peek,setTag:1731isize];
            let _: () = msg_send![peek,setAlpha:0f64];
            a.paint(
                peek,
                coach::preview(&a.db, a.player.playing, mini[2], mini[3]),
                false,
            );
            a.fold.dim = Some(dim);
        }
        let Some(dim) = a.fold.dim.as_ref() else {
            return;
        };
        let delta: NSPoint = msg_send![g,translationInView:&*a.root];
        let progress = (delta.y / mini[1].max(1.)).clamp(0., 1.);
        a.fold.progress = progress;
        if state <= 2 {
            apply(v, dim, bounds, mini, progress);
            return;
        }
        let speed: NSPoint = msg_send![g,velocityInView:&*a.root];
        if state == 3 && coach::dismiss(progress, speed.y) {
            a.act(Action::Back);
            a.draw();
        } else {
            let dim = dim.clone();
            let shade = dim.clone();
            let old = a.scroll.clone().unwrap();
            a.fold.dim = None;
            a.fold.progress = 0.;
            motion::animate(
                0.22,
                move || apply(v, &shade, bounds, mini, 0.),
                move || {
                    let _: () = msg_send![&*old,setClipsToBounds:false];
                    let _: () = msg_send![&*dim, removeFromSuperview];
                    let _: () = msg_send![&*behind, removeFromSuperview];
                },
            );
        }
    });
}

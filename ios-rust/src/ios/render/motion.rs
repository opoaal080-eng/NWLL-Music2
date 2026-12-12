use super::*;

/// UIKit handles drag, velocity, cancellation and settling. Only this narrow
/// horizontal view moves. Its parent and the transport controls are stationary.
#[derive(Default)]
pub(super) struct Carousel {
    pub(super) view: Obj,
    stride: f64,
    pages: Vec<usize>,
    current: usize,
    origin: String,
    mini: bool,
    mini_pages: Vec<Obj>,
    mini_size: (f64,f64),
}
impl Carousel {
    pub unsafe fn moving(&self) -> bool {
        if self.view.is_null() {
            return false;
        }
        let dragging: bool = msg_send![self.view, isDragging];
        let coasting: bool = msg_send![self.view, isDecelerating];
        let touching: bool = msg_send![self.view, isTracking];
        dragging || coasting || touching
    }
    unsafe fn update_mini(&self) {
        if !self.mini || self.view.is_null() || self.mini_pages.is_empty(){return;}
        let offset:NSPoint=msg_send![self.view,contentOffset];
        let reduced=UIAccessibilityIsReduceMotionEnabled().as_bool();
        let (w,h)=self.mini_size;
        let _:()=msg_send![class!(CATransaction),begin];
        let _:()=msg_send![class!(CATransaction),setDisableActions:true];
        for (i,&page) in self.mini_pages.iter().enumerate(){
            let (alpha,dx)=ui::mini_transition(i,offset.x,self.stride,reduced);
            let _:()=msg_send![page,setAlpha:alpha];
            let _:()=msg_send![page,setFrame:rect([dx,0.,w,h])];
        }
        let _:()=msg_send![class!(CATransaction),commit];
    }
    pub unsafe fn appear(&self) {
        if !self.view.is_null() && !self.mini {
            animation(layer(self.view), "opacity", 0.76, 1., 0.17, false)
        }
    }
}
pub(crate) extern "C" fn receive_touch(_: &AnyObject, _: Sel, _: Obj, touch: Obj) -> Bool {
    let mut allowed = true;
    with_app(|a| unsafe {
        let slider = a.controls.slider;
        if !slider.is_null() {
            let p: NSPoint = msg_send![touch,locationInView:slider];
            let bounds: NSRect = msg_send![slider, bounds];
            allowed =
                p.y < -6. || p.y > bounds.size.height + 6. || p.x < 0. || p.x > bounds.size.width;
        }
    });
    Bool::new(allowed)
}
pub(crate) extern "C" fn page_tap(_: &AnyObject, _: Sel, g: Obj) {
    with_app(|a| unsafe {
        let v: Obj = msg_send![g, view];
        if !a.controls.carousel.mini || v != a.controls.carousel.view {
            return;
        }
        a.act(Action::Go(Page::Full));
        a.draw()
    })
}
pub(crate) extern "C" fn scrolled(_: &AnyObject, _: Sel, v: Obj) {
    with_app(|a| unsafe { if a.controls.carousel.view==v {a.controls.carousel.update_mini();} });
}
pub(crate) extern "C" fn released(sender: &AnyObject, selector: Sel, v: Obj, decelerating: Bool) {
    if !decelerating.as_bool() {
        settled(sender, selector, v)
    }
}
pub(crate) extern "C" fn settled(_: &AnyObject, _: Sel, v: Obj) {
    with_app(|a| unsafe {
        if a.controls.carousel.view == v && a.commit_page() {
            a.draw()
        }
    })
}
impl App {
    pub(crate) unsafe fn commit_page(&mut self) -> bool {
        let c = &self.controls.carousel;
        if c.view.is_null() {
            return false;
        }
        let offset: NSPoint = msg_send![c.view, contentOffset];
        let Some(target) = self
            .db
            .queue
            .swipe_target(&c.pages, &c.origin, c.current, c.stride, offset.x)
        else {
            return false;
        };
        self.report(true);
        self.autoplay_wave = false;
        self.db.queue.select(target);
        self.start();
        true
    }
    pub(crate) unsafe fn moving(&self) -> bool {
        self.controls.carousel.moving()
            || self.controls.parameters.iter().any(|&(_, v, _)| {
                let tracking: bool = msg_send![v, isTracking];
                tracking
            })
    }
    pub(super) unsafe fn carousel(&mut self, parent: Obj, f: Frame, r: f64, mini: bool) {
        let q = &self.db.queue;
        let Some(id) = q.current() else { return };
        let pages = q.swipe_pages(self.player.seed);
        let width = f[2];
        let height = f[3];
        let stride = ui::page_stride(width, mini);
        // Keep the trailing gutter outside the visible artwork when at rest.
        let (host, frame) = if mini {
            let clip=add(parent,msg_send![class!(UIView),new],f);
            let _:()=msg_send![clip,setClipsToBounds:true];
            (clip,[0.,0.,width,height])
        } else {
            let clip = add(parent, msg_send![class!(UIView), new], f);
            let _: () = msg_send![clip,setClipsToBounds:true];
            (clip, [0., 0., stride, height])
        };
        let v = add(host, msg_send![class!(UIScrollView), new], frame);
        let _: () = msg_send![v,setContentInsetAdjustmentBehavior:2isize];
        let _: () = msg_send![v,setPagingEnabled:true];
        let _: () = msg_send![v,setDirectionalLockEnabled:true];
        let _: () = msg_send![v,setBounces:false];
        let _: () = msg_send![v,setScrollsToTop:false];
        let _: () = msg_send![v,setShowsHorizontalScrollIndicator:false];
        let _: () = msg_send![v,setShowsVerticalScrollIndicator:false];
        let _: () = msg_send![v,setContentSize:NSSize::new(stride*pages.len() as f64,height)];
        let current = q.index;
        let origin = id.to_owned();
        let mut mini_pages=Vec::new();
        for (page, &index) in pages.iter().enumerate() {
            let x = page as f64 * stride;
            let track = self.db.queue.ids[index].clone();
            if mini {
                // Visual pages remain in the same slot. The transparent pager
                // above them handles gestures and native settling only.
                let page_host=add(host,msg_send![class!(UIView),new],[0.,0.,width,height]);
                let _:()=msg_send![page_host,setUserInteractionEnabled:false];
                let _:()=msg_send![page_host,setAlpha:if index==current{1f64}else{0f64}];
                mini_pages.push(page_host);
                let side = if height < 60. { 34. } else { 42. };
                self.tile(
                    page_host,
                    [12., (height - side) / 2., side, side],
                    side * 0.29,
                    &track,
                    None,
                );
                let (title, artist) = ui::track_names(&self.db, &track);
                for (text, y, size, weight, color) in [
                    (title, -20., 14., 0.3, 0xffffffff),
                    (artist, 1., 12., 0., 0xffffffad),
                ] {
                    let frame = [side + 20., height / 2. + y, width - side - 28., 20.];
                    let clip = panel(page_host, frame, 0., 0, 0);
                    let l = label(clip, [0., 0., frame[2], frame[3]], size, weight, color, 0);
                    let _: () = msg_send![l,setText:&*ns(&text)];
                    if index == current && !UIAccessibilityIsReduceMotionEnabled().as_bool() {
                        let size: NSSize = msg_send![l, intrinsicContentSize];
                        if size.width > frame[2] + 2. {
                            let len = size.width.ceil() + 2.;
                            let _: () = msg_send![l,setFrame:rect([0.,0.,len,20.])];
                            animation(
                                layer(l),
                                "transform.translation.x",
                                0.,
                                frame[2] - len,
                                ((len - frame[2]) / 21.).clamp(3., 16.),
                                true,
                            )
                        }
                    }
                }
            } else {
                self.tile(v, [x, 0., width, height], r, &track, None);
            }
            if index == current {
                let _: () = msg_send![v,setContentOffset:NSPoint::new(x,0.)];
            }
        }
        if mini {
            let _:()=msg_send![host,bringSubviewToFront:v];
            let _:()=msg_send![v,setBackgroundColor:color(0)];
            let raw: Obj = msg_send![class!(UITapGestureRecognizer), alloc];
            let tap: Owned = Retained::from_raw(
                msg_send![raw,initWithTarget:self.delegate,action:sel!(pageTap:)],
            )
            .unwrap();
            let pan: Obj = msg_send![v, panGestureRecognizer];
            let _: () = msg_send![&*tap,requireGestureRecognizerToFail:pan];
            let _: () = msg_send![v,addGestureRecognizer:&*tap];
            gesture(v, self.delegate, 4)
        }
        let _: () =
            msg_send![v,setAccessibilityLabel:&*ns(if mini{"Мини-плеер"}else{"Обложка трека"})];
        self.controls.carousel = Carousel {
            view: v,
            stride,
            pages,
            current,
            origin,
            mini,
            mini_pages,
            mini_size:(width,height),
        };
        self.controls.carousel.update_mini();
        let _: () = msg_send![v,setDelegate:self.delegate];
    }
    pub(super) unsafe fn tile(&mut self, parent: Obj, f: Frame, r: f64, id: &str, y: Option<f64>) {
        let tile = panel(parent, f, r, 0xffffff17, 0);
        let local = [0., 0., f[2], f[3]];
        symbol(tile, local, "music.note", f[2] * 0.42, 0xffffff99);
        let image = add(tile, msg_send![class!(UIImageView), new], local);
        let _: () = msg_send![image,setContentMode:2isize];
        self.art.bind(image, id, y, f[2]);
    }
    pub(super) unsafe fn transition(&self, previous: Option<&Page>) {
        let Some(old) = previous else { return };
        if old.overlay() || self.page.overlay() { return; }
        if UIAccessibilityIsReduceMotionEnabled().as_bool() {
            return;
        }
        let (kind, edge) = if let (Page::Stories(a), Page::Stories(b)) = (old, &self.page) {
            ("push", if b > a { "fromRight" } else { "fromLeft" })
        } else if self.page.is_player() && old.is_player() {
            ("fade", "fromRight")
        } else if self.page.is_player()
            && !matches!(
                old,
                Page::Queue
                    | Page::Track(_)
                    | Page::Sound(_)
                    | Page::Moments(_)
                    | Page::Replacement(_)
                    | Page::Lyrics(_)
                    | Page::RepeatCount(_)
            )
        {
            ("moveIn", "fromTop")
        } else if old.is_player()
            && !matches!(
                self.page,
                Page::Queue
                    | Page::Track(_)
                    | Page::Sound(_)
                    | Page::Moments(_)
                    | Page::Replacement(_)
                    | Page::Lyrics(_)
                    | Page::RepeatCount(_)
            )
        {
            ("reveal", "fromBottom")
        } else if matches!(self.page, Page::Home | Page::Library | Page::Search) {
            ("fade", "fromRight")
        } else {
            (
                "push",
                if self.stack.last().is_some_and(|(p, _)| p == old) {
                    "fromRight"
                } else {
                    "fromLeft"
                },
            )
        };
        let effect: Obj = msg_send![class!(CATransition), animation];
        let _: () = msg_send![effect,setType:&*ns(kind)];
        let _: () = msg_send![effect,setSubtype:&*ns(edge)];
        let _: () = msg_send![effect,setDuration:if kind=="fade"{0.18f64}else{0.26f64}];
        let _: () = msg_send![layer(Retained::as_ptr(&self.root) as Obj),addAnimation:effect,forKey:&*ns("page")];
    }
}

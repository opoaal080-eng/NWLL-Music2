use super::*;
use objc2_core_foundation::CGAffineTransform;

pub(super) unsafe fn animate(
    duration: f64,
    change: impl Fn() + 'static,
    finish: impl Fn() + 'static,
) {
    let changes = block2::RcBlock::new(change);
    let completion = block2::RcBlock::new(move |_: Bool| finish());
    let _: () = msg_send![class!(UIView),animateWithDuration:duration,delay:0f64,options:0usize,animations:&*changes,completion:&*completion];
}

// Reparent only the dimmer and sheet. The restored collection and its dock
// stay still, even if a playback update redraws the list during dismissal.
pub(super) unsafe fn dismiss_sheet(root: &AnyObject, dim: Obj, host: Obj) {
    // A quick tap can close the sheet before its entrance has finished.
    let presentation: Obj = msg_send![layer(host), presentationLayer];
    let frame: NSRect = msg_send![host, frame];
    // Preserve the settings scale or the services translation without resizing the content.
    if !presentation.is_null() {
        let start: CGAffineTransform = msg_send![presentation, affineTransform];
        let _: () = msg_send![host,setTransform:start];
    }
    let _: () = msg_send![layer(host),removeAnimationForKey:&*ns("transform.scale")];
    let _: () = msg_send![layer(host),removeAnimationForKey:&*ns("transform.translation.y")];
    let bounds: NSRect = msg_send![root, bounds];
    let overlay: Owned = msg_send![class!(UIView), new];
    let _: () = msg_send![&*overlay,setFrame:bounds];
    let _: () = msg_send![&*overlay,setUserInteractionEnabled:false];
    let _: () = msg_send![root,addSubview:&*overlay];
    let _: () = msg_send![&*overlay,addSubview:dim];
    let _: () = msg_send![&*overlay,addSubview:host];
    let end = CGAffineTransform {
        a: 1.,
        d: 1.,
        ty: bounds.size.height - frame.origin.y,
        ..Default::default()
    };
    animate(
        0.16,
        move || {
            let _: () = msg_send![dim,setAlpha:0f64];
            let _: () = msg_send![host,setTransform:end];
        },
        move || {
            let _: () = msg_send![&*overlay, removeFromSuperview];
        },
    );
}

pub(super) unsafe fn reveal_likes(new: Owned, old: Owned, (parent, f): (Obj, Frame), theme: Theme) {
    // Convert from the live scroll view, including its current content offset.
    let anchor: NSRect = msg_send![parent,convertRect:rect(f),toView:&*new];
    let bounds: NSRect = msg_send![&*new, bounds];
    let (x, y) = (anchor.origin.x, anchor.origin.y);
    let (w, h) = (anchor.size.width, anchor.size.height);
    let scale = ui::heart_reveal_scale([x, y, w, h], bounds.size.width, bounds.size.height);
    let (sin, cos) = HEART_ANGLE.to_radians().sin_cos();
    let transform = |k: f64| CGAffineTransform {
        a: cos * k,
        b: sin * k,
        c: -sin * k,
        d: cos * k,
        ..Default::default()
    };
    let start = transform(1.);
    let end = transform(scale);
    let view = Retained::as_ptr(&new) as Obj;
    let mask = heart_mask(view, [x, y, w, h]);
    let _: () = msg_send![&*mask,setTransform:start];
    // The heart's own gradient fades out as the new screen fills its silhouette.
    let tint = panel(view, [x, y, w, h], 0., 0, 0);
    surface::gradient(tint, [0., 0., w, h], &heart_palette(theme), true);
    let _: () = msg_send![tint,setTransform:start];
    animate_reveal(new, old, tint, 1.0, move || {
        let _: () = msg_send![&*mask,setTransform:end];
        let _: () = msg_send![tint,setTransform:end];
    });
}

pub(super) unsafe fn reveal_icon(new: Owned, old: Owned, icon: Obj, profile: bool) {
    // Convert before moving the tapped symbol out of its scrolling tile.
    let local: NSRect = msg_send![icon, bounds];
    let anchor: NSRect = msg_send![icon,convertRect:local,toView:&*new];
    let bounds: NSRect = msg_send![&*new, bounds];
    let (w, h) = (anchor.size.width, anchor.size.height);
    let frame = [anchor.origin.x, anchor.origin.y, w, h];
    let scale = ui::section_reveal_scale(frame, bounds.size.width, bounds.size.height);
    let zoom = |k| CGAffineTransform {
        a: k,
        d: k,
        ..Default::default()
    };

    let mask: Owned = msg_send![class!(UIView), new];
    let _: () = msg_send![&*mask,setFrame:anchor];
    let host = Retained::as_ptr(&mask) as Obj;
    let fill = if profile {
        // The avatar is already a solid circle, including the default N.
        style(host, w / 2., 0xffffffff, 0);
        None
    } else {
        // Fill the gaps in the section symbol as it expands.
        let f = [0., 0., w, h];
        let stencil = add(host, msg_send![class!(UIImageView), new], f);
        let image: Obj = msg_send![icon, image];
        let _: () = msg_send![stencil,setImage:image];
        let _: () = msg_send![stencil,setContentMode:4isize];
        let _: () = msg_send![stencil,setTintColor:color(0xffffffff)];
        let fill = panel(host, f, 12., 0xffffffff, 0);
        let _: () = msg_send![fill,setTransform:zoom(0.001)];
        Some(fill)
    };
    let _: () = msg_send![&*new,setMaskView:&*mask];

    let _: () = msg_send![&*new,addSubview:icon];
    let _: () = msg_send![icon,setFrame:anchor];
    let duration = if profile { 1.0 } else { 0.6 };
    animate_reveal(new, old, icon, duration, move || {
        let _: () = msg_send![&*mask,setTransform:zoom(scale)];
        let _: () = msg_send![icon,setTransform:zoom(scale)];
        if let Some(fill) = fill {
            let _: () = msg_send![fill,setTransform:zoom(1.)];
        }
    });
}

unsafe fn animate_reveal(
    new: Owned,
    old: Owned,
    tint: Obj,
    duration: f64,
    expand: impl Fn() + 'static,
) {
    let _: () = msg_send![&*old,setUserInteractionEnabled:false];
    let _: () = msg_send![tint,setAlpha:0f64];
    animation(layer(tint), "opacity", 1., 0., duration / 2., false);
    animate(duration, expand, move || {
        let _: () = msg_send![&*new,setMaskView:null_mut::<AnyObject>()];
        let _: () = msg_send![tint, removeFromSuperview];
        let _: () = msg_send![&*old, removeFromSuperview];
    });
}

/// UIKit handles drag, velocity, cancellation and settling. Only this narrow
/// horizontal view moves. Its parent and the transport controls are stationary.
#[derive(Default)]
pub(super) struct Carousel {
    pub(super) view: Obj,
    stride: f64,
    pages: Vec<usize>,
    current: usize,
    origin: String,
    mini: Vec<(Obj, Obj)>,
    height: f64,
}
impl Carousel {
    // The transparent scroll view owns paging and taps. Its stationary
    // siblings draw the art and captions without crossing the scroll clip.
    pub(super) unsafe fn sync_mini(&self) {
        if self.mini.is_empty() {
            return;
        }
        let offset: NSPoint = msg_send![self.view, contentOffset];
        let position = offset.x / self.stride;
        if !position.is_finite() {
            return;
        }
        let reduced = UIAccessibilityIsReduceMotionEnabled().as_bool();
        for (page, &(cover, captions)) in self.mini.iter().enumerate() {
            let layout = ui::mini_page(self.stride, self.height, page as f64 - position, reduced);
            let _: () = msg_send![cover,setFrame:rect(layout.artwork)];
            let _: () = msg_send![cover,setAlpha:layout.opacity];
            let _: () = msg_send![captions,setCenter:NSPoint::new(layout.text_x + layout.text_window[2]/2.,self.height/2.)];
            let _: () = msg_send![captions,setAlpha:layout.opacity];
        }
    }
    pub unsafe fn moving(&self) -> bool {
        if self.view.is_null() {
            return false;
        }
        let dragging: bool = msg_send![self.view, isDragging];
        let coasting: bool = msg_send![self.view, isDecelerating];
        let touching: bool = msg_send![self.view, isTracking];
        dragging || coasting || touching
    }
    pub unsafe fn appear(&self) {
        if !self.view.is_null() {
            let host: Obj = msg_send![self.view, superview];
            animation(layer(host), "opacity", 0.76, 1., 0.17, false)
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
        if a.controls.carousel.mini.is_empty() || v != a.controls.carousel.view {
            return;
        }
        a.act(Action::Go(Page::Full));
        a.draw()
    })
}
pub(crate) extern "C" fn released(sender: &AnyObject, selector: Sel, v: Obj, decelerating: Bool) {
    if !decelerating.as_bool() {
        settled(sender, selector, v)
    }
}
pub(crate) extern "C" fn settled(_: &AnyObject, _: Sel, v: Obj) {
    with_app(|a| unsafe {
        home::finish_drag(a, v);
        if a.controls.carousel.view == v {
            a.controls.carousel.sync_mini();
            if a.commit_page() {
                a.draw()
            }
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
        if self.fold.dragging() {
            return true;
        }
        // A data refresh must not replace the masked screen mid-reveal.
        self.scroll.as_deref().is_some_and(|view| {
            let mask: Obj = msg_send![view, maskView];
            !mask.is_null()
        }) || self.visible.as_ref().is_some_and(|(page, _, view)| {
            if page.is_player() {
                return false;
            }
            let dragging: bool = msg_send![*view, isDragging];
            let coasting: bool = msg_send![*view, isDecelerating];
            dragging || coasting
        }) || self.controls.carousel.moving()
            || self.controls.home.moving()
            || self.controls.adjustments.iter().any(|&(_, v, _)| {
                let tracking: bool = msg_send![v, isTracking];
                tracking
            })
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
        let mut mini_views = Vec::new();
        let layout = ui::mini_page(width, height, 0., false);
        let text_window = layout.text_window;
        let (host, frame, text_clip) = if mini {
            let clip = add(parent, msg_send![class!(UIView), new], f);
            let text = panel(clip, text_window, 0., 0, 0);
            (clip, [0., 0., width, height], text)
        } else {
            let clip = add(parent, msg_send![class!(UIView), new], f);
            let _: () = msg_send![clip,setClipsToBounds:true];
            (clip, [0., 0., stride, height], null_mut())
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
        for (page, &index) in pages.iter().enumerate() {
            let x = page as f64 * stride;
            let track = self.db.queue.ids[index].clone();
            if mini {
                let compact = height < 60. || self.last_size.0 < 382;
                let terminal = self.db.theme == Theme::Terminal;
                let cover = self.tile(
                    host,
                    layout.artwork,
                    if terminal { 3. } else { 14. },
                    &track,
                    None,
                );
                let captions = panel(text_clip, [0., 0., text_window[2], height], 0., 0, 0);
                mini_views.push((cover, captions));
                let (title, artist) = ui::track_names(&self.db, &track);
                for (text, y, size, weight, color) in [
                    (
                        title,
                        if compact { -19. } else { -20. },
                        if compact { 12. } else { 14. },
                        0.3,
                        if terminal {
                            self.db.theme.accent()
                        } else {
                            0xffffffff
                        },
                    ),
                    (
                        artist,
                        if compact { 0. } else { 1. },
                        if compact { 10. } else { 12. },
                        0.,
                        0xffffffa6,
                    ),
                ] {
                    let frame = [0., height / 2. + y, text_window[2], 20.];
                    let clip = panel(captions, frame, 0., 0, 0);
                    let l = label(clip, [0., 0., frame[2], frame[3]], size, weight, color, 0);
                    if terminal && weight > 0. {
                        let font: Obj =
                            msg_send![class!(UIFont),monospacedSystemFontOfSize:size,weight:weight];
                        let _: () = msg_send![l,setFont:font];
                    }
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
            let _: () = msg_send![v,setBackgroundColor:color(0)];
            let _: () = msg_send![v,setOpaque:false];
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
            mini: mini_views,
            height,
        };
        self.controls.carousel.sync_mini();
        let _: () = msg_send![v,setDelegate:self.delegate];
    }
    pub(super) unsafe fn tile(
        &mut self,
        parent: Obj,
        f: Frame,
        r: f64,
        id: &str,
        y: Option<f64>,
    ) -> Obj {
        let tile = panel(parent, f, r, 0xffffff17, 0);
        let local = [0., 0., f[2], f[3]];
        symbol(tile, local, "music.note", f[2] * 0.42, 0xffffff99);
        let image = add(tile, msg_send![class!(UIImageView), new], local);
        let _: () = msg_send![image,setContentMode:2isize];
        self.art.bind(image, id, y, f[2]);
        tile
    }
    pub(super) unsafe fn transition(&self, previous: Option<&Page>) {
        let Some(old) = previous else { return };
        if UIAccessibilityIsReduceMotionEnabled().as_bool() {
            return;
        }
        // Vertical CATransition directions are flipped in UIKit. Follow
        // the downward pull from the top, then dismiss back up.
        let mut timing = None;
        let (kind, edge) = if matches!((old, &self.page), (Page::Home, Page::Wave)) {
            timing = Some((0.44, [0.20f32, 0.78, 0.25, 1.0]));
            ("moveIn", "fromBottom")
        } else if matches!((old, &self.page), (Page::Wave, Page::Home)) {
            timing = Some((0.30, [0.38, 0.0, 0.75, 0.45]));
            ("reveal", "fromTop")
        } else if let (Page::Stories(a), Page::Stories(b)) = (old, &self.page) {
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
        } else if (old.is_player()
            && !matches!(
                self.page,
                Page::Queue
                    | Page::Track(_)
                    | Page::Sound(_)
                    | Page::Moments(_)
                    | Page::Replacement(_)
                    | Page::Lyrics(_)
                    | Page::RepeatCount(_)
            ))
            || (old.tall_sheet() && self.stack.last().is_none_or(|(p, _)| p != old))
        {
            ("reveal", "fromBottom")
        } else if *old == Page::Services
            && !matches!(self.page, Page::Home | Page::Library | Page::Search)
        {
            ("moveIn", "fromTop")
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
        let duration = if let Some((seconds, [x1, y1, x2, y2])) = timing {
            // msg_send! needs named arguments, but this selector has three empty labels.
            use objc2::runtime::MessageReceiver;
            let curve: Obj = class!(CAMediaTimingFunction)
                .send_message(sel!(functionWithControlPoints::::), (x1, y1, x2, y2));
            let _: () = msg_send![effect,setTimingFunction:curve];
            seconds
        } else if kind == "fade" {
            0.18
        } else {
            0.26
        };
        let _: () = msg_send![effect,setDuration:duration];
        let _: () = msg_send![layer(Retained::as_ptr(&self.root) as Obj),addAnimation:effect,forKey:&*ns("page")];
    }
}

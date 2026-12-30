//! Translate the Rust scene into UIKit views on the main thread. The container
//! retains its children until the next draw. Playback updates touch only the
//! small controls and artwork slots, never the entire scroll hierarchy.
use super::*;
mod buffer;
mod home;
pub(super) use home::{begin_drag, end_drag};
mod lighting;
mod marks;
pub(super) use lighting::Lighting;
mod menu;
mod rows;
mod surface;
pub(super) use rows::scrolled;
mod fold;
#[cfg(target_abi = "sim")]
pub(super) mod probe;
mod motion;
pub(super) use fold::{pan as fold_player, should_begin, step as expand_player, Fold};
mod stories;
mod words;
use crate::ui::Theme;
use crate::{
    playback::{clock, fraction},
    ui::{self, Action, Frame, Item, Model, Nodes},
};
pub(super) use motion::{page_tap, receive_touch, released, settled};
pub(super) use stories::calendar;
pub(super) use words::sync_words;
#[link(name = "AVKit", kind = "framework")]
extern "C" {}
#[link(name = "QuartzCore", kind = "framework")]
extern "C" {}
#[derive(Default)]
pub(super) struct Controls {
    home: home::Feed,
    library_heart: Option<(Obj, Frame)>,
    reveal_icons: Vec<(Page, Obj)>,
    library_sheet: Option<(Obj, Obj)>,
    profile_button: Obj,
    scroll_title: Obj,
    artist_title_bottom: Option<f64>,
    mini_rim: Obj,
    help_button: Obj,
    help_hint: Obj,
    deck: Obj,
    adjustments: Vec<(crate::preferences::Slider, Obj, Obj)>,
    parameters: Vec<(crate::personal::Parameter, Obj, Obj)>,
    fragment: Obj,
    elapsed: Obj,
    sleep_clock: Obj,
    digits: [Option<u64>; 2],
    symbols: Vec<(Obj, &'static str)>,
    track: Option<String>,
    length: Obj,
    slider: Obj,
    buffer_track: Option<buffer::BufferTrack>,
    ring: Obj,
    spinning: bool,
    lines: words::Lines,
    carousel: motion::Carousel,
    results: Option<Results>,
    rows: rows::Windows,
}
struct Results {
    body: Owned,
    buttons: usize,
    symbols: usize,
    art: usize,
    size: (f64, f64, f64, f64),
}
fn rect([x, y, w, h]: Frame) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn color(rgba: u32) -> Obj {
    let [r, g, b, a] = rgba.to_be_bytes();
    msg_send![class!(UIColor),colorWithRed:r as f64/255.,green:g as f64/255.,blue:b as f64/255.,alpha:a as f64/255.]
}
unsafe fn cg(c: u32) -> Obj {
    msg_send![color(c), CGColor]
}
unsafe fn add(parent: Obj, view: Owned, f: Frame) -> Obj {
    let v = Retained::as_ptr(&view) as Obj;
    let _: () = msg_send![v,setFrame:rect(f)];
    let _: () = msg_send![parent,addSubview:v];
    v
}
pub(super) unsafe fn layer(v: Obj) -> Obj {
    msg_send![v, layer]
}
unsafe fn style(v: Obj, r: f64, fill: u32, border: u32) {
    let l = layer(v);
    let _: () = msg_send![v,setBackgroundColor:color(fill)];
    let _: () = msg_send![v,setClipsToBounds:true];
    let _: () = msg_send![l,setCornerRadius:r];
    let _: () = msg_send![l,setCornerCurve:&*ns("continuous")];
    if border != 0 {
        let _: () = msg_send![l,setBorderWidth:0.9f64];
        let _: () = msg_send![l,setBorderColor:cg(border)];
    }
}
unsafe fn panel(parent: Obj, f: Frame, r: f64, fill: u32, border: u32) -> Obj {
    let v = add(parent, msg_send![class!(UIView), new], f);
    let _: () = msg_send![v,setUserInteractionEnabled:false];
    style(v, r, fill, border);
    v
}
unsafe fn symbol(parent: Obj, f: Frame, name: &str, size: f64, tint: u32) -> Obj {
    symbol_weight(parent, f, name, size, tint, 5)
}
unsafe fn symbol_weight(
    parent: Obj,
    f: Frame,
    name: &str,
    size: f64,
    tint: u32,
    weight: isize,
) -> Obj {
    let config: Obj =
        msg_send![class!(UIImageSymbolConfiguration),configurationWithPointSize:size,weight:weight];
    let mut image: Obj =
        msg_send![class!(UIImage),systemImageNamed:&*ns(name),withConfiguration:config];
    if image.is_null() {
        image = msg_send![class!(UIImage),systemImageNamed:&*ns("music.note")];
    }
    let v = add(parent, msg_send![class!(UIImageView), new], f);
    let _: () = msg_send![v,setContentMode:4isize];
    let _: () = msg_send![v,setImage:image];
    let _: () = msg_send![v,setTintColor:color(tint)];
    v
}
unsafe fn rounded(size: f64, weight: f64) -> Obj {
    msg_send![class!(UIFont),systemFontOfSize:size,weight:weight]
}
unsafe fn label(parent: Obj, f: Frame, size: f64, weight: f64, c: u32, alignment: isize) -> Obj {
    let v = add(parent, msg_send![class!(UILabel), new], f);
    let font = rounded(size, weight);
    let _: () = msg_send![v,setFont:font];
    let _: () = msg_send![v,setTextAlignment:alignment];
    let _: () = msg_send![v,setTextColor:color(c)];
    let _: () = msg_send![v,setLineBreakMode:4isize];
    let _: () = msg_send![v,setAdjustsFontSizeToFitWidth:true];
    let _: () = msg_send![v,setMinimumScaleFactor:0.92f64];
    v
}
#[link(name = "UIKit", kind = "framework")]
extern "C" {
    static NSForegroundColorAttributeName: *const NSString;
    static NSFontAttributeName: *const NSString;
    fn UIAccessibilityIsReduceMotionEnabled() -> Bool;
}
pub(super) unsafe fn animation(l: Obj, key: &str, from: f64, to: f64, seconds: f64, repeats: bool) {
    if UIAccessibilityIsReduceMotionEnabled().as_bool() {
        return;
    }
    let a: Obj = msg_send![class!(CABasicAnimation),animationWithKeyPath:&*ns(key)];
    let start: Obj = msg_send![class!(NSNumber),numberWithDouble:from];
    let end: Obj = msg_send![class!(NSNumber),numberWithDouble:to];
    let _: () = msg_send![a,setFromValue:start];
    let _: () = msg_send![a,setToValue:end];
    let _: () = msg_send![a,setDuration:seconds];
    if repeats {
        let _: () = msg_send![a,setAutoreverses:true];
        let _: () = msg_send![a,setRepeatCount:f32::MAX];
    }
    let _: () = msg_send![l,addAnimation:a,forKey:&*ns(key)];
}
fn heart_palette(theme: Theme) -> [u32; 3] {
    match theme {
        Theme::Terminal => [theme.accent(), theme.accent(), theme.accent() & 0xffffff6b],
        Theme::Vice => [0xffc457ff, 0xff648aff, 0x6b3db8ff],
        _ => [0xebc9ffff, 0xba7af5ff, 0x6b45bfff],
    }
}

// A full-width vector mask avoids the font bearings of a point-sized SF Symbol.
// Use the same silhouette for the tile, collection header and animated reveal.
unsafe fn heart_mask(host: Obj, frame: Frame) -> Owned {
    let [_, _, w, h] = frame;
    let height = w * 0.93;
    let point = |x: f64, y: f64| NSPoint::new(x * w, (h - height) / 2. + y * height);
    let path: Obj = msg_send![class!(UIBezierPath), bezierPath];
    let _: () = msg_send![path,moveToPoint:point(0.5,0.15)];
    for [cx, cy, dx, dy, x, y] in [
        [0.35, -0.11, 0., -0.015, 0., 0.31],
        [0., 0.60, 0.28, 0.85, 0.46, 0.985],
        [0.485, 1.005, 0.515, 1.005, 0.54, 0.985],
        [0.72, 0.85, 1., 0.60, 1., 0.31],
        [1., -0.015, 0.65, -0.11, 0.5, 0.15],
    ] {
        let _: () = msg_send![path,addCurveToPoint:point(x,y),controlPoint1:point(cx,cy),controlPoint2:point(dx,dy)];
    }
    let _: () = msg_send![path, closePath];
    let mask: Owned = msg_send![class!(UIView), new];
    let _: () = msg_send![&*mask,setFrame:rect(frame)];
    let shape: Obj = msg_send![class!(CAShapeLayer), layer];
    let curve: *const std::ffi::c_void = msg_send![path, CGPath];
    let _: () = msg_send![shape,setFrame:rect([0.,0.,w,h])];
    let _: () = msg_send![shape,setPath:curve];
    let _: () = msg_send![shape,setFillColor:cg(0xffffffff)];
    let mask_layer: Obj = msg_send![&*mask, layer];
    let _: () = msg_send![mask_layer,addSublayer:shape];
    let _: () = msg_send![host,setMaskView:&*mask];
    mask
}

const HEART_ANGLE: f64 = -8.;
unsafe fn heart_art(parent: Obj, f: Frame, theme: Theme) {
    let frame = [0., 0., f[2], f[3]];
    let host = panel(parent, f, 0., 0, 0);
    heart_mask(host, frame);
    surface::gradient(host, frame, &heart_palette(theme), true);
    let angle: Obj = msg_send![class!(NSNumber),numberWithDouble:HEART_ANGLE.to_radians()];
    let _: () = msg_send![layer(host),setValue:angle,forKeyPath:&*ns("transform.rotation.z")];
}
unsafe fn glow(parent: Obj, f: Frame, c: u32, speed: f64) {
    let l: Obj = msg_send![class!(CAGradientLayer), layer];
    let _: () = msg_send![l,setFrame:rect(f)];
    let colors: Obj = msg_send![class!(NSMutableArray), array];
    let _: () = msg_send![colors,addObject:cg(c)];
    let _: () = msg_send![colors,addObject:cg(c&0xffffff00)];
    let _: () = msg_send![l,setColors:colors];
    let _: () = msg_send![l,setType:&*ns("radial")];
    let _: () = msg_send![l,setStartPoint:NSPoint::new(0.5,0.5)];
    let _: () = msg_send![l,setEndPoint:NSPoint::new(1.,1.)];
    let _: () = msg_send![layer(parent),addSublayer:l];
    if speed > 0. {
        animation(l, "transform.translation.x", -42., 42., speed, true)
    }
}
unsafe fn gesture(v: Obj, delegate: Obj, direction: usize) {
    let raw: Obj = if direction == 1 {
        msg_send![class!(UIScreenEdgePanGestureRecognizer), alloc]
    } else {
        msg_send![class!(UISwipeGestureRecognizer), alloc]
    };
    let gesture: Owned =
        Retained::from_raw(msg_send![raw,initWithTarget:delegate,action:sel!(swipe:)]).unwrap();
    if direction == 1 {
        let _: () = msg_send![&*gesture,setEdges:2usize];
    } else {
        let _: () = msg_send![&*gesture,setDirection:if direction==16{1usize}else{direction}];
        let _: () = msg_send![&*gesture,setDelegate:delegate];
    }
    let _: () = msg_send![v,addGestureRecognizer:&*gesture];
}
unsafe fn long_press(b: Obj, delegate: Obj) {
    let raw: Obj = msg_send![class!(UILongPressGestureRecognizer), alloc];
    let hold: Owned =
        Retained::from_raw(msg_send![raw,initWithTarget:delegate,action:sel!(hold:)]).unwrap();
    let _: () = msg_send![&*hold,setMinimumPressDuration:0.38f64];
    let _: () = msg_send![b,addGestureRecognizer:&*hold];
}
pub(super) extern "C" fn hold(_: &AnyObject, _: Sel, g: Obj) {
    unsafe {
        let state: isize = msg_send![g, state];
        if state == 1 {
            with_app(|a| {
                if a.page == Page::Queue {
                    let v: Obj = msg_send![g, view];
                    if let Some(Action::Play(i)) = a.button_action(v) {
                        if let Some(id) = a.db.queue.ids.get(i).cloned() {
                            a.act(Action::MoveNext(i, id));
                            a.draw()
                        }
                        return;
                    }
                }
                if a.page.is_player() || a.page == Page::Queue {
                    let Some(id) = a.db.queue.current() else {
                        return;
                    };
                    a.act(Action::Go(Page::RepeatCount(id.into())));
                } else {
                    a.act(Action::StartWave)
                }
                a.draw()
            })
        }
    }
}
pub(super) extern "C" fn swipe(_: &AnyObject, _: Sel, g: Obj) {
    unsafe {
        let edge: bool = msg_send![g,isKindOfClass:class!(UIScreenEdgePanGestureRecognizer)];
        let direction: usize = if edge {
            let state: isize = msg_send![g, state];
            if state != 3 {
                return;
            }
            let v: Obj = msg_send![g, view];
            let delta: NSPoint = msg_send![g,translationInView:v];
            if delta.x < 48. {
                return;
            }
            8
        } else {
            msg_send![g, direction]
        };
        with_app(|a| {
            if a.page == Page::Queue
                && a.controls.deck == msg_send![g, view]
                && matches!(direction, 1 | 2)
            {
                let q = &a.db.queue;
                let i = if direction == 2 {
                    q.index + 2
                } else {
                    (q.index + 3).min(q.ids.len().saturating_sub(1))
                };
                if let Some(id) = q.ids.get(i).cloned() {
                    a.act(Action::MoveNext(i, id));
                    a.draw();
                    if !UIAccessibilityIsReduceMotionEnabled().as_bool()
                        && !a.controls.deck.is_null()
                    {
                        animation(
                            layer(a.controls.deck),
                            "transform.translation.x",
                            if direction == 2 { 36. } else { -36. },
                            0.,
                            0.22,
                            false,
                        )
                    }
                }
                return;
            }
            if let Page::Stories(i) = a.page {
                let next = match direction {
                    1 if i > 0 => i - 1,
                    2 if i < 3 => i + 1,
                    _ => return,
                };
                a.act(Action::StoryPage(next));
                a.draw();
                return;
            }
            let action = match direction {
                4 if a.page == Page::Full => {
                    let Some(action) = a.db.queue.current().and_then(|id| a.db.swipe_up.action(id))
                    else {
                        return;
                    };
                    action
                }
                4 if a.controls.carousel.view == msg_send![g, view] => return a.open_mini(),
                8 => Action::Back,
                _ => return,
            };
            a.act(action);
            a.draw()
        })
    }
}
pub(super) extern "C" fn timeline(_: &AnyObject, _: Sel, g: Obj) {
    unsafe {
        let v: Obj = msg_send![g, view];
        let point: NSPoint = msg_send![g,locationInView:v];
        let bounds: NSRect = msg_send![v, bounds];
        with_app(|a| {
            if v == a.controls.slider && a.duration() > 0. {
                let f = fraction(point.x, bounds.size.width);
                a.seek(f * a.duration() - a.db.queue.position);
                a.progress();
            }
        })
    }
}
pub(super) extern "C" fn parameter(_: &AnyObject, _: Sel, v: Obj) {
    with_app(|a| unsafe {
        if matches!(a.page, Page::Moments(_)) && a.inputs.first() == Some(&v) {
            a.db.session.editor.name = a.input(0);
            return;
        }
        if let Some(&(key, _, text)) = a.controls.adjustments.iter().find(|row| row.1 == v) {
            let x: f32 = msg_send![v, value];
            key.set(&mut a.db.settings, x);
            let _: () = msg_send![v,setValue:key.read(&a.db.settings)];
            let _: () = msg_send![text,setText:&*ns(&key.label(&a.db.settings))];
            a.dirty = true;
            return;
        }
        let Some(&(key, ..)) = a.controls.parameters.iter().find(|row| row.1 == v) else {
            return;
        };
        let e = &mut a.db.session.editor;
        let x: f32 = msg_send![v, value];
        e.change(key, x as f64);
        for &(p, slider, text) in &a.controls.parameters {
            update_parameter(e, p, slider, text)
        }
        if !a.controls.fragment.is_null() {
            fragment(e, a.controls.fragment)
        }
        if matches!(
            key,
            crate::personal::Parameter::Depth
                | crate::personal::Parameter::Speed
                | crate::personal::Parameter::Pitch
        ) {
            if matches!(key, crate::personal::Parameter::Depth) {
                a.preview_room()
            }
            a.pending_draw = true
        }
    })
}
pub(super) extern "C" fn help_changed(_: &AnyObject, _: Sel, field: Obj) {
    with_app(|a| unsafe {
        if a.page == Page::TransferList && a.inputs.first() == Some(&field) {
            let text = a.input(0);
            let p = &mut a.db.session.services.import;
            if p.manual.is_some() {
                p.query = text;
            } else if a.db.transfer.editable() {
                a.db.transfer.name = text;
            }
            return;
        }
        if a.page.support_panel() && a.inputs.contains(&field) {
            a.update_help_button();
        }
    })
}
pub(super) extern "C" fn help_refresh(_: &AnyObject, _: Sel, control: Obj) {
    with_app(|a| unsafe {
        let _: () = msg_send![control, endRefreshing];
        if matches!(a.page, Page::Support | Page::Ticket(_)) && !a.db.session.support.busy() {
            a.act(Action::Help(crate::support::Command::Refresh));
            a.draw();
        }
    })
}
pub(super) extern "C" fn profile_changed(_: &AnyObject, _: Sel, field: Obj) {
    with_app(|a| unsafe {
        if a.inputs.first() != Some(&field) || a.account.is_empty() {
            return;
        }
        let text = a.input(0);
        let state = &mut a.db.session.services;
        match a.page {
            Page::Account => state.nickname_draft = Some(text),
            Page::Widgets => state.widget_draft = text,
            _ => return,
        }
        a.update_profile_button();
    });
}

impl App {
    unsafe fn update_help_button(&self) {
        let compose = self.page == Page::Compose;
        let text = self.input(usize::from(compose));
        let hint = self.controls.help_hint;
        if !hint.is_null() {
            let _: () = msg_send![hint,setHidden:!text.is_empty()];
        }
        let b = self.controls.help_button;
        if b.is_null() {
            return;
        }
        let valid = if compose {
            crate::support::can_create(&self.input(0), &text)
        } else {
            !text.trim().is_empty()
        };
        let enabled = valid && self.connected && !self.db.session.support.busy();
        let _: () = msg_send![b,setEnabled:enabled];
        let _: () = msg_send![b,setAlpha:if enabled {1f64} else {0.38f64}];
    }
    unsafe fn update_profile_button(&self) {
        let b = self.controls.profile_button;
        if b.is_null() {
            return;
        }
        let widget = self.page == Page::Widgets;
        let s = &self.db.session.services;
        let input = self.input(0);
        let enabled = self.connected
            && !self.account.is_empty()
            && if widget {
                !s.widget_busy && crate::preferences::widget_code(&input).is_some()
            } else {
                crate::preferences::nickname_changed(&self.db.nickname, &input)
            };
        let _: () = msg_send![b,setEnabled:enabled];
        let (bg, fg) = match (widget, enabled) {
            (true, true) => (self.db.theme.accent(), 0x15151aff),
            (true, false) => (0x343439ff, 0x101014ff),
            (false, true) => (0xffffff28, 0xffffffff),
            (false, false) => (0xffffff0e, 0xffffff55),
        };
        let _: () = msg_send![b,setBackgroundColor:color(bg)];
        let _: () = msg_send![b,setTitleColor:color(fg),forState:if enabled {0usize} else {2usize}];
    }
}
unsafe fn fragment(e: &crate::personal::Editor, v: Obj) {
    let text = format!("Фрагмент · {}", crate::personal::timestamp(e.end - e.start));
    let _: () = msg_send![v,setText:&*ns(&text)];
}
unsafe fn update_parameter(
    e: &crate::personal::Editor,
    p: crate::personal::Parameter,
    v: Obj,
    text: Obj,
) {
    let x = e.value(p);
    let value = ns(&p.detail(x));
    let _: () = msg_send![v,setValue:x as f32];
    let _: () = msg_send![text,setText:&*value];
    let _: () = msg_send![v,setAccessibilityValue:&*value];
}
pub(super) extern "C" fn slider(sender: &AnyObject, sel: Sel, v: Obj) {
    unsafe {
        let tracking: bool = msg_send![v, isTracking];
        if tracking {
            with_app(|a| {
                if v == a.controls.slider {
                    a.progress()
                }
            })
        } else {
            end_seek(sender, sel, v)
        }
    }
}
pub(super) extern "C" fn end_seek(_: &AnyObject, _: Sel, v: Obj) {
    unsafe {
        let value: f32 = msg_send![v, value];
        with_app(|a| {
            if a.controls.slider == v {
                a.seek(value as f64 * a.duration() - a.db.queue.position);
                a.progress()
            }
        })
    }
}
impl App {
    unsafe fn backdrop(&mut self, parent: Obj, f: Frame, ambient: bool, current: Option<&str>) {
        let page = &self.page;
        let [_, _, w, h] = f;
        let _: () = msg_send![parent,setBackgroundColor:color(0x08080cff)];
        let radius = w.max(h) * 0.78;
        let theme = self.db.theme;
        use crate::palette::Placement;
        let placement = page.backdrop_lighting();
        let home = placement == Some(Placement::Perimeter);
        let main = matches!(placement, Some(Placement::Perimeter | Placement::Top));
        let scenic = theme == Theme::Vice && main;
        let profile = matches!(
            page,
            Page::Account
                | Page::Devices
                | Page::Identity
                | Page::Widgets
                | Page::Features
                | Page::Equalizer
        );
        let player = page.is_player();
        if theme == Theme::Standard && (main || player) {
            let base = if player { 0x161616ff } else { 0x0e1013ff };
            surface::gradient(parent, f, &[base, 0x060606ff, 0x000000ff], true);
        } else if theme == Theme::Standard && profile {
            surface::gradient(parent, f, &[0x292929ff, 0x070707ff, 0x000000ff], true);
            glow(parent, [-w, -h * 0.3, w * 2.2, h * 0.8], 0xffffff10, 0.);
            glow(
                parent,
                [w * 0.1, h * 0.63, w * 1.6, h * 0.67],
                0xffffff13,
                0.,
            );
        } else if scenic {
            let sky = add(parent, msg_send![class!(UIImageView), new], f);
            let image: Obj = msg_send![class!(UIImage),imageNamed:&*ns("ViceSunset")];
            let _: () = msg_send![sky,setImage:image];
            let _: () = msg_send![sky,setContentMode:2isize];
            panel(parent, f, 0., if home { 0x16062860 } else { 0x160628bc }, 0);
        } else if theme != Theme::Standard {
            let (a, b) = match theme {
                Theme::Vice => (0xa1137999, 0x3271caa0),
                Theme::Winter => (0x24604a88, 0xe6ca962c),
                _ => (0x0c605350, 0x102c2444),
            };
            glow(
                parent,
                [-0.65 * w, -0.6 * h, w * 1.9, h * 1.45],
                a,
                if home { 10. } else { 0. },
            );
            glow(
                parent,
                [0., 0.3 * h, w * 1.9, h * 1.3],
                b,
                if home { 14. } else { 0. },
            );
        } else if ambient {
            glow(
                parent,
                [
                    0.25 * w - radius,
                    0.32 * h - radius,
                    radius * 2.,
                    radius * 2.,
                ],
                0x64408faa,
                0.,
            );
            glow(
                parent,
                [
                    0.9 * w - radius,
                    0.57 * h - radius,
                    radius * 2.,
                    radius * 2.,
                ],
                0x204b7688,
                0.,
            );
        } else {
            glow(parent, [-0.4 * w, -0.6 * h, w * 1.6, h], 0x41345377, 0.)
        }
        if let Some(id) =
            current.filter(|_| !main && !profile && !player && theme == Theme::Standard)
        {
            let v = add(parent, msg_send![class!(UIImageView), new], f);
            let _: () = msg_send![v,setContentMode:2isize];
            let _: () = msg_send![v,setClipsToBounds:true];
            let _: () = msg_send![v,setAlpha:if ambient{0.65f64}else{0.14f64}];
            self.art.bind(v, id, None, 56.);
            let blur: Obj = msg_send![class!(UIBlurEffect),effectWithStyle:2isize];
            let pane = add(parent, msg_send![class!(UIVisualEffectView), new], f);
            let _: () = msg_send![pane,setEffect:blur];
            let _: () = msg_send![pane,setUserInteractionEnabled:false];
            panel(
                parent,
                f,
                0.,
                if ambient { 0x06041340 } else { 0x08080c99 },
                0,
            );
        }
        if let Some(mode) =
            placement.filter(|_| theme != Theme::Terminal && (home || current.is_some()))
        {
            self.art
                .lighting
                .mount(parent, f, mode, current, theme == Theme::Winter);
        }
        if home || theme == Theme::Winter {
            for i in 1..68 {
                let x = ((i * 89) % 173) as f64 / 173. * w;
                let y = ((i * i * 37 + i * 29) % 277) as f64 / 277. * h;
                let d = if i % 4 == 0 { 2. } else { 1. };
                let v = panel(parent, [x, y, d, d], d / 2., 0xffffff7c, 0);
                if !home {
                    continue;
                }
                if theme == Theme::Winter {
                    animation(
                        layer(v),
                        "transform.translation.y",
                        -50.,
                        85.,
                        5. + (i % 8) as f64,
                        true,
                    )
                } else if i % 3 == 0 {
                    animation(
                        layer(v),
                        "opacity",
                        0.15,
                        0.95,
                        1.8 + (i % 7) as f64 * 0.52,
                        true,
                    )
                }
            }
        }
    }
    unsafe fn ring(&mut self, parent: Obj, f: Frame) {
        let ring = panel(
            parent,
            [f[0] - 1.1, f[1] - 1.1, 46.2, 46.2],
            23.1,
            0,
            0xffffff38,
        );
        let _: () = msg_send![layer(ring),setBorderWidth:2.2f64];
        let l: Obj = msg_send![class!(CAShapeLayer), layer];
        let _: () = msg_send![l,setFrame:rect(f)];
        let path: Obj = msg_send![class!(UIBezierPath),bezierPathWithArcCenter:NSPoint::new(f[2]/2.,f[3]/2.),radius:f[2]/2.,startAngle:-std::f64::consts::FRAC_PI_2,endAngle:3.*std::f64::consts::FRAC_PI_2,clockwise:true];
        let p: *const std::ffi::c_void = msg_send![path, CGPath];
        let _: () = msg_send![l,setPath:p];
        let _: () = msg_send![l,setLineWidth:2.7f64];
        let tint = match self.db.theme {
            Theme::Vice => 0x24f2ffff,
            Theme::Terminal => self.db.theme.accent(),
            _ => 0xfffffff5,
        };
        let _: () = msg_send![l,setLineCap:&*ns("round")];
        let _: () = msg_send![l,setStrokeColor:cg(tint)];
        let _: () = msg_send![l,setFillColor:cg(0)];
        let _: () = msg_send![layer(parent),addSublayer:l];
        self.controls.ring = l;
    }
    unsafe fn paint(&mut self, parent: Obj, nodes: Nodes, scrolling: bool) {
        for (f, item) in nodes {
            match item {
                Item::CoachSpot(focus) => {
                    let dim = panel(parent, f, 0., 0x030308b8, 0);
                    let path: Obj = msg_send![class!(UIBezierPath),bezierPathWithRect:rect(f)];
                    let cut: Obj = msg_send![class!(UIBezierPath),bezierPathWithRoundedRect:rect(focus),cornerRadius:focus[2].min(focus[3])/2.];
                    let _: () = msg_send![path,appendPath:cut];
                    let shape: Obj = msg_send![class!(CAShapeLayer), layer];
                    let curve: Obj = msg_send![path, CGPath];
                    let _: () = msg_send![shape,setPath:curve];
                    let _: () = msg_send![shape,setFillRule:&*ns("even-odd")];
                    let _: () = msg_send![layer(dim),setMask:shape];
                }
                Item::HomeFilters(filter) => self.home_filters(parent, f, filter),
                Item::HomeShelf(row) => self.controls.home.pending.push((f, row)),
                Item::Rows(layout) => self.controls.rows.add(f, layout, None),
                Item::PlayedRows(layout, map) => self.controls.rows.add(f, layout, Some(map)),
                Item::Wordmark(dot) => marks::wordmark(parent, f, dot, self.db.theme),
                Item::TrackOutline(state) => marks::outline(parent, f, state, self.db.theme),
                Item::Logo => {
                    let tile = panel(parent, f, 12., 0x131313ff, 0xffffff32);
                    let v = label(tile, [0., 0., 42., 42.], 28., 0.62, 0xffffffff, 1);
                    let _: () = msg_send![v,setText:&*ns("N")];
                }
                Item::ThemeArt(theme, selected) => surface::theme_art(parent, f, theme, selected),
                Item::MiniBackdropBlur => surface::mini_backdrop_blur(parent, f),
                Item::MiniPlayerOutline => {
                    self.controls.mini_rim = surface::mini_player_outline(parent, f, self.db.theme)
                }
                Item::ScrollTitle(title) => {
                    let artist = matches!(self.page, Page::Artist(_));
                    let tint = if artist {
                        self.db.theme.heading_color()
                    } else {
                        0xffffffff
                    };
                    let v = label(parent, f, 20., 0.3, tint, 1);
                    if artist && self.db.theme == Theme::Terminal {
                        let font: Obj = msg_send![class!(UIFont),monospacedSystemFontOfSize:20f64,weight:0.3f64];
                        let _: () = msg_send![v,setFont:font];
                    }
                    if !artist {
                        let _: () = msg_send![v,setMinimumScaleFactor:0.8f64];
                    }
                    let _: () = msg_send![v,setText:&*ns(&title)];
                    let _: () = msg_send![v,setAlpha:0f64];
                    self.controls.scroll_title = v;
                }
                Item::DockShade { blend } => surface::dock_shade(parent, f, blend),
                Item::LibraryIcon(tint) => surface::library_icon(parent, f, tint),
                Item::Value(value, size, c) => {
                    let v = label(parent, f, size, 0., c, 2);
                    let _: () = msg_send![v,setMinimumScaleFactor:0.65f64];
                    let _: () = msg_send![v,setText:&*ns(&value)];
                }
                Item::Deck => {
                    let deck = add(parent, msg_send![class!(UIView), new], f);
                    self.controls.deck = deck;
                    gesture(deck, self.delegate, 2);
                    gesture(deck, self.delegate, 16);
                    let first = self.db.queue.index + 1;
                    let count = self.db.queue.ids.len().saturating_sub(first).min(3);
                    for i in (0..count).rev() {
                        let side = 136. - i as f64 * 12.;
                        let x = (f[2] - side) * i as f64 / (count - 1).max(1) as f64;
                        let frame = [x, (f[3] - side) / 2., side, side];
                        let id = self.db.queue.ids[first + i].clone();
                        self.tile(deck, frame, 16., &id, None);
                        if i > 0 {
                            let b = add(deck, msg_send![class!(UIButton), new], frame);
                            let _: () = msg_send![b,setTag:self.buttons.len() as isize];
                            let _: () = msg_send![b,setAccessibilityLabel:&*ns("Удерживай, чтобы сыграть следующим")];
                            self.buttons.push(Action::Play(first + i));
                            long_press(b, self.delegate)
                        }
                    }
                }
                Item::Spinner => {
                    let v = add(parent, msg_send![class!(UIActivityIndicatorView), new], f);
                    let _: () = msg_send![v,setColor:color(0xffffffff)];
                    let _: () = msg_send![v, startAnimating];
                }
                Item::Adjust(key) => {
                    let [x, y, w, _] = f;
                    let text = label(parent, [x + w - 76., y, 76., 26.], 17., 0., 0xffffffff, 2);
                    let _: () = msg_send![text,setText:&*ns(&key.label(&self.db.settings))];
                    let slider = add(
                        parent,
                        msg_send![class!(UISlider), new],
                        [x, y + 34., w, 44.],
                    );
                    let (lo, hi) = key.range();
                    let _: () = msg_send![slider,setMinimumValue:lo];
                    let _: () = msg_send![slider,setMaximumValue:hi];
                    let _: () = msg_send![slider,setValue:key.read(&self.db.settings)];
                    let _: () = msg_send![slider,setMinimumTrackTintColor:color(0xffffffbd)];
                    let _: () = msg_send![slider,setMaximumTrackTintColor:color(0xffffff24)];
                    let _: () = msg_send![slider,addTarget:self.delegate,action:sel!(parameter:),forControlEvents:1usize<<12];
                    self.controls.adjustments.push((key, slider, text));
                }
                Item::Panel(c, r, b) => {
                    let pane = panel(parent, f, r, c, b);
                    if scrolling && self.page == Page::Search && r == 27. {
                        surface::search_glass(pane, f[2], f[3]);
                    } else if scrolling && self.page == Page::Services {
                        surface::gradient(
                            pane,
                            [0., 0., f[2], f[3]],
                            &[0xffffff12, 0xffffff04, 0xffffff0a],
                            true,
                        );
                    }
                }
                Item::Text(s, size, weight, c, center) => {
                    let marquee = !center
                        && f[3] <= 30.
                        && (matches!(self.page, Page::Full | Page::Karaoke | Page::Track(_))
                            || !scrolling && f[1] > self.last_size.1 as f64 / 2.);
                    let (p, local) = if marquee {
                        (panel(parent, f, 0., 0, 0), [0., 0., f[2], f[3]])
                    } else {
                        (parent, f)
                    };
                    let v = label(p, local, size, weight, c, center as isize);
                    if self.db.theme == Theme::Terminal {
                        let font: Obj =
                            msg_send![class!(UIFont),monospacedSystemFontOfSize:size,weight:weight];
                        let _: () = msg_send![v,setFont:font];
                    }
                    if f[3] > size * 2.
                        && matches!(self.page, Page::Lyrics(_) | Page::Karaoke)
                        && size == 20.
                    {
                        let _: () = msg_send![v,setNumberOfLines:0isize];
                        let _: () = msg_send![v,setLineBreakMode:0isize];
                    }
                    if matches!(self.page, Page::Ticket(_)) && size == 21. && f[3] > 50. {
                        let _: () = msg_send![v,setNumberOfLines:2isize];
                    }
                    if self.page.collection() && size == 25. {
                        let _: () = msg_send![v,setNumberOfLines:2isize];
                        let _: () = msg_send![v,setMinimumScaleFactor:0.80f64];
                    }
                    if (self.page.settings()
                        || self.page == Page::Identity
                        || matches!(
                            self.page,
                            Page::Support
                                | Page::Compose
                                | Page::Ticket(_)
                                | Page::Downloads
                                | Page::RemoveImport(_)
                                | Page::Devices
                                | Page::ConfirmAccess(_)
                        ))
                        && f[3] >= 32.
                        && size <= 15.
                    {
                        let _: () = msg_send![v,setNumberOfLines:2isize];
                    }
                    if scrolling
                        && f[3] >= size * 1.9
                        && (self.page.settings()
                            || self.page.support_panel()
                            || matches!(
                                self.page,
                                Page::Widgets
                                    | Page::Library
                                    | Page::Subscription
                                    | Page::Account
                                    | Page::Together
                                    | Page::TransferList
                            ))
                    {
                        let _: () = msg_send![v,setNumberOfLines:0isize];
                        let _: () = msg_send![v,setLineBreakMode:0isize];
                    }
                    if self.page == Page::TransferList && size <= 14. && f[3] >= 40. && center {
                        let _: () = msg_send![v,setNumberOfLines:1isize];
                        let _: () = msg_send![v,setMinimumScaleFactor:0.68f64];
                    }
                    if center && self.page.is_player() && size == 13. {
                        let _: () = msg_send![v,setNumberOfLines:2isize];
                    }
                    let _: () = msg_send![v,setText:&*ns(&s)];
                    if scrolling
                        && size == 25.
                        && matches!(&self.page, Page::Artist(name) if name == &s)
                    {
                        // The same label can contain one or two vertically centered lines.
                        // Cache the actual text edge in scroll coordinates, not the avatar edge.
                        let bounds: NSRect = msg_send![v, bounds];
                        let text: NSRect =
                            msg_send![v,textRectForBounds:bounds,limitedToNumberOfLines:2isize];
                        self.controls.artist_title_bottom =
                            Some(f[1] + (text.origin.y + text.size.height).min(f[3]));
                    }
                    if marquee && !UIAccessibilityIsReduceMotionEnabled().as_bool() {
                        let size: NSSize = msg_send![v, intrinsicContentSize];
                        if size.width > f[2] + 2. {
                            let width = size.width.ceil() + 2.;
                            let _: () = msg_send![v,setFrame:rect([0.,0.,width,f[3]])];
                            animation(
                                layer(v),
                                "transform.translation.x",
                                0.,
                                f[2] - width,
                                ((width - f[2]) / 21.).clamp(3., 16.),
                                true,
                            )
                        }
                    }
                }
                Item::FavoriteHeart => {
                    if self.page == Page::Library {
                        self.controls.library_heart = Some((parent, f));
                    }
                    heart_art(parent, f, self.db.theme)
                }
                Item::SectionIcon(page, name, size) => {
                    let icon = symbol(parent, f, name, size, 0xffffffe6);
                    self.controls.reveal_icons.push((page, icon));
                }
                Item::Symbol(icon, size, c) => {
                    let v = if !scrolling
                        && !self.controls.mini_rim.is_null()
                        && matches!(icon, "pause.fill" | "play.fill")
                    {
                        symbol_weight(
                            parent,
                            f,
                            if icon == "pause.fill" { "pause" } else { icon },
                            size,
                            c,
                            3,
                        )
                    } else {
                        symbol(parent, f, icon, size, c)
                    };
                    self.controls.symbols.push((v, icon));
                }
                Item::Cover(id, r) => {
                    if self.page == Page::Full {
                        self.carousel(parent, f, r, false);
                    } else {
                        self.tile(parent, f, r, &id, scrolling.then_some(f[1]));
                    }
                }
                Item::Tap(action, title) => {
                    if !scrolling && matches!(action, Action::Go(Page::Full)) {
                        self.carousel(parent, f, 0., true);
                        continue;
                    }
                    let b = add(parent, msg_send![class!(UIButton), new], f);
                    let _: () = msg_send![b,setAccessibilityLabel:&*ns(&title)];
                    if matches!(action, Action::SaveNickname | Action::WidgetClaim) {
                        let widget = matches!(action, Action::WidgetClaim);
                        style(
                            b,
                            if widget { 26. } else { 14. },
                            0,
                            if widget { 0 } else { 0xffffff20 },
                        );
                        let _: () = msg_send![b,setTitle:&*ns(&title),forState:0usize];
                        let title_label: Obj = msg_send![b, titleLabel];
                        let _: () = msg_send![title_label,setFont:rounded(15.,0.3)];
                        self.controls.profile_button = b;
                        self.update_profile_button();
                    }
                    if matches!(
                        action,
                        Action::Help(
                            crate::support::Command::Create | crate::support::Command::Reply(_)
                        )
                    ) {
                        style(b, 22., self.db.theme.accent(), 0);
                        if self.page == Page::Compose {
                            let _: () = msg_send![b,setTitle:&*ns(&title),forState:0usize];
                            let _: () =
                                msg_send![b,setTitleColor:color(0x000000ff),forState:0usize];
                            let l: Obj = msg_send![b, titleLabel];
                            let _: () = msg_send![l,setFont:rounded(15.,0.3)];
                        } else {
                            symbol(b, [0., 0., 44., 44.], "arrow.up", 19., 0x000000ff);
                        }
                        self.controls.help_button = b;
                        self.update_help_button();
                    }
                    if self.preference_menu(b, &action) {
                        continue;
                    }
                    if let Action::Help(c) = &action {
                        if self.help_menu(b, c) {
                            continue;
                        }
                    }
                    if let Action::ReplacementMenu(id) = &action {
                        self.replacement_menu(b, id);
                        continue;
                    }
                    if matches!(action, Action::SelectedMenu) {
                        self.selected_menu(b);
                        continue;
                    }
                    if matches!(action, Action::QueueMenu) {
                        self.queue_menu(b);
                        continue;
                    }
                    if matches!(action, Action::TrackOptions) {
                        self.track_options(b);
                        continue;
                    }
                    if matches!(action, Action::SortMenu) {
                        self.sort_menu(b);
                        continue;
                    }
                    if let Action::CollectionMenu(id) = &action {
                        self.collection_menu(b, id.as_deref());
                        continue;
                    }
                    if let Action::Go(Page::Track(id)) = &action {
                        self.track_menu(b, id);
                        continue;
                    }
                    if let Action::OpenArtist(name) = &action {
                        let names = crate::collections::performers(name);
                        if names.len() > 1 {
                            self.artist_menu(b, names);
                            continue;
                        }
                    }
                    let _: () = msg_send![b,setTag:self.buttons.len() as isize];
                    let _: () = msg_send![b,addTarget:self.delegate,action:sel!(tap:),forControlEvents:64usize];
                    if matches!(action, Action::Repeat)
                        || self.page == Page::Queue && matches!(action, Action::Play(_))
                        || self.page == Page::Home
                            && scrolling
                            && matches!(action, Action::Toggle | Action::StartWave)
                    {
                        long_press(b, self.delegate)
                    }
                    self.buttons.push(action)
                }
                Item::TextArea(text, editable) => {
                    let v = add(parent, msg_send![class!(UITextView), new], f);
                    let _: () = msg_send![v,setBackgroundColor:color(0)];
                    let _: () = msg_send![v,setFont:rounded(15.,0.)];
                    let _: () = msg_send![v,setTextColor:color(0xffffffff)];
                    let _: () = msg_send![v,setText:&*ns(&text)];
                    let _: () = msg_send![v,setEditable:editable];
                    let _: () = msg_send![v,setSelectable:true];
                    let _: () = msg_send![v,setScrollsToTop:false];
                    if editable {
                        if self.page.support_panel() {
                            let title = if self.page == Page::Compose {
                                "Что произошло?"
                            } else if self.db.session.support.admin {
                                "Ответ пользователю"
                            } else {
                                "Дополнить обращение"
                            };
                            let l = label(v, [5., 7., f[2] - 10., 20.], 15., 0., 0xffffff55, 0);
                            let _: () = msg_send![l,setText:&*ns(title)];
                            let _: () = msg_send![l,setHidden:!text.is_empty()];
                            let _: () = msg_send![v,setAccessibilityLabel:&*ns(title)];
                            self.controls.help_hint = l;
                            let _: () = msg_send![v,setDelegate:self.delegate];
                        }
                        self.inputs.push(v)
                    } else {
                        let needed: NSSize = msg_send![v,sizeThatFits:NSSize::new(f[2],1000000.)];
                        let _: () = msg_send![v,setScrollEnabled:needed.height>f[3]];
                    }
                }
                Item::Input(hint, text, secret) => {
                    let v = add(parent, msg_send![class!(UITextField), new], f);
                    let _: () =
                        msg_send![v,setFont:rounded(if self.page==Page::Compose{15.}else{17.},0.)];
                    if matches!(self.page, Page::Compose | Page::TransferList) {
                        let _: () = msg_send![v,addTarget:self.delegate,action:sel!(helpChanged:),forControlEvents:1usize<<17];
                    }
                    let _: () = msg_send![v,setAutocapitalizationType:0isize];
                    let _: () = msg_send![v,setAutocorrectionType:1isize];
                    let _: () = msg_send![v,setSecureTextEntry:secret];
                    let _: () = msg_send![v,setPlaceholder:&*ns(hint)];
                    let _: () = msg_send![v,setText:&*ns(&text)];
                    let _: () = msg_send![v,setTextColor:color(0xffffffff)];
                    let _: () = msg_send![v,setTintColor:color(0xffffffff)];
                    let _: () = msg_send![v,setClearButtonMode:1isize];
                    let action = match self.page {
                        Page::Moments(_) => {
                            let _: () = msg_send![v,addTarget:self.delegate,action:sel!(parameter:),forControlEvents:1usize<<17];
                            Some(Action::SaveClip)
                        }
                        Page::Search => {
                            let _: () = msg_send![v,addTarget:self.delegate,action:sel!(searchChanged:),forControlEvents:1usize<<17];
                            Some(Action::Find)
                        }
                        Page::Account | Page::Widgets if !self.account.is_empty() => {
                            let _: () = msg_send![v,addTarget:self.delegate,action:sel!(profileChanged:),forControlEvents:1usize<<17];
                            if self.page == Page::Widgets {
                                let font: Obj = msg_send![class!(UIFont),monospacedSystemFontOfSize:17f64,weight:0.3f64];
                                let _: () = msg_send![v,setFont:font];
                                let _: () = msg_send![v,setAutocapitalizationType:3isize];
                                let _: () =
                                    msg_send![v,setEnabled:!self.db.session.services.widget_busy];
                                None
                            } else {
                                Some(Action::SaveNickname)
                            }
                        }
                        Page::TransferList if self.db.session.services.import.manual.is_some() => {
                            Some(Action::TransferCommand(crate::transfer::Command::Lookup(
                                false,
                            )))
                        }
                        Page::Smart => Some(Action::CreateRule),
                        Page::Lyrics(_) => Some(Action::SearchLyrics),
                        Page::Devices => Some(Action::AccessChange(crate::access::Change::Join)),
                        Page::SaveQueue => Some(Action::ConfirmQueueSave),
                        Page::Editor(_, false) => Some(Action::NewList),
                        ref p if p.collection() => Some(Action::ApplySearch),
                        Page::Account if self.challenge.is_some() => Some(Action::Code(false)),
                        Page::Account if secret => Some(Action::Login(false)),
                        _ => None,
                    };
                    if let Some(a) = action {
                        let _: () = msg_send![v,setReturnKeyType:if self.page==Page::Search{6isize}else{9isize}];
                        let _: () = msg_send![v,setTag:self.buttons.len() as isize];
                        let _: () = msg_send![v,addTarget:self.delegate,action:sel!(tap:),forControlEvents:1usize<<19];
                        self.buttons.push(a);
                    }
                    self.inputs.push(v)
                }
                Item::SleepClock => {
                    self.controls.sleep_clock = label(parent, f, 35., 0.32, 0xffffffff, 1);
                }
                Item::Story(card) => {
                    let card = stories::card_view(f, &card, false);
                    let _: () = msg_send![parent,addSubview:&*card];
                }
                Item::Fragment => {
                    let text = label(parent, f, 14., 0.18, 0xffffffac, 0);
                    self.controls.fragment = text;
                    fragment(&self.db.session.editor, text);
                }
                Item::Parameter(p) => {
                    let e = &self.db.session.editor;
                    let [x, y, w, _] = f;
                    let band = matches!(p, crate::personal::Parameter::Band(_));
                    let (l, r, s) = if band {
                        (
                            [x, y, 34., 44.],
                            [x + w - 44., y, 44., 44.],
                            [x + 38., y, w - 88., 44.],
                        )
                    } else {
                        (
                            [x, y, w - 108., 24.],
                            [x + w - 108., y, 108., 24.],
                            [x, y + 24., w, 44.],
                        )
                    };
                    let title = label(parent, l, if band { 13. } else { 15. }, 0.18, 0xffffffff, 0);
                    let _: () = msg_send![title,setText:&*ns(p.title())];
                    let text = label(parent, r, 14., 0.14, 0xffffffbc, 2);
                    let v = add(parent, msg_send![class!(UISlider), new], s);
                    let (min, max, _) = e.range(p);
                    let _: () = msg_send![v,setMinimumValue:min as f32];
                    let _: () = msg_send![v,setMaximumValue:max as f32];
                    let _: () = msg_send![v,setMinimumTrackTintColor:color(self.db.theme.accent())];
                    let _: () = msg_send![v,setMaximumTrackTintColor:color(0xffffff44)];
                    let _: () = msg_send![v,setAccessibilityLabel:&*ns(p.title())];
                    let _: () = msg_send![v,addTarget:self.delegate,action:sel!(parameter:),forControlEvents:4096usize];
                    update_parameter(e, p, v, text);
                    self.controls.parameters.push((p, v, text))
                }
                Item::Timeline => {
                    let v = add(parent, msg_send![class!(UISlider), new], f);
                    let _: () = msg_send![v,setContinuous:true];
                    let _: () = msg_send![v,setAccessibilityLabel:&*ns("Позиция трека")];
                    let config: Obj = msg_send![class!(UIImageSymbolConfiguration),configurationWithPointSize:8f64,weight:5isize];
                    let dot: Obj = msg_send![class!(UIImage),systemImageNamed:&*ns("circle.fill"),withConfiguration:config];
                    let _: () = msg_send![v,setThumbImage:dot,forState:0usize];
                    let _: () = msg_send![v,setTintColor:color(0xffffffff)];
                    let raw: Obj = msg_send![class!(UITapGestureRecognizer), alloc];
                    let tap: Owned = Retained::from_raw(
                        msg_send![raw,initWithTarget:self.delegate,action:sel!(tapTimeline:)],
                    )
                    .unwrap();
                    let _: () = msg_send![v,addGestureRecognizer:&*tap];
                    let _: () = msg_send![v,setMinimumTrackTintColor:color(0xffffffff)];
                    let _: () = msg_send![v,setMaximumTrackTintColor:color(0)];
                    self.controls.buffer_track =
                        Some(buffer::BufferTrack::mount(parent, v, f, self.db.theme));
                    let _: () = msg_send![v,addTarget:self.delegate,action:sel!(seekSlider:),forControlEvents:4096usize];
                    let _: () = msg_send![v,addTarget:self.delegate,action:sel!(endSeek:),forControlEvents:64usize|128];
                    self.controls.slider = v;
                }
                Item::Time(end) => {
                    let v = label(parent, f, 12., 0.15, 0xffffffbe, if end { 2 } else { 0 });
                    let font: Obj = msg_send![class!(UIFont),monospacedDigitSystemFontOfSize:12f64,weight:0.2f64];
                    let _: () = msg_send![v,setFont:font];
                    if end {
                        self.controls.length = v
                    } else {
                        self.controls.elapsed = v
                    }
                }
                Item::Ring => self.ring(parent, f),
                Item::InlineLyric(layout) => self.mount_inline(parent, layout),
                Item::LiveLine => {
                    let v = if self.page == Page::Home {
                        words::lyric_label(
                            parent,
                            f,
                            self.db.settings.lyric_glow || !self.db.settings.static_text,
                            ui::LyricStyle::HOME,
                        )
                    } else {
                        let v = label(parent, f, 19., 0.3, 0xffffffdf, 1);
                        let _: () = msg_send![v,setNumberOfLines:2isize];
                        v
                    };
                    self.controls.lines.views[2] = v;
                }
                Item::LyricLine(relative) => {
                    let current = relative == 0;
                    let size = if current {
                        (f[2] / 12.).clamp(20., 28.)
                    } else {
                        (f[2] / 16.).clamp(16., 22.)
                    };
                    let v = label(
                        parent,
                        f,
                        size,
                        if current { 0.4 } else { 0.28 },
                        if current { 0xffffffff } else { 0xffffff66 },
                        1,
                    );
                    let _: () = msg_send![v,setNumberOfLines:if current{3isize}else{2isize}];
                    let _: () = msg_send![v,setMinimumScaleFactor:0.72f64];
                    self.controls.lines.views[(relative + 2) as usize] = v;
                }
                Item::Portrait(name) => {
                    let tile = panel(
                        parent,
                        f,
                        if self.page == Page::Artists {
                            18.
                        } else {
                            f[2] / 2.
                        },
                        0xffffff14,
                        0,
                    );
                    let local = [0., 0., f[2], f[3]];
                    let initial = label(tile, local, f[2] * 0.38, 0.3, 0xffffffa6, 1);
                    let letter = name
                        .trim()
                        .chars()
                        .take(1)
                        .collect::<String>()
                        .to_uppercase();
                    let _: () = msg_send![initial,setText:&*ns(&letter)];
                    let v = add(tile, msg_send![class!(UIImageView), new], local);
                    let _: () = msg_send![v,setContentMode:2isize];
                    self.art
                        .bind(v, &format!("portrait:{name}"), Some(f[1]), f[2]);
                }
                Item::Avatar => {
                    let tile = panel(parent, f, f[2] / 2., 0x000000ff, 0xffffff20);
                    if matches!(self.page, Page::Home | Page::Search) {
                        self.controls.reveal_icons.push((Page::Account, tile));
                    }
                    let local = [0., 0., f[2], f[3]];
                    let v = label(tile, local, f[2] * 0.48, 0.62, 0xffffffff, 1);
                    let _: () = msg_send![v,setText:&*ns("N")];
                    if self.db.avatar.is_some() {
                        let view = add(tile, msg_send![class!(UIImageView), new], local);
                        self.art.bind_avatar(view);
                        let _: () = msg_send![view,setContentMode:2isize];
                    }
                }
                Item::Route => {
                    let v = add(parent, msg_send![class!(AVRoutePickerView), new], f);
                    let _: () = msg_send![v,setTintColor:color(0)];
                    let _: () = msg_send![v,setActiveTintColor:color(0)];
                    let name = self
                        .live
                        .remote_label()
                        .unwrap_or_else(|| self.output.local_label().to_owned());
                    let caption = ns(&name);
                    let _: () = msg_send![v,setAccessibilityLabel:&*caption];
                    let _: () = msg_send![v,setAccessibilityHint:&*ns("Выбрать аудиовыход на этом устройстве")];
                    let mut line = f;
                    let model = self.scene_model();
                    let notice = !model.notice.is_empty();
                    let source = model.playing_caption();
                    if notice || source.is_some() {
                        line[3] = 23.;
                    }
                    if let Some(source) = source.filter(|_| !notice) {
                        let caption = ns(&source);
                        let _: () = msg_send![v,setAccessibilityValue:&*caption];
                        let subtitle = label(
                            parent,
                            [f[0], f[1] + 23., f[2], 20.],
                            12.5,
                            0.16,
                            0xffffffb8,
                            1,
                        );
                        let _: () = msg_send![subtitle,setText:&*caption];
                        let _: () = msg_send![subtitle,setMinimumScaleFactor:0.84f64];
                        let _: () = msg_send![subtitle,setIsAccessibilityElement:false];
                        let _: () = msg_send![subtitle,setUserInteractionEnabled:false];
                    }
                    let text = label(parent, line, 15., 0.3, 0xffffffff, 1);
                    let _: () = msg_send![text,setText:&*caption];
                    let _: () = msg_send![text,setMinimumScaleFactor:0.8f64];
                    let _: () = msg_send![text,setIsAccessibilityElement:false];
                    let _: () = msg_send![text,setUserInteractionEnabled:false];
                }
            }
        }
    }
    pub(super) fn displayed_line(&self) -> Option<isize> {
        self.controls.lines.index
    }
    pub(super) unsafe fn pulse(&self, action: &Action) {
        if matches!(
            action,
            Action::Period(_) | Action::Sort(_) | Action::Pin(_) | Action::LocalSearch
        ) {
            if let Some((_, _, s)) = self.visible {
                animation(layer(s), "opacity", 0.68, 1., 0.18, false)
            }
        }
        for &(v, icon) in &self.controls.symbols {
            let enabled = match action {
                Action::Like(_) => icon.starts_with("heart"),
                Action::Hide(_) => icon.starts_with("hand.thumbsdown"),
                Action::Toggle => matches!(icon, "pause.fill" | "play.fill"),
                Action::Shuffle => icon == "shuffle",
                Action::Repeat => icon.starts_with("repeat"),
                Action::ToggleLyrics => icon.starts_with("text.bubble"),
                Action::Next => icon == "forward.end",
                Action::Prev => icon == "backward.end",
                _ => false,
            };
            if enabled {
                animation(layer(v), "transform.scale", 0.62, 1., 0.19, false)
            }
        }
    }
    pub(super) unsafe fn sleep_clock(&self) {
        let v = self.controls.sleep_clock;
        if v.is_null() {
            return;
        }
        let text = self
            .sleep_until
            .map(|t| {
                clock(
                    t.saturating_duration_since(Instant::now())
                        .as_secs_f64()
                        .ceil(),
                )
            })
            .unwrap_or_else(|| "Выключен".into());
        let _: () = msg_send![v,setText:&*ns(&text)];
    }
    pub(super) unsafe fn progress(&mut self) {
        self.progress_at(self.db.queue.position)
    }
    pub(super) unsafe fn update_mini_progress(&mut self, pos: f64, duration: f64) {
        let c = &mut self.controls;
        if let Some(track) = &mut c.buffer_track {
            track.update(self.player.buffer_display(self.db.queue.position, duration));
        }
        if c.ring.is_null() {
            return;
        }
        let (end, loading) =
            crate::playback::mini_progress(pos, duration, self.player.loading_buffer());
        let spin = loading && !UIAccessibilityIsReduceMotionEnabled().as_bool();
        let _: () = msg_send![c.ring,setStrokeEnd:end];
        if spin == c.spinning {
            return;
        }
        c.spinning = spin;
        let key = ns("transform.rotation.z");
        if spin {
            let a: Obj = msg_send![class!(CABasicAnimation),animationWithKeyPath:&*key];
            let angle: Obj = msg_send![class!(NSNumber),numberWithDouble:std::f64::consts::TAU];
            let _: () = msg_send![a,setByValue:angle];
            let _: () = msg_send![a,setDuration:1.4f64];
            let _: () = msg_send![a,setRepeatCount:f32::MAX];
            let _: () = msg_send![c.ring,addAnimation:a,forKey:&*key];
        } else {
            let _: () = msg_send![c.ring,removeAnimationForKey:&*key];
        }
    }
    unsafe fn progress_at(&mut self, mut pos: f64) {
        let duration = self.duration();
        self.update_mini_progress(pos, duration);
        let c = &mut self.controls;
        if !c.slider.is_null() {
            let tracking: bool = msg_send![c.slider, isTracking];
            if tracking {
                let value: f32 = msg_send![c.slider, value];
                pos = value as f64 * duration;
            } else {
                let _: () = msg_send![c.slider,setValue:fraction(pos,duration) as f32];
            }
            for (i, (v, t)) in [(c.elapsed, pos), (c.length, (duration - pos).max(0.))]
                .into_iter()
                .enumerate()
            {
                if v.is_null() || c.digits[i] == Some(t as u64) {
                    continue;
                }
                if c.digits[i].is_some() && !tracking {
                    animation(
                        layer(v),
                        "transform.translation.y",
                        if i == 0 { 3. } else { -3. },
                        0.,
                        0.15,
                        false,
                    )
                }
                c.digits[i] = Some(t as u64);
                let text = if i == 1 {
                    format!("−{}", clock(t))
                } else {
                    clock(t)
                };
                let _: () = msg_send![v,setText:&*ns(&text)];
            }
        }
        self.show_words(pos)
    }
    unsafe fn scene_at(&mut self, size: (f64, f64, f64, f64)) -> ui::Scene {
        let (w, h, top, bottom) = size;
        if matches!(
            self.page,
            Page::Identity | Page::Stories(_) | Page::StoryPicker
        ) {
            self.db.session.identity.clock = calendar()
        }
        self.db.session.services.now = now();
        if self.page == Page::Home {
            self.db
                .refresh_home(self.connected, self.db.session.services.now);
        }
        self.db.session.browse.shown =
            crate::browse::project(&self.db, &self.page, self.ids(), self.connected, now());
        ui::scene(&self.scene_model(), w, h, top, bottom)
    }
    fn scene_model(&self) -> Model<'_> {
        Model {
            db: &self.db,
            page: &self.page,
            ids: &self.db.session.browse.shown,
            offset: self.offset,
            query: if matches!(self.page, Page::Lyrics(_)) {
                &self.lyric_query
            } else {
                &self.query
            },
            playing: self.player.playing,
            playback: &self.live.replica,
            signed_in: !self.account.is_empty(),
            email: &self.email,
            challenge: self.challenge.is_some(),
            busy: self.busy,
            connected: self.connected,
            notice: if self.refill.waiting {
                "Пополняем «Твой ритм»…"
            } else if self.notice.is_empty() && self.page.is_player() {
                self.player.playback_note()
            } else {
                &self.notice
            },
            wave_loading: self.wave_loading || self.refill.waiting,
            minutes: self.sleep_until.map(|t| {
                t.saturating_duration_since(Instant::now())
                    .as_secs()
                    .div_ceil(60)
            }),
            downloading: &self.downloading,
        }
    }
    // Keep the text field (including marked text and cursor) mounted while replacing rows.
    unsafe fn paint_results(
        &mut self,
        scroll: Obj,
        mut scene: ui::Scene,
        size: (f64, f64, f64, f64),
    ) {
        let Some(i) = scene
            .content
            .iter()
            .position(|(_, item)| matches!(item, Item::Input(..)))
        else {
            return;
        };
        self.results_dirty = false;
        let tail = scene.content.split_off(i + 1);
        let y = scene.content[i].0[1];
        self.controls.rows = Default::default();
        if let Some(previous) = self.controls.results.take() {
            self.buttons.truncate(previous.buttons);
            self.art.truncate(previous.art);
            self.controls.symbols.truncate(previous.symbols);
            let _: () = msg_send![&*previous.body, removeFromSuperview];
        } else {
            self.paint(scroll, scene.content, true)
        }
        let body: Owned = msg_send![class!(UIView), new];
        let _: () = msg_send![&*body,setFrame:rect([0.,y,scene.viewport[2],scene.height-y])];
        let _: () = msg_send![&*body,setBounds:rect([0.,y,scene.viewport[2],scene.height-y])];
        let _: () = msg_send![scroll,addSubview:&*body];
        if let Some(&field) = self.inputs.first() {
            let _: () = msg_send![scroll,bringSubviewToFront:field];
        }
        let _: () = msg_send![scroll,setContentSize:NSSize::new(scene.viewport[2],scene.height)];
        let view = Retained::as_ptr(&body) as Obj;
        self.controls.results = Some(Results {
            body,
            buttons: self.buttons.len(),
            symbols: self.controls.symbols.len(),
            art: self.art.len(),
            size,
        });
        self.paint(view, tail, true);
        self.mount_rows();
        animation(layer(view), "opacity", 0.76, 1., 0.14, false)
    }
    pub(super) unsafe fn refresh_results(&mut self, editing: bool, redraw: bool) -> bool {
        let Some(results) = &self.controls.results else {
            return false;
        };
        let size = results.size;
        let Some((page, _, scroll)) = &self.visible else {
            return false;
        };
        if *page != self.page {
            return false;
        }
        let scroll = *scroll;
        let Some(&field) = self.inputs.first() else {
            return false;
        };
        let marked: Obj = msg_send![field, markedTextRange];
        if !marked.is_null() {
            return false;
        }
        let text = self.input(0).trim().to_owned();
        let global = self.page == Page::Search;
        let changed = if global {
            text != self.query
        } else {
            self.db.session.browse.query.as_ref() != Some(&text)
        };
        if changed {
            self.offset = 0;
            if global {
                self.lookup(text)
            } else {
                self.db.session.browse.query = Some(text)
            }
            let frame: NSRect = msg_send![field, frame];
            let y = if global {
                0.
            } else {
                (frame.origin.y - 58.).max(0.)
            };
            let _: () = msg_send![scroll,setContentOffset:NSPoint::new(0.,y)];
        }
        if changed || self.results_dirty || editing && redraw {
            let mut scene = self.scene_at(size);
            // Keep the mounted input and the action at its trailing edge aligned
            // if a network status line appears during editing.
            let frame: NSRect = msg_send![field, frame];
            if let Some(i) = scene
                .content
                .iter()
                .position(|(_, n)| matches!(n, Item::Input(..)))
            {
                let dy = frame.origin.y - scene.content[i].0[1];
                for (f, _) in &mut scene.content[i..] {
                    f[1] += dy
                }
                scene.height = (scene.height + dy).max(scene.viewport[3])
                    + if editing {
                        (size.1 * 0.42).min(360.)
                    } else {
                        0.
                    };
            }
            self.paint_results(scroll, scene, size);
        }
        changed
    }
    unsafe fn open_mini(&mut self) {
        self.act(Action::Go(Page::Full));
        self.fold.from_mini = self.page == Page::Full;
        self.draw();
    }

    pub(super) unsafe fn draw(&mut self) {
        self.capture_help();
        let bounds: NSRect = msg_send![&*self.root, bounds];
        let (w, h) = (bounds.size.width, bounds.size.height);
        if w < 300. || h < 260. {
            return;
        }
        let guide: Obj = msg_send![&*self.root, safeAreaLayoutGuide];
        let safe: NSRect = msg_send![guide, layoutFrame];
        let top = if safe.origin.y > 0. {
            safe.origin.y + 4.
        } else if h > w {
            52.
        } else {
            4.
        };
        let bottom = if safe.size.height > 0. {
            (h - safe.size.height - safe.origin.y).max(10.)
        } else {
            28.
        };
        let resized = self.last_size != (w as i32, h as i32);
        // An asynchronous update must not swap the view mid-transition.
        if self.fold.expanding() && !resized && self.page == Page::Full {
            self.pending_draw = true;
            return;
        }
        self.last_size = (w as i32, h as i32);
        let previous = self.visible.as_ref().map(|(p, _, _)| p.clone());
        let changed = self
            .visible
            .as_ref()
            .is_none_or(|(p, _, _)| *p != self.page);
        if let Some((page, index, view)) = self.visible.take().filter(|(p, _, _)| !p.is_player()) {
            let p: NSPoint = msg_send![view, contentOffset];
            if self.positions.len() > 150 {
                self.positions.retain(|key, _| {
                    self.stack.contains(key) || key == &(self.page.clone(), self.offset)
                })
            }
            self.positions.insert((page, index), p.y.max(0.));
        }
        for &(name, row) in &self.controls.home.rows {
            let point: NSPoint = msg_send![row, contentOffset];
            self.db.session.home_offsets.insert(name, point.x);
        }
        let mut scene = self.scene_at((w, h, top, bottom));
        let dock = scene
            .fixed
            .iter()
            .find_map(|(f, item)| matches!(item, Item::MiniPlayerOutline).then_some(*f));
        let guide =
            if self.page == Page::Home && self.coach < ui::coach::STEPS && !self.account.is_empty()
            {
                ui::coach::play_button(&scene)
                    .zip(dock)
                    .map(|(play, mini)| {
                        ui::coach::overlay(
                            self.coach,
                            w,
                            h,
                            play,
                            mini,
                            self.db.queue.current().is_some(),
                        )
                    })
            } else {
                None
            };
        let from_mini = std::mem::take(&mut self.fold.from_mini);
        let mut opening = None;
        if self.page == Page::Full
            && (from_mini
                || changed
                    && self.fold.behind.is_none()
                    && self.fold.mini.is_some()
                    && previous
                        .as_ref()
                        .is_some_and(|p| !p.is_player() && !p.modal()))
        {
            if let Some(view) = self.scroll.as_ref() {
                let mini = *self
                    .fold
                    .mini
                    .get_or_insert_with(|| ui::coach::dock_frame(w, h, bottom));
                let snap: Obj = msg_send![&**view,snapshotViewAfterScreenUpdates:false];
                let behind = Retained::retain(snap).unwrap_or_else(|| view.clone());
                let _: () = msg_send![&*behind,setUserInteractionEnabled:false];
                self.fold.behind = Some(behind);
                if !resized && !UIAccessibilityIsReduceMotionEnabled().as_bool() {
                    opening = Some(mini);
                }
            }
        }
        let closing = previous == Some(Page::Full)
            && !self.stack.last().is_some_and(|(p, _)| p.is_player())
            && dock.is_some()
            && !UIAccessibilityIsReduceMotionEnabled().as_bool();
        // A rotation or external navigation can replace the view before
        // its recognizer reports cancellation. Never leave moving() stuck.
        if !closing && (resized || self.fold.moving()) {
            self.fold.cancel(w, h, bottom);
        }
        let track = self.db.queue.current().map(str::to_string);
        let new_track = !changed && self.controls.track != track;
        self.pending_draw = false;
        let inline_visible =
            self.page == Page::Full && !changed && !new_track && self.controls.lines.visible;
        // The outgoing container owns these views until the swap below.
        let heart = self.controls.library_heart;
        let source_icon = self
            .controls
            .reveal_icons
            .iter()
            .find_map(|(page, icon)| (*page == self.page).then_some(*icon));
        let sheet = self.controls.library_sheet;
        self.controls = Controls {
            track,
            ..Default::default()
        };
        self.controls.lines.visible = inline_visible;
        self.art.reset();
        self.buttons.clear();
        self.inputs.clear();
        let container: Owned = msg_send![class!(UIView), new];
        let parent = Retained::as_ptr(&container) as Obj;
        let _: () = msg_send![parent,setFrame:bounds];
        self.backdrop(
            parent,
            [0., 0., w, h],
            scene.ambient,
            scene.background.as_deref(),
        );
        let scene_sheet_is_none = scene.sheet.is_none();
        let parent = if let Some(frame) = scene.sheet {
            let host = self.sheet(parent, frame, previous.as_ref(), bounds);
            scene.viewport[0] -= frame[0];
            scene.viewport[1] -= frame[1];
            for (f, _) in &mut scene.fixed {
                f[0] -= frame[0];
                f[1] -= frame[1];
            }
            host
        } else {
            if !matches!(
                self.page,
                Page::Features
                    | Page::Equalizer
                    | Page::RevokeWidgets
                    | Page::Stories(_)
                    | Page::StoryPicker
            ) {
                self.underlay = None;
            }
            parent
        };
        let s = if self.page.is_player() {
            add(parent, msg_send![class!(UIView), new], scene.viewport)
        } else {
            let s = surface::list_scroll(parent, &scene);
            let _: () = msg_send![s,setContentInsetAdjustmentBehavior:2isize];
            let _: () = msg_send![s,setKeyboardDismissMode:if self.page.support_panel(){2isize}else{1isize}];
            if matches!(self.page, Page::Support | Page::Ticket(_)) {
                let refresh: Owned = msg_send![class!(UIRefreshControl), new];
                let _: () = msg_send![&*refresh,addTarget:self.delegate,action:sel!(helpRefresh:),forControlEvents:1usize<<12];
                let _: () = msg_send![s,setRefreshControl:&*refresh];
                let _: () = msg_send![s,setAlwaysBounceVertical:true];
            }
            let _: () = msg_send![s,setDelegate:self.delegate];
            let _: () = msg_send![s,setShowsVerticalScrollIndicator:self.page.settings() || self.page.support_panel() || self.page==Page::TransferList];
            let _: () = msg_send![s,setContentSize:NSSize::new(scene.viewport[2],scene.height)];
            let key = (self.page.clone(), self.offset);
            let focus = scene.queue_focus.filter(|_| {
                new_track
                    || changed
                        && !matches!(
                            previous,
                            Some(Page::Track(_) | Page::SaveQueue | Page::ClearQueue)
                        )
            });
            if let Some(offset) = focus.or_else(|| self.positions.get(&key).copied()) {
                let y = offset.min((scene.height - scene.viewport[3]).max(0.));
                let _: () = msg_send![s,setContentOffset:NSPoint::new(0.,y)];
            }
            s
        };
        self.visible = Some((self.page.clone(), self.offset, s));
        self.paint(parent, std::mem::take(&mut scene.fixed), false);
        if self.page == Page::Search
            || self.page.collection() && self.db.session.browse.query.is_some()
        {
            self.paint_results(s, scene, (w, h, top, bottom))
        } else if self.page == Page::Home {
            self.paint_home(s, scene);
        } else {
            self.paint(s, scene.content, true);
            self.mount_rows();
        }
        self.update_scroll_title(s, false);
        if self.page == Page::Home {
            let _: () = msg_send![s,setAlwaysBounceVertical:true];
            let _: () = msg_send![s,setDirectionalLockEnabled:true];
            self.home_scroll(s);
        } else if self.page == Page::Full {
            gesture(s, self.delegate, 4);
            self.fold
                .attach(parent, self.delegate, self.controls.carousel.view);
        } else if matches!(self.page, Page::Stories(_)) {
            gesture(s, self.delegate, 2);
            gesture(s, self.delegate, 16);
        } else if !self.stack.is_empty() {
            gesture(parent, self.delegate, 1)
        }
        if let Some(nodes) = guide {
            let overlay = add(parent, msg_send![class!(UIView), new], [0., 0., w, h]);
            let _: () = msg_send![overlay,setAccessibilityViewIsModal:true];
            self.paint(overlay, nodes, false);
        }
        use ui::LibraryTransition::*;
        let transition = previous
            .as_ref()
            .map_or(Standard, |p| p.library_transition(&self.page));
        if changed && scene_sheet_is_none && !closing {
            if transition == Standard && opening.is_none() {
                self.transition(previous.as_ref());
            } else {
                let root_layer: Obj = msg_send![&*self.root, layer];
                let _: () = msg_send![root_layer,removeAnimationForKey:&*ns("page")];
            }
        }
        let _: () = msg_send![&*self.root,addSubview:&*container];
        if let Some(old) = self.scroll.replace(container.clone()) {
            let animated =
                transition != Standard && !UIAccessibilityIsReduceMotionEnabled().as_bool();
            if let Some((dim, host)) = sheet.filter(|_| animated && transition == DismissSheet) {
                motion::dismiss_sheet(&self.root, dim, host);
            }
            if closing {
                self.fold.finish(&self.root, old, dock.unwrap());
            } else if let Some(mini) = opening {
                self.fold.expand(self.delegate, container, old, mini);
            } else if let Some(source) = heart.filter(|_| animated && transition == RevealLikes) {
                motion::reveal_likes(container, old, source, self.db.theme);
            } else if let Some(icon) = source_icon
                .filter(|_| animated && matches!(transition, RevealSection | RevealProfile))
            {
                motion::reveal_icon(container, old, icon, transition == RevealProfile);
            } else {
                let _: () = msg_send![&*old, removeFromSuperview];
            }
        }
        if dock.is_some()
            || !self.page.is_player() && !self.stack.iter().any(|(p, _)| p.is_player())
        {
            self.fold.reset();
            self.fold.mini = dock;
        }
        if new_track {
            if !self.controls.mini_rim.is_null() {
                animation(self.controls.mini_rim, "lineWidth", 2.2, 1.1, 0.55, false);
            }
            self.controls.carousel.appear();
        }
        if self.player.playing
            && (self.db.session.clip_label.is_some()
                || !self.controls.slider.is_null()
                || !self.controls.lines.views[2].is_null()
                    && self
                        .db
                        .queue
                        .current()
                        .and_then(|id| self.db.lyrics.get(id))
                        .is_some_and(|l| !l.timed().is_empty()))
        {
            self.controls.lines.start(self.delegate);
        }
        self.progress();
        self.sleep_clock();
        self.load_art();
        self.now_playing();
    }
}

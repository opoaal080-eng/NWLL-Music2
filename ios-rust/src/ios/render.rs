//! Translate the Rust scene into UIKit views on the main thread. The container
//! retains its children until the next draw. Playback updates touch only the
//! small controls and artwork slots, never the entire scroll hierarchy.
use super::*;
mod menu;
mod edge;
pub(super) use edge::Edge;
mod motion;
mod stories;
mod words;
use crate::ui::Theme;
use crate::{
    playback::{clock, fraction},
    ui::{self, Action, Frame, Item, Model, Nodes},
};
pub(super) use motion::{page_tap, receive_touch, released, settled, scrolled};
pub(super) use stories::calendar;
pub(super) use words::sync_words;
#[link(name = "AVKit", kind = "framework")]
extern "C" {}
#[link(name = "QuartzCore", kind = "framework")]
extern "C" {}
#[derive(Default)]
pub(super) struct Controls {
    parameters: Vec<(crate::personal::Parameter, Obj, Obj)>,
    fragment: Obj,
    elapsed: Obj,
    sleep_clock: Obj,
    digits: [Option<u64>; 2],
    symbols: Vec<(Obj, &'static str)>,
    track: Option<String>,
    length: Obj,
    slider: Obj,
    ring: Obj,
    lines: words::Lines,
    carousel: motion::Carousel,
    results: Option<Results>,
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
    let config: Obj =
        msg_send![class!(UIImageSymbolConfiguration),configurationWithPointSize:size,weight:5isize];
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
    let base: Obj = msg_send![class!(UIFont),systemFontOfSize:size,weight:weight];
    let descriptor: Obj = msg_send![base, fontDescriptor];
    let design: Obj =
        msg_send![descriptor,fontDescriptorWithDesign:UIFontDescriptorSystemDesignRounded];
    if design.is_null() {
        return base;
    }
    msg_send![class!(UIFont),fontWithDescriptor:design,size:size]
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
    static UIFontDescriptorSystemDesignRounded: *const NSString;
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
unsafe fn heart_art(parent: Obj, f: Frame, size: f64, theme: Theme) {
    let frame = [0., 0., f[2], f[3]];
    let host = panel(parent, f, 0., 0, 0);
    let mask = symbol(host, frame, "heart.fill", size, 0xffffffff);
    let keep = Retained::retain(mask).unwrap();
    let _: () = msg_send![mask, removeFromSuperview];
    let _: () = msg_send![host,setMaskView:&*keep];
    let l: Obj = msg_send![class!(CAGradientLayer), layer];
    let _: () = msg_send![l,setFrame:rect(frame)];
    let colors: Obj = msg_send![class!(NSMutableArray), array];
    let palette = match theme {
        Theme::Terminal => [theme.accent(), theme.accent(), theme.accent() & 0xffffff6b],
        Theme::Vice => [0xffc457ff, 0xff648aff, 0x6b3db8ff],
        _ => [0xebc9ffff, 0xba7af5ff, 0x6b45bfff],
    };
    for c in palette {
        let _: () = msg_send![colors,addObject:cg(c)];
    }
    let _: () = msg_send![l,setColors:colors];
    let _: () = msg_send![l,setStartPoint:NSPoint::new(0.,0.)];
    let _: () = msg_send![l,setEndPoint:NSPoint::new(1.,1.)];
    let _: () = msg_send![layer(host),addSublayer:l];
    let angle: Obj = msg_send![class!(NSNumber),numberWithDouble:(-8.0f64).to_radians()];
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
pub(super) extern "C" fn hold(_: &AnyObject, _: Sel, g: Obj) {
    unsafe {
        let state: isize = msg_send![g, state];
        if state == 1 {
            with_app(|a| {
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
                4 if a.controls.carousel.view == msg_send![g, view] => Action::Go(Page::Full),
                4 => Action::Go(Page::Wave),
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
            a.pending_draw = true
        }
    })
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
    unsafe fn backdrop(&mut self, parent: Obj, f: Frame, _ambient: bool, current: Option<&str>) {
        use crate::glow::Placement;
        let [_, _, w, h] = f;
        let theme=self.db.theme;
        let _:()=msg_send![parent,setBackgroundColor:color(0x000000ff)];
        let g:Obj=msg_send![class!(CAGradientLayer),layer];
        let _:()=msg_send![g,setFrame:rect(f)];
        let colors:Obj=msg_send![class!(NSMutableArray),array];
        let base=match theme{
            Theme::Standard=>[0x0e1013ff,0x060606ff,0x000000ff],
            Theme::Winter=>[0x0e1c17ff,0x080d0aff,0x000000ff],
            Theme::Vice=>[0x331341ff,0x130e2bff,0x07040dff],
            Theme::Terminal=>[0x041219ff,0x020605ff,0x071510ff],
        };
        for c in base{let _:()=msg_send![colors,addObject:cg(c)];}
        let _:()=msg_send![g,setColors:colors];
        let _:()=msg_send![g,setStartPoint:NSPoint::new(0.,0.)];
        let _:()=msg_send![g,setEndPoint:NSPoint::new(1.,1.)];
        let _:()=msg_send![layer(parent),addSublayer:g];
        // Theme-specific decoration remains intentional; Standard never paints a cover image.
        if theme==Theme::Vice{
            glow(parent,[-0.65*w,-0.6*h,w*1.9,h*1.45],0xa1137999,10.);
            glow(parent,[0.,0.3*h,w*1.9,h*1.3],0x3271caa0,14.);
        }else if theme==Theme::Winter{
            glow(parent,[-0.65*w,-0.6*h,w*1.9,h*1.45],0x24604a88,10.);
            glow(parent,[0.,0.3*h,w*1.9,h*1.3],0xe6ca962c,14.);
        }else if theme==Theme::Terminal{
            glow(parent,[-0.65*w,-0.6*h,w*1.9,h*1.45],0x0c605350,10.);
            glow(parent,[0.,0.3*h,w*1.9,h*1.3],0x102c2444,14.);
        }
        let neutral=matches!(self.page,Page::Account|Page::Devices|Page::Premium|Page::Support|Page::SupportCompose|Page::SupportTicket(_)|Page::Together|Page::Transfer);
        self.edge.detach();
        if theme!=Theme::Terminal&&!neutral&&current.is_some()&&!self.account.is_empty(){
            let placement=if self.page.is_player(){Placement::Bottom}else if self.page==Page::Home{Placement::FullScreen}else{Placement::Top};
            self.edge.attach(parent,f,placement,if theme==Theme::Winter{1.15}else{1.8});
            self.edge.update(current,&self.dir);
        }
        if theme==Theme::Winter{
            for i in 1..68 {
                let x=((i*89)%173) as f64/173.*w;
                let y=((i*i*37+i*29)%277) as f64/277.*h;
                let d=if i%4==0{2.}else{1.};
                let v=panel(parent,[x,y,d,d],d/2.,0xffffff7c,0);
                animation(layer(v),"transform.translation.y",-50.,85.,5.+(i%8) as f64,true);
            }
        }
    }
    unsafe fn ring(&mut self, parent: Obj, f: Frame) {
        panel(parent, f, f[2] / 2., 0, 0xffffff48);
        let l: Obj = msg_send![class!(CAShapeLayer), layer];
        let path: Obj = msg_send![class!(UIBezierPath),bezierPathWithArcCenter:NSPoint::new(f[0]+f[2]/2.,f[1]+f[3]/2.),radius:f[2]/2.-0.8,startAngle:-std::f64::consts::FRAC_PI_2,endAngle:3.*std::f64::consts::FRAC_PI_2,clockwise:true];
        let p: *const std::ffi::c_void = msg_send![path, CGPath];
        let _: () = msg_send![l,setPath:p];
        let _: () = msg_send![l,setLineWidth:2f64];
        let _: () = msg_send![l,setStrokeColor:cg(self.db.theme.accent())];
        let _: () = msg_send![l,setFillColor:cg(0)];
        let _: () = msg_send![layer(parent),addSublayer:l];
        self.controls.ring = l;
    }
    unsafe fn paint(&mut self, parent: Obj, nodes: Nodes, scrolling: bool) {
        for (f, item) in nodes {
            match item {
                Item::Panel(c, r, b) => {
                    panel(parent, f, r, c, b);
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
                    if s.contains('\n') || self.page.settings() && f[3]>=34. && size<=15. {let _:()=msg_send![v,setNumberOfLines:0isize];}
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
                    if self.page.collection() && size == 25. {
                        let _: () = msg_send![v,setNumberOfLines:2isize];
                        let _: () = msg_send![v,setMinimumScaleFactor:0.80f64];
                    }
                    if (self.page.settings()
                        || self.page == Page::Identity
                        || matches!(self.page, Page::Downloads | Page::RemoveImport(_)))
                        && f[3] >= 32.
                        && size <= 15.
                    {
                        let _: () = msg_send![v,setNumberOfLines:2isize];
                    }
                    if center && self.page.is_player() && size == 13. {
                        let _: () = msg_send![v,setNumberOfLines:2isize];
                    }
                    if matches!(self.page, Page::Support | Page::SupportCompose | Page::SupportTicket(_) | Page::Premium) && !center && f[3] >= 32. {
                        let _: () = msg_send![v,setNumberOfLines:0isize];
                        let _: () = msg_send![v,setLineBreakMode:0isize];
                    }
                    let _: () = msg_send![v,setText:&*ns(&s)];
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
                Item::Symbol("heart.fill", size, _)
                    if size > 45. && matches!(self.page, Page::Library | Page::Likes) =>
                {
                    heart_art(parent, f, size, self.db.theme)
                }
                Item::Symbol(icon, size, c) => {
                    let v = symbol(parent, f, icon, size, c);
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
                    if let Action::ReplacementMenu(id) = &action {
                        self.replacement_menu(b, id);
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
                        || self.page == Page::Home
                            && scrolling
                            && matches!(action, Action::Toggle | Action::StartWave)
                    {
                        let raw: Obj = msg_send![class!(UILongPressGestureRecognizer), alloc];
                        let hold: Owned = Retained::from_raw(
                            msg_send![raw,initWithTarget:self.delegate,action:sel!(hold:)],
                        )
                        .unwrap();
                        let _: () = msg_send![&*hold,setMinimumPressDuration:0.38f64];
                        let _: () = msg_send![b,addGestureRecognizer:&*hold];
                    }
                    self.buttons.push(action)
                }
                Item::Input(_, text, _) if matches!(self.page, Page::SupportCompose | Page::SupportTicket(_) | Page::Transfer) && f[3] >= 80. => {
                    let v = add(parent, msg_send![class!(UITextView), new], f);
                    let _: () = msg_send![v,setBackgroundColor:color(0)];
                    let _: () = msg_send![v,setTextColor:color(0xffffffff)];
                    let _: () = msg_send![v,setTintColor:color(0xffffffff)];
                    let _: () = msg_send![v,setFont:rounded(16.,0.12)];
                    let _: () = msg_send![v,setText:&*ns(&text)];
                    let _: () = msg_send![v,setEditable:true];
                    let _: () = msg_send![v,setScrollEnabled:true];
                    self.inputs.push(v);
                }
                Item::Input(hint, text, secret) => {
                    let v = add(parent, msg_send![class!(UITextField), new], f);
                    let _: () = msg_send![v,setFont:rounded(16.,0.12)];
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
                        Page::Search => Some(Action::Find),
                        Page::Account if !self.account.is_empty() => Some(Action::SaveNickname),
                        Page::Smart => Some(Action::CreateRule),
                        Page::Lyrics(_) => Some(Action::SearchLyrics),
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
                    let _: () = msg_send![v,setMaximumTrackTintColor:color(0xffffff44)];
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
                Item::LiveLine => {
                    let v = label(
                        parent,
                        f,
                        if self.page == Page::Home { 17. } else { 19. },
                        0.3,
                        0xffffffdf,
                        1,
                    );
                    let _: () = msg_send![v,setNumberOfLines:2isize];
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
                    let tile = panel(parent, f, 18., 0xffffff11, 0xffffff24);
                    let local = [0., 0., f[2], f[3]];
                    symbol(tile, local, "person.fill", f[2] * 0.42, 0xffffff77);
                    let v = add(tile, msg_send![class!(UIImageView), new], local);
                    let _: () = msg_send![v,setContentMode:2isize];
                    self.art
                        .bind(v, &format!("portrait:{name}"), Some(f[1]), f[2]);
                }
                Item::Avatar => {
                    let tile = panel(parent, f, f[2] / 2., 0xffffff11, 0xffffff40);
                    let local = [0., 0., f[2], f[3]];
                    symbol(
                        tile,
                        local,
                        "person.crop.circle.fill",
                        f[2] * 0.89,
                        0xffffffbb,
                    );
                    if self.db.avatar.is_some() {
                        let file = self.dir.join("avatar.art");
                        let img: Obj = msg_send![class!(UIImage),imageWithContentsOfFile:&*ns(&file.to_string_lossy())];
                        let view = add(tile, msg_send![class!(UIImageView), new], local);
                        let _: () = msg_send![view,setImage:img];
                        let _: () = msg_send![view,setContentMode:2isize];
                    }
                }
                Item::Route => {
                    let v = add(parent, msg_send![class!(AVRoutePickerView), new], f);
                    let _: () = msg_send![v,setTintColor:color(0xffffffff)];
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
    unsafe fn progress_at(&mut self, mut pos: f64) {
        let duration = self.duration();
        let c = &mut self.controls;
        if !c.ring.is_null() {
            let _: () = msg_send![c.ring,setStrokeEnd:fraction(pos,duration)];
        }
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
        self.db.session.browse.shown =
            crate::browse::project(&self.db, &self.page, self.ids(), self.connected, now());
        ui::scene(
            &Model {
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
                signed_in: !self.account.is_empty(),
                email: &self.email,
                challenge: self.challenge.is_some(),
                busy: self.busy,
                connected: self.connected,
                notice: &self.notice,
                wave_loading: self.wave_loading,
                minutes: self.sleep_until.map(|t| {
                    t.saturating_duration_since(Instant::now())
                        .as_secs()
                        .div_ceil(60)
                }),
                downloading: &self.downloading,
            },
            w,
            h,
            top,
            bottom,
        )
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
        let tail = scene.content.split_off(i + 1);
        let y = scene.content[i].0[1];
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
        if editing && (changed || redraw) {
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
                scene.height =
                    (scene.height + dy).max(scene.viewport[3]) + (size.1 * 0.42).min(360.);
            }
            self.paint_results(scroll, scene, size);
        }
        changed
    }
    pub(super) unsafe fn draw(&mut self) {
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
        self.last_size = (w as i32, h as i32);
        let previous = self.visible.as_ref().map(|(p, _, _)| p.clone());
        let changed = self
            .visible
            .as_ref()
            .is_none_or(|(p, _, _)| *p != self.page);
        if let Some((page, index, view)) = self.visible.take().filter(|(p, _, _)| !p.is_player()) {
            let p: NSPoint = msg_send![view, contentOffset];
            if self.positions.len() > 150 {
                self.positions.clear()
            }
            self.positions.insert((page, index), p.y.max(0.));
        }
        let mut scene = self.scene_at((w, h, top, bottom));
        let track = self.db.queue.current().map(str::to_string);
        let new_track = !changed && self.controls.track != track;
        self.pending_draw = false;
        self.controls = Controls {
            track,
            ..Default::default()
        };
        self.art.reset();
        self.buttons.clear();
        self.inputs.clear();
        let container: Owned = msg_send![class!(UIView), new];
        let parent = Retained::as_ptr(&container) as Obj;
        let _: () = msg_send![parent,setFrame:bounds];
        let frame=ui::overlay_frame(&self.page,w,h,top,bottom);
        let mut content_parent=parent;
        let mut veil:Obj=null_mut();
        let entering_overlay=frame.is_some() && previous.as_ref().is_none_or(|p|!p.overlay());
        if let Some(frame)=frame{
            // Keep the real previous UIKit hierarchy mounted underneath the
            // modal. Its scroll position and displayed artwork do not move.
            // Never use a snapshot or apply a transition to the root view.
            if self.overlay_backdrop.is_none() && previous.as_ref().is_some_and(|p|!p.overlay()){
                self.overlay_backdrop=self.scroll.take();
            }
            if let Some(base)=&self.overlay_backdrop{
                let _:()=msg_send![&**base,setHidden:false];
                let _:()=msg_send![&**base,setUserInteractionEnabled:false];
            }else{
                self.backdrop(parent,[0.,0.,w,h],scene.ambient,scene.background.as_deref());
            }
            veil=add(parent,msg_send![class!(UIButton),new],[0.,0.,w,h]);
            let _:()=msg_send![veil,setBackgroundColor:color(if self.page==Page::Services{0x00000088}else{0x00000026})];
            let i=self.buttons.len();
            self.buttons.push(if self.page.settings(){Action::CloseSettings}else{Action::Back});
            let _:()=msg_send![veil,setTag:i as isize];
            let _:()=msg_send![veil,setAccessibilityLabel:&*ns("Закрыть окно")];
            let _:()=msg_send![veil,addTarget:self.delegate,action:sel!(tap:),forControlEvents:64usize];
            let card=add(parent,msg_send![class!(UIView),new],frame);
            // Bounds use scene coordinates, keeping existing layout geometry
            // while clipping all modal content to the same rounded rectangle.
            let _:()=msg_send![card,setBounds:rect(frame)];
            let _:()=msg_send![card,setOverrideUserInterfaceStyle:2isize];
            style(card,32.,0,if self.page==Page::Services{0xffffff18}else{0xffffff42});
            // UIBlurEffectStyleDark = 2. The previous value 14 explicitly
            // requested a LIGHT system material even in a dark application.
            let effect:Obj=msg_send![class!(UIBlurEffect),effectWithStyle:2isize];
            let raw:Obj=msg_send![class!(UIVisualEffectView),alloc];
            let blur:Owned=Retained::from_raw(msg_send![raw,initWithEffect:effect]).unwrap();
            let bv=add(card,blur,frame);
            let _:()=msg_send![bv,setOverrideUserInterfaceStyle:2isize];
            let _:()=msg_send![bv,setUserInteractionEnabled:false];
            // Tint above the blur rather than behind it; keeps text contrast
            // independent of the system appearance or bright album artwork.
            panel(card,frame,0.,0x14141855,0);
            content_parent=card;
        }else{
            if let Some(base)=&self.overlay_backdrop{
                let _:()=msg_send![&**base,setHidden:true];
            }
            self.backdrop(parent,[0.,0.,w,h],scene.ambient,scene.background.as_deref());
        }
        let s = if self.page.is_player() {
            add(content_parent, msg_send![class!(UIView), new], scene.viewport)
        } else {
            let s = add(content_parent, msg_send![class!(UIScrollView), new], scene.viewport);
            let _: () = msg_send![s,setContentInsetAdjustmentBehavior:2isize];
            let _: () = msg_send![s,setKeyboardDismissMode:1isize];
            let _: () = msg_send![s,setShowsVerticalScrollIndicator:false];
            let _: () = msg_send![s,setContentSize:NSSize::new(scene.viewport[2],scene.height)];
            let key = (self.page.clone(), self.offset);
            if let Some(&offset) = self.positions.get(&key) {
                let y = offset.min((scene.height - scene.viewport[3]).max(0.));
                let _: () = msg_send![s,setContentOffset:NSPoint::new(0.,y)];
            }
            s
        };
        self.visible = Some((self.page.clone(), self.offset, s));
        self.paint(content_parent, std::mem::take(&mut scene.fixed), false);
        if self.page == Page::Search
            || self.page.collection() && self.db.session.browse.query.is_some()
        {
            self.paint_results(s, scene, (w, h, top, bottom))
        } else {
            self.paint(s, scene.content, true);
        }
        if self.page == Page::Home {
            let _: () = msg_send![s,setScrollEnabled:false];
            gesture(s, self.delegate, 4)
        } else if self.page == Page::Full {
            gesture(s, self.delegate, 4);
            gesture(s, self.delegate, 8);
        } else if matches!(self.page, Page::Stories(_)) {
            gesture(s, self.delegate, 2);
            gesture(s, self.delegate, 16);
        } else if !self.stack.is_empty() {
            gesture(parent, self.delegate, 1)
        }
        if changed && frame.is_none() && previous.as_ref().is_none_or(|p|!p.overlay()) {
            self.transition(previous.as_ref());
        }
        let _: () = msg_send![&*self.root,addSubview:parent];
        if let Some(old) = self.scroll.replace(container) {
            let _: () = msg_send![&*old, removeFromSuperview];
        }
        if frame.is_none() && !self.stack.iter().any(|(page,_)|page.overlay()){
            if let Some(base)=self.overlay_backdrop.take(){let _:()=msg_send![&*base,removeFromSuperview];}
        }
        if entering_overlay{
            // Only the card and scrim animate; the library stays stationary.
            animation(layer(veil),"opacity",0.,1.,0.22,false);
            if self.page==Page::Services{
                animation(layer(content_parent),"transform.translation.y",h-frame.unwrap()[1],0.,0.32,false);
            }else{
                animation(layer(content_parent),"transform.scale",0.96,1.,0.24,false);
                animation(layer(content_parent),"opacity",0.,1.,0.20,false);
            }
        }
        if new_track {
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
        self.update_edge_glow();
        self.now_playing();
    }
}

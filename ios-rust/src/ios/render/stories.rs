use super::*;
use crate::identity::{Calendar, Card};
#[link(name = "UIKit", kind = "framework")]
extern "C" {
    fn UIGraphicsBeginImageContextWithOptions(size: NSSize, opaque: Bool, scale: f64);
    fn UIGraphicsGetCurrentContext() -> Obj;
    fn UIGraphicsGetImageFromCurrentImageContext() -> Obj;
    fn UIGraphicsEndImageContext();
}
pub(crate) unsafe fn calendar() -> Calendar {
    let cal: Obj = msg_send![class!(NSCalendar), currentCalendar];
    let now: Obj = msg_send![class!(NSDate), date];
    let today: Obj = msg_send![cal,startOfDayForDate:now];
    let weekday: isize = msg_send![cal,component:512usize,fromDate:today];
    let date = |unit: usize, n: isize| {
        let d: Obj = msg_send![cal,dateByAddingUnit:unit,value:n,toDate:today,options:0usize];
        if d.is_null() {
            return 0;
        }
        let ts: f64 = msg_send![d, timeIntervalSince1970];
        ts as u64
    };
    Calendar {
        now: super::now(),
        month: date(8, -1),
        year: date(4, -1),
        days: std::array::from_fn(|i| date(16, i as isize - 6)),
        first_weekday: (weekday - 1).rem_euclid(7) as usize,
        thirty: date(16, -29),
        annual: date(16, -364),
    }
}
pub(super) unsafe fn card_view(frame: Frame, card: &Card, export: bool) -> Owned {
    let raw: Obj = msg_send![class!(UIView), alloc];
    let view: Owned = Retained::from_raw(msg_send![raw,initWithFrame:rect(frame)]).unwrap();
    let v = Retained::as_ptr(&view) as Obj;
    let [_, _, w, h] = frame;
    style(v, if export { 0. } else { 26. }, 0x0b0712ff, 0);
    let g: Obj = msg_send![class!(CAGradientLayer), layer];
    let _: () = msg_send![g,setFrame:rect([0.,0.,w,h])];
    let colors: Obj = msg_send![class!(NSMutableArray), array];
    for c in [card.tint, (card.tint & 0xffffff00) | 85, 0x0b0712ff] {
        let _: () = msg_send![colors,addObject:cg(c)];
    }
    let _: () = msg_send![g,setColors:colors];
    let _: () = msg_send![g,setStartPoint:NSPoint::new(0.1,0.)];
    let _: () = msg_send![g,setEndPoint:NSPoint::new(0.83,1.)];
    let _: () = msg_send![layer(v),addSublayer:g];
    let scale = (w / 340.).min(h / 410.).clamp(0.65, 1.3);
    let text = |y: f64, height: f64, title: &str, size: f64, weight: f64, c: u32, lines: isize| {
        let l = label(
            v,
            [14., y * h, w - 28., height * h],
            size * scale,
            weight,
            c,
            1,
        );
        let _: () = msg_send![l,setNumberOfLines:lines];
        let _: () = msg_send![l,setMinimumScaleFactor:0.54f64];
        let _: () = msg_send![l,setText:&*ns(title)];
    };
    text(
        0.03,
        0.1,
        "N I G H T W E L L    M U S I C",
        12.,
        0.35,
        0xffffffcc,
        1,
    );
    symbol(
        v,
        [0., h * 0.17, w, h * 0.22],
        card.icon,
        58. * scale,
        0xffffffff,
    );
    text(0.405, 0.09, card.title, 19., 0.26, 0xffffffcf, 1);
    text(0.49, 0.29, &card.value, 36., 0.45, 0xffffffff, 3);
    text(
        0.84,
        0.1,
        &format!("Music Identity   ·   {}", card.period),
        14.,
        0.24,
        0xffffffc0,
        1,
    );
    view
}
impl App {
    pub(crate) unsafe fn export_cards(&mut self) {
        if self.page != Page::StoryPicker {
            return;
        }
        let selected = self.db.session.identity.selected;
        if selected == 0 {
            return;
        }
        let items: Obj = msg_send![class!(NSMutableArray), array];
        for (i, card) in self.db.stories().iter().enumerate() {
            if selected & (1 << i) == 0 {
                continue;
            }
            let view = card_view([0., 0., 360., 640.], card, true);
            let _: () = msg_send![&*view, layoutIfNeeded];
            UIGraphicsBeginImageContextWithOptions(NSSize::new(360., 640.), Bool::YES, 3.);
            let ctx = UIGraphicsGetCurrentContext();
            let image = if ctx.is_null() {
                null_mut()
            } else {
                let _: () = msg_send![layer(Retained::as_ptr(&view) as Obj),renderInContext:ctx];
                UIGraphicsGetImageFromCurrentImageContext()
            };
            if !image.is_null() {
                let _: () = msg_send![items,addObject:image];
            }
            UIGraphicsEndImageContext();
            if image.is_null() {
                self.notice = "Не удалось создать карточку".into();
                return;
            }
        }
        self.share_items(items)
    }
}

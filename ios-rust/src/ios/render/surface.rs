use super::*;

pub(super) unsafe fn gradient(parent: Obj, f: Frame, palette: &[u32], diagonal: bool) {
    let l: Obj = msg_send![class!(CAGradientLayer), layer];
    let _: () = msg_send![l,setFrame:rect(f)];
    let colors: Obj = msg_send![class!(NSMutableArray), array];
    for &c in palette {
        let _: () = msg_send![colors,addObject:cg(c)];
    }
    let _: () = msg_send![l,setColors:colors];
    let _: () = msg_send![l,setStartPoint:NSPoint::new(0.,0.)];
    let _: () = msg_send![l,setEndPoint:NSPoint::new(if diagonal{1.}else{0.},1.)];
    let _: () = msg_send![layer(parent),addSublayer:l];
}
// Short rim reflections stay inside the capsule as its width changes.
pub(super) unsafe fn search_glass(view: Obj, w: f64, h: f64) {
    for (x, y, alpha) in [(0.47, 0., 0xffffffae), (0.41, h - 2., 0xffffff78)] {
        let l: Obj = msg_send![class!(CAGradientLayer), layer];
        let _: () = msg_send![l,setFrame:rect([w*(x-0.14),y,w*0.28,2.])];
        let colors: Obj = msg_send![class!(NSMutableArray), array];
        for c in [0xffffff00, alpha, 0xffffff00] {
            let _: () = msg_send![colors,addObject:cg(c)];
        }
        let _: () = msg_send![l,setColors:colors];
        let _: () = msg_send![l,setStartPoint:NSPoint::new(0.,0.5)];
        let _: () = msg_send![l,setEndPoint:NSPoint::new(1.,0.5)];
        let _: () = msg_send![layer(view),addSublayer:l];
        glow(
            view,
            [w * (x - 0.16), y - 9., w * 0.32, 20.],
            0xffffff26,
            0.,
        );
    }
}

pub(super) unsafe fn theme_art(parent: Obj, f: Frame, t: Theme, selected: bool) {
    let host = panel(parent, f, 17., 0, if selected { 0xffffffff } else { 0 });
    let (_, _, w, h) = (f[0], f[1], f[2], f[3]);
    let palette = match t {
        Theme::Standard => [0x262626ff, 0x080808ff, 0x000000ff],
        Theme::Vice => [0x25052fff, 0x8c1a6fff, 0x222648ff],
        Theme::Winter => [0x142920ff, 0x030b0cff, 0x211c14ff],
        Theme::Terminal => [0x080608ff, 0x000000ff, 0x0e0803ff],
    };
    gradient(host, [0., 0., w, h], &palette, true);
    if t == Theme::Vice {
        glow(
            host,
            [-w * 0.5, h * 0.15, w * 1.35, h * 1.5],
            0x3849d7bb,
            0.,
        )
    }
    if t == Theme::Winter {
        for i in 0..15 {
            panel(
                host,
                [
                    (i * 47 % 97) as f64 * w / 97.,
                    (i * 41 % 89) as f64 * h / 89.,
                    1.4,
                    1.4,
                ],
                0.7,
                0xffffff55,
                0,
            );
        }
    }
    if t == Theme::Terminal {
        for (i, line) in [
            "001  import Nightwell",
            "002  let stream = 1",
            "003  await catalog",
            "004  if signal.ready",
            "005  func decode",
            "006  return audio",
            "007  guard clock",
        ]
        .iter()
        .enumerate()
        {
            let v = label(host, [9., i as f64 * 18., w, 18.], 11., 0., 0xffb03a22, 0);
            let _: () = msg_send![v,setText:&*ns(line)];
        }
    }
    let v = label(host, [12., 11., 48., 36.], 26., 0.62, 0xffffffff, 0);
    let _: () = msg_send![v,setText:&*ns(if t==Theme::Terminal{">_"}else{"N"})];
    symbol(
        host,
        [w - 38., 11., 29., 36.],
        "waveform",
        17.,
        if t == Theme::Vice {
            0x49d5ffff
        } else {
            0xffffffc0
        },
    );
    let tag = match t {
        Theme::Standard => "N I G H T W E L L",
        Theme::Vice => "V I C E  N I G H T S",
        Theme::Winter => "W I N T E R  E D I T I O N",
        Theme::Terminal => "S Y S  / /  O N L I N E",
    };
    let v = label(host, [12., h - 40., w - 22., 20.], 10., 0.62, 0xffffffff, 0);
    let _: () = msg_send![v,setMinimumScaleFactor:0.65f64];
    let _: () = msg_send![v,setText:&*ns(tag)];
    panel(
        host,
        [12., h - 15., 44., 3.],
        1.5,
        if t == Theme::Terminal {
            0xffb145ff
        } else {
            t.accent()
        },
        0,
    );
}
impl App {
    // Keep an inert snapshot underneath the glass. Repainting the library here
    // would register a second set of controls and replace the active carousel.
    pub(super) unsafe fn sheet(
        &mut self,
        parent: Obj,
        frame: Frame,
        previous: Option<&Page>,
        bounds: NSRect,
    ) -> Obj {
        let settings = self.page.settings() || self.page.support_panel();
        let profile = self.page.tall_sheet();
        let entering = previous.is_some_and(|p| {
            if *p == Page::Services
                && (self.page.support_panel() || self.page == Page::TransferList)
            {
                // Use the library snapshot below Services, never the transient menu itself.
                return true;
            }
            if profile {
                return *p != self.page && !matches!(p, Page::Stories(_) | Page::RevokeWidgets);
            }
            !p.settings()
                && !p.support_panel()
                && !matches!(
                    p,
                    Page::Services | Page::Subscription | Page::Features | Page::Equalizer
                )
        });
        if (entering && previous != Some(&Page::Services)) || self.underlay.is_none() {
            self.underlay = self
                .scroll
                .as_deref()
                .and_then(|v| msg_send![v,snapshotViewAfterScreenUpdates:false]);
        }
        if let Some(view) = self.underlay.as_deref() {
            let _: () = msg_send![view,setFrame:bounds];
            let _: () = msg_send![view,setUserInteractionEnabled:false];
            let _: () = msg_send![parent,addSubview:view];
        }
        let dim = add(
            parent,
            msg_send![class!(UIButton), new],
            [0., 0., bounds.size.width, bounds.size.height],
        );
        let _: () =
            msg_send![dim,setBackgroundColor:color(if settings{0x00000010}else{0x0000007a})];
        let _: () = msg_send![dim,setTag:self.buttons.len() as isize];
        let _: () = msg_send![dim,setAccessibilityLabel:&*ns("Закрыть")];
        let _: () =
            msg_send![dim,addTarget:self.delegate,action:sel!(tap:),forControlEvents:64usize];
        self.buttons.push(if self.page.support_panel() {
            Action::Help(crate::support::Command::Close)
        } else if settings {
            Action::CloseSettings
        } else {
            Action::Back
        });
        let host = add(parent, msg_send![class!(UIView), new], frame);
        style(
            host,
            if profile {
                30.
            } else if self.page.support_panel() {
                32.
            } else if settings {
                35.
            } else {
                42.
            },
            0,
            if settings { 0xffffff55 } else { 0 },
        );
        let local = [0., 0., frame[2], frame[3]];
        if profile {
            // Only the top edge of these full-width sheets is rounded.
            let _: () = msg_send![layer(host),setMaskedCorners:3usize];
            if matches!(self.page, Page::Identity | Page::TransferList) {
                gradient(host, local, &[0x202020ff, 0x101010ff, 0x000000ff], true);
                panel(
                    host,
                    [(frame[2] - 60.) / 2., 6., 60., 4.],
                    2.,
                    0xffffff55,
                    0,
                );
            } else {
                panel(host, local, 0., 0x0b0b0bff, 0);
            }
            // Keep the content scroll view independent of the dismiss gesture.
            let handle = add(
                host,
                msg_send![class!(UIView), new],
                [0., 0., frame[2], 70.],
            );
            gesture(handle, self.delegate, 8);
        } else {
            let pane = add(host, msg_send![class!(UIVisualEffectView), new], local);
            let blur: Obj = msg_send![class!(UIBlurEffect),effectWithStyle:17isize];
            let _: () = msg_send![pane,setEffect:blur];
            let _: () = msg_send![pane,setUserInteractionEnabled:false];
            if settings {
                panel(host, local, 0., 0x30303655, 0);
            } else {
                gradient(
                    host,
                    local,
                    &[0x303030ee, 0x070707f4, 0x000000fa, 0x141414fa],
                    true,
                );
                glow(
                    host,
                    [
                        -frame[2] * 0.60,
                        -frame[3] * 0.44,
                        frame[2] * 1.3,
                        frame[3] * 1.05,
                    ],
                    0xffffff12,
                    0.,
                );

                panel(
                    host,
                    [(frame[2] - 56.) / 2., 7., 56., 4.],
                    2.,
                    0xffffff60,
                    0,
                );
                gesture(host, self.delegate, 8);
            }
        }
        if entering && !UIAccessibilityIsReduceMotionEnabled().as_bool() {
            animation(
                layer(host),
                if settings {
                    "transform.scale"
                } else {
                    "transform.translation.y"
                },
                if settings { 0.94 } else { frame[3] },
                if settings { 1. } else { 0. },
                0.25,
                false,
            )
        }
        host
    }
}

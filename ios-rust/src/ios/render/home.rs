use super::*;
use ui::{HomeFilter, HomeRelease};

#[derive(Default)]
pub(super) struct Feed {
    filters: Obj,
    clip: Obj,
    content: Obj,
    height: f64,
    cards: Vec<CardRow>,
    start: f64,
    snap: Option<f64>,
    pub(super) pending: Vec<(Frame, ui::HomeShelf)>,
    pub(super) rows: Vec<(ui::HomeSection, Obj)>,
}

struct CardRow {
    frame: Frame,
    featured: bool,
    stride: f64,
    cards: Vec<Option<ui::HomeCard>>,
}
impl Feed {
    pub(super) unsafe fn moving(&self) -> bool {
        self.rows.iter().any(|&(_, v)| {
            let dragging: bool = msg_send![v, isDragging];
            let coasting: bool = msg_send![v, isDecelerating];
            dragging || coasting
        })
    }
}

impl App {
    unsafe fn is_home_scroll(&self, scroll: Obj) -> bool {
        self.page == Page::Home
            && self
                .visible
                .as_ref()
                .is_some_and(|(p, _, s)| *p == Page::Home && *s == scroll)
    }
    pub(super) unsafe fn paint_home(&mut self, scroll: Obj, scene: ui::Scene) {
        let [_, _, w, h] = scene.viewport;
        let (fixed, feed): (Nodes, Nodes) = scene
            .content
            .into_iter()
            .partition(|(f, item)| f[1] < h || matches!(item, Item::HomeFilters(_)));
        // Fade only the scrolling cards. The filter text sits directly over
        // the animated album colors, with no rectangular blur behind it.
        let clip = add(scroll, msg_send![class!(UIView), new], [0., h, w, h]);
        let mask: Owned = msg_send![class!(UIView), new];
        let _: () = msg_send![&*mask,setFrame:rect([0.,0.,w,h])];
        let v = Retained::as_ptr(&mask) as Obj;
        surface::gradient(v, [0., 36., w, 24.], &[0, 0xffffff55, 0xffffffff], false);
        panel(v, [0., 60., w, h - 60.], 0., 0xffffffff, 0);
        let _: () = msg_send![clip,setMaskView:&*mask];
        let content = add(
            clip,
            msg_send![class!(UIView), new],
            [0., -h, w, scene.height],
        );
        self.controls.home.clip = clip;
        self.controls.home.content = content;
        self.controls.home.height = scene.height;
        self.paint(content, feed, true);
        self.paint(scroll, fixed, true);
    }
    pub(super) unsafe fn home_filters(&mut self, parent: Obj, f: Frame, filter: HomeFilter) {
        let bar = add(parent, msg_send![class!(UIView), new], f);
        self.controls.home.filters = bar;
        let mut x = 18.;
        for (choice, title, width) in [
            (HomeFilter::All, "Всё", 62.),
            (HomeFilter::Playlists, "Плейлисты", 112.),
            (HomeFilter::Tracks, "Треки", 80.),
        ] {
            let w = width * ((f[2] - 52.) / 254.).min(1.);
            let active = choice == filter;
            let frame = [x, 12., w, 32.];
            panel(
                bar,
                frame,
                16.,
                if active { 0xffffff22 } else { 0 },
                if active { 0xffffff14 } else { 0 },
            );
            let l = label(
                bar,
                frame,
                14.,
                if active { 0.28 } else { 0.14 },
                if active { 0xfffffff0 } else { 0xffffffa8 },
                1,
            );
            let _: () = msg_send![l,setText:&*ns(title)];
            self.paint(
                bar,
                vec![(
                    [x, 6., w, 46.],
                    Item::Tap(Action::HomeFilterChoice(choice), title.into()),
                )],
                true,
            );
            x += w + 8.;
        }
    }

    pub(super) unsafe fn home_scroll(&mut self, scroll: Obj) {
        let bar = self.controls.home.filters;
        if bar.is_null() {
            return;
        }
        let b: NSRect = msg_send![scroll, bounds];
        let h = b.size.height;
        let y = b.origin.y;
        let top = y.max(h);
        let feed = &self.controls.home;
        let _: () = msg_send![bar,setFrame:rect([0.,top,b.size.width,58.])];
        let _: () = msg_send![feed.clip,setFrame:rect([0.,top,b.size.width,h])];
        let _: () = msg_send![feed.content,setFrame:rect([0.,-top,b.size.width,feed.height])];
        if y <= 0. {
            return;
        }
        let mut mounted = false;
        while let Some(i) = self
            .controls
            .home
            .pending
            .iter()
            .position(|(f, _)| f[1] < y + h + 64. && f[1] + f[3] > y - 64.)
        {
            let (f, row) = self.controls.home.pending.remove(i);
            self.home_shelf(self.controls.home.content, f, row);
            mounted = true;
        }
        if mounted {
            self.load_art();
        }
    }

    unsafe fn home_shelf(&mut self, parent: Obj, f: Frame, row: ui::HomeShelf) {
        let featured = row.featured();
        let s = add(parent, msg_send![class!(UIScrollView), new], f);
        let _: () = msg_send![s,setShowsHorizontalScrollIndicator:false];
        let _: () = msg_send![s,setContentInsetAdjustmentBehavior:2isize];
        let _: () = msg_send![s,setScrollsToTop:false];
        let _: () = msg_send![s,setDirectionalLockEnabled:true];
        let side = if featured { 96. } else { f[3] - 52. };
        let stride = side + 14.;
        let width = if featured {
            f[2]
        } else {
            26. + stride * row.cards.len() as f64
        };
        let _: () = msg_send![s,setContentSize:NSSize::new(width,f[3])];
        if let Some(x) = self.db.session.home_offsets.get(&row.section) {
            let _: () =
                msg_send![s,setContentOffset:NSPoint::new(x.clamp(0.,(width-f[2]).max(0.)),0.)];
        }
        self.controls.home.rows.push((row.section, s));
        self.controls.home.cards.push(CardRow {
            frame: f,
            featured,
            stride,
            cards: row.cards.into_iter().map(Some).collect(),
        });
        let _: () = msg_send![s,setDelegate:self.delegate];
        self.mount_home_cards(s);
    }

    // Only create buttons, image slots and labels around the visible columns.
    pub(super) unsafe fn mount_home_cards(&mut self, s: Obj) -> bool {
        let Some(row) = self.controls.home.rows.iter().position(|&(_, v)| v == s) else {
            return false;
        };
        let b: NSRect = msg_send![s, bounds];
        let CardRow {
            frame: f,
            featured,
            stride,
            ..
        } = self.controls.home.cards[row];
        let side = stride - 14.;
        let first = (b.origin.x / stride).floor().max(0.) as usize;
        let end = first + (b.size.width / stride).ceil() as usize + 2;
        let mut mounted = false;
        for i in first.saturating_sub(1)..end.min(self.controls.home.cards[row].cards.len()) {
            let Some(card) = self.controls.home.cards[row].cards[i].take() else {
                continue;
            };
            mounted = true;
            let x = 20. + stride * i as f64;
            let card_frame = if featured {
                [x, 0., f[2] - 40., f[3]]
            } else {
                [x, 0., side, f[3]]
            };
            let art_frame = if featured {
                let w = card_frame[2];
                let bg = panel(s, card_frame, 26., 0, 0xffffff25);
                surface::gradient(bg, [0., 0., w, f[3]], &[0x33303cde, 0x1e1e27df], true);
                glow(
                    bg,
                    [-80., -100., 320., 320.],
                    self.db.theme.accent() & 0xffffff55,
                    0.,
                );
                symbol(
                    bg,
                    [w - 40., 0., 30., f[3]],
                    "chevron.right",
                    15.,
                    0xffffffbb,
                );
                [x + 14., 14., side, side]
            } else {
                [x, 0., side, side]
            };
            let cover = panel(s, art_frame, 20., 0, 0xffffff20);
            let local = [0., 0., side, side];
            let colors = match &card.action {
                Action::Go(Page::Likes) => [0x5833baff, 0xb583eaff, 0xf5c4e6ff],
                _ => [
                    [0x552c69ff, 0x353363ff, 0x16223cff],
                    [0x335064ff, 0x24465eff, 0x191535ff],
                    [0x96475aff, 0x673058ff, 0x321f39ff],
                ][i % 3],
            };
            surface::gradient(cover, local, &colors, true);
            if matches!(card.action, Action::Go(Page::Likes)) {
                symbol(cover, local, "heart.fill", side * 0.38, 0xffffffff);
            } else {
                symbol(cover, local, "music.note.list", side * 0.32, 0xffffffab);
                if let Some(id) = &card.cover {
                    let v = add(cover, msg_send![class!(UIImageView), new], local);
                    let _: () = msg_send![v,setContentMode:2isize];
                    self.art.bind_shelf(v, id, f[1], s, x + side / 2.);
                }
                if matches!(card.action, Action::Go(_)) {
                    surface::gradient(
                        cover,
                        [0., side * 0.52, side, side * 0.48],
                        &[0, 0x07070ac9],
                        false,
                    );
                    let mix = matches!(card.action, Action::Go(Page::Mix(_)));
                    symbol(
                        cover,
                        [10., side - 36., 26., 26.],
                        if mix { "waveform" } else { "music.note.list" },
                        18.,
                        0xffffffff,
                    );
                } else if card.cover.as_deref() == self.db.queue.current() {
                    let badge = panel(
                        cover,
                        [10., side - 42., 32., 32.],
                        16.,
                        0x121217c0,
                        0xffffff33,
                    );
                    symbol(badge, [0., 0., 32., 32.], "waveform", 16., 0xffffffff);
                }
            }
            let (left, top, w) = if featured {
                (x + 124., 38., card_frame[2] - 161.)
            } else {
                (x, side + 7., side)
            };
            let title = label(
                s,
                [left, top, w, 21.],
                if featured { 17. } else { 15. },
                0.34,
                0xffffffff,
                0,
            );
            let sub = label(s, [left, top + 23., w, 19.], 13., 0.06, 0xffffff9e, 0);
            let _: () = msg_send![title,setText:&*ns(&card.title)];
            let _: () = msg_send![sub,setText:&*ns(&card.subtitle)];
            self.paint(
                s,
                vec![(
                    card_frame,
                    Item::Tap(card.action, format!("{}, {}", card.title, card.subtitle)),
                )],
                true,
            );
        }
        mounted
    }
}

pub(crate) extern "C" fn begin_drag(_: &AnyObject, _: Sel, s: Obj) {
    with_app(|a| unsafe {
        if a.is_home_scroll(s) {
            let b: NSRect = msg_send![s, bounds];
            a.controls.home.start = b.origin.y.max(0.);
            a.controls.home.snap = None;
        }
    })
}

pub(crate) extern "C" fn end_drag(
    _: &AnyObject,
    _: Sel,
    s: Obj,
    velocity: NSPoint,
    target: *mut NSPoint,
) {
    with_app(|a| unsafe {
        if !a.is_home_scroll(s) || target.is_null() {
            return;
        }
        let b: NSRect = msg_send![s, bounds];
        let dest = ui::home_release(
            b.size.height,
            a.controls.home.start,
            b.origin.y,
            velocity.y,
            (*target).y,
        );
        match dest {
            HomeRelease::Settings => {
                (*target).y = 0.;
                // Let UIKit finish releasing the pan before swapping the view.
                let main: Obj = msg_send![class!(NSOperationQueue), mainQueue];
                let open = block2::RcBlock::new(move || {
                    with_app(|app| {
                        if app.is_home_scroll(s) {
                            app.act(Action::Go(Page::Wave));
                            app.draw();
                        }
                    })
                });
                let _: () = msg_send![main,addOperationWithBlock:&*open];
            }
            HomeRelease::Snap(y) => {
                (*target).y = y;
                a.controls.home.snap = Some(y);
            }
            HomeRelease::Free => {}
        }
    })
}

pub(super) unsafe fn finish_drag(a: &mut App, s: Obj) {
    if a.is_home_scroll(s) {
        if let Some(y) = a.controls.home.snap.take() {
            let p: NSPoint = msg_send![s, contentOffset];
            if (p.y - y).abs() > 0.5 {
                let _: () = msg_send![s,setContentOffset:NSPoint::new(0.,y),animated:!UIAccessibilityIsReduceMotionEnabled().as_bool()];
            }
        }
    }
}

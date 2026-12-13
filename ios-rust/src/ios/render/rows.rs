use super::*;
use std::ops::Range;
pub(super) struct Window {
    layout: ui::Rows,
    frame: Frame,
    indices: Range<usize>,
    mounted: Option<(Owned, usize, usize, usize)>,
}
impl Window {
    pub(super) fn new(frame: Frame, layout: ui::Rows) -> Self {
        Self {
            layout,
            frame,
            indices: 0..0,
            mounted: None,
        }
    }
}
pub(crate) extern "C" fn scrolled(_: &AnyObject, _: Sel, scroll: Obj) {
    with_app(|a| unsafe {
        if a.visible
            .as_ref()
            .is_some_and(|(p, _, v)| *v == scroll && *p == a.page)
            && a.mount_rows()
        {
            a.load_art()
        }
    })
}
impl App {
    pub(crate) unsafe fn mount_rows(&mut self) -> bool {
        let Some((_, _, scroll)) = self.visible else {
            return false;
        };
        let Some(window) = self.controls.rows.as_ref() else {
            return false;
        };
        let bounds: NSRect = msg_send![scroll, bounds];
        let f = window.frame;
        let indices = window
            .layout
            .window(bounds.origin.y - f[1], bounds.size.height);
        if window.indices == indices {
            return false;
        }
        let mut window = self.controls.rows.take().unwrap();
        if let Some((old, buttons, art, symbols)) = window.mounted.take() {
            self.buttons.truncate(buttons);
            self.art.truncate(art);
            self.controls.symbols.truncate(symbols);
            let _: () = msg_send![&*old, removeFromSuperview];
        }
        // Keep the content coordinates of each row for artwork visibility tests.
        let nodes = window.layout.paint(&self.scene_model(), f, indices.clone());
        let parent = self
            .controls
            .results
            .as_ref()
            .map_or(scroll, |r| Retained::as_ptr(&r.body) as Obj);
        let view: Owned = msg_send![class!(UIView), new];
        let _: () = msg_send![&*view,setFrame:rect(f)];
        let _: () = msg_send![&*view,setBounds:rect(f)];
        let _: () = msg_send![parent,addSubview:&*view];
        let ptr = Retained::as_ptr(&view) as Obj;
        window.mounted = Some((
            view,
            self.buttons.len(),
            self.art.len(),
            self.controls.symbols.len(),
        ));
        window.indices = indices;
        self.paint(ptr, nodes, true);
        self.controls.rows = Some(window);
        true
    }
}

use super::*;
use std::ops::Range;
#[derive(Default)]
pub(super) struct Windows {
    sections: Vec<Section>,
    // All sections share one artwork slot array, in mounting order.
    mounted: Vec<Block>,
}
struct Section {
    layout: ui::Rows,
    frame: Frame,
    positions: Option<Vec<usize>>,
    indices: Range<usize>,
}
struct Block {
    section: usize,
    first: usize,
    view: Owned,
    actions: Vec<Action>,
    artwork: Range<usize>,
}
impl Windows {
    pub(super) fn add(&mut self, frame: Frame, layout: ui::Rows, positions: Option<Vec<usize>>) {
        self.sections.push(Section {
            layout,
            frame,
            positions,
            indices: 0..0,
        });
    }
}
pub(crate) extern "C" fn scrolled(_: &AnyObject, _: Sel, scroll: Obj) {
    with_app(|a| unsafe {
        if a.controls.carousel.view == scroll {
            a.controls.carousel.sync_mini();
            return;
        }
        if a.page == Page::Home && a.mount_home_cards(scroll) {
            a.load_art();
            return;
        }
        if a.visible
            .as_ref()
            .is_some_and(|(p, _, v)| *v == scroll && *p == a.page)
        {
            a.home_scroll(scroll);
            a.update_scroll_title(scroll, true);
            if a.mount_rows() {
                a.load_art()
            }
        }
    })
}
impl App {
    pub(super) unsafe fn update_scroll_title(&self, scroll: Obj, scrolled: bool) {
        let v = self.controls.scroll_title;
        if v.is_null() {
            return;
        }
        let offset: NSPoint = msg_send![scroll, contentOffset];
        let alpha: f64 = msg_send![v, alpha];
        let show =
            self.page
                .scroll_title_visible(offset.y, self.controls.artist_title_bottom, alpha > 0.);
        let target = if show { 1. } else { 0. };
        if alpha != target {
            let _: () = msg_send![v,setAlpha:target];
            if !scrolled || (matches!(self.page, Page::Artist(_)) && !show) {
                // Restore a scrolled header immediately when the sheet closes.
                // Hide an artist title as soon as the large name reappears.
                let _: () = msg_send![layer(v),removeAnimationForKey:&*ns("opacity")];
            } else {
                animation(layer(v), "opacity", alpha, target, 0.18, false);
            }
        }
    }

    // Each mounted block owns its button tags after the page-level tags.
    // Looking up the parent keeps actions stable when a neighbour is recycled.
    pub(crate) unsafe fn button_action(&self, sender: Obj) -> Option<Action> {
        let tag: isize = msg_send![sender, tag];
        let index = usize::try_from(tag).ok()?;
        if let Some(action) = self.buttons.get(index) {
            return Some(action.clone());
        }
        let parent: Obj = msg_send![sender, superview];
        let block = self
            .controls
            .rows
            .mounted
            .iter()
            .find(|b| std::ptr::eq(Retained::as_ptr(&b.view), parent))?;
        block.actions.get(index - self.buttons.len()).cloned()
    }
    pub(crate) unsafe fn mount_rows(&mut self) -> bool {
        let Some((_, _, scroll)) = self.visible else {
            return false;
        };
        if self.controls.rows.sections.is_empty() {
            return false;
        }
        let bounds: NSRect = msg_send![scroll, bounds];
        let mut changed = false;
        for section in &mut self.controls.rows.sections {
            let top = bounds.origin.y - section.frame[1];
            let h = bounds.size.height;
            let indices = if top >= section.frame[3] || top + h <= 0. {
                0..0
            } else {
                section.layout.window(top, h)
            };
            changed |= indices != section.indices;
            section.indices = indices;
        }
        if !changed {
            return false;
        }
        let mut window = std::mem::take(&mut self.controls.rows);
        // Blocks are stored in mounting order, just like their artwork slots.
        // Leave the common part of the window (including loaded images) intact.
        let mut removed = 0;
        window.mounted.retain_mut(|block| {
            block.artwork = block.artwork.start - removed..block.artwork.end - removed;
            if window.sections[block.section]
                .indices
                .contains(&block.first)
            {
                return true;
            }
            removed += block.artwork.len();
            self.art.remove_slots(block.artwork.clone());
            let _: () = msg_send![&*block.view, removeFromSuperview];
            false
        });
        let parent = self
            .controls
            .results
            .as_ref()
            .map_or(scroll, |r| Retained::as_ptr(&r.body) as Obj);
        for (section, group) in window.sections.iter().enumerate() {
            let f = group.frame;
            for block in group.layout.blocks(group.indices.clone()) {
                if window
                    .mounted
                    .iter()
                    .any(|b| b.section == section && b.first == block.start)
                {
                    continue;
                }
                let frame = group.layout.block_frame(f, &block);
                let first = block.start;
                let nodes = group.layout.paint_mapped(
                    &self.scene_model(),
                    f,
                    block,
                    group.positions.as_deref(),
                );
                let view: Owned = msg_send![class!(UIView), new];
                // Use content coordinates for artwork visibility and hit testing.
                let _: () = msg_send![&*view,setFrame:rect(frame)];
                let _: () = msg_send![&*view,setBounds:rect(frame)];
                let _: () = msg_send![parent,addSubview:&*view];
                let buttons = self.buttons.len();
                let art = self.art.len();
                let symbols = self.controls.symbols.len();
                self.paint(Retained::as_ptr(&view) as Obj, nodes, true);
                // Row badges and ellipses do not participate in transport pulses.
                self.controls.symbols.truncate(symbols);
                window.mounted.push(Block {
                    section,
                    first,
                    view,
                    actions: self.buttons.split_off(buttons),
                    artwork: art..self.art.len(),
                });
            }
        }
        self.controls.rows = window;
        true
    }
}

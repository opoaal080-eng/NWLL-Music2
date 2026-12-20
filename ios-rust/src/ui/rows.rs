//! Give UIKit the real content height but instantiate only a sliding window.
//! Ranges are always in the original (filtered/sorted) track order.
use super::*;
use std::ops::Range;
pub(super) const COMPACT_STRIDE: f64 = 62.;
#[derive(Clone, Copy, Debug)]
pub struct Rows {
    pub first: usize,
    pub end: usize,
    pub stride: f64,
    pub columns: usize,
}
impl Rows {
    pub fn height(self) -> f64 {
        self.end.saturating_sub(self.first).div_ceil(self.columns) as f64 * self.stride
    }
    pub fn block_size(self) -> usize {
        if self.columns == 2 {
            4
        } else {
            3
        }
    }
    pub fn window(self, top: f64, height: f64) -> Range<usize> {
        let row = (top.max(0.) / self.stride).floor() as usize;
        let batch = self.block_size() / self.columns;
        let base = row / batch * batch;
        let count = (height.max(0.) / self.stride).ceil() as usize;
        let end = base + (count.div_ceil(batch) + 2) * batch;
        (self.first + base.saturating_sub(batch) * self.columns).min(self.end)
            ..(self.first + end * self.columns).min(self.end)
    }
    pub fn blocks(self, indices: Range<usize>) -> impl Iterator<Item = Range<usize>> {
        let end = indices.end;
        let step = self.block_size();
        indices
            .step_by(step)
            .map(move |start| start..(start + step).min(end))
    }
    pub fn block_frame(self, frame: Frame, indices: &Range<usize>) -> Frame {
        let y = frame[1] + ((indices.start - self.first) / self.columns) as f64 * self.stride;
        [
            frame[0],
            y,
            frame[2],
            indices.len().div_ceil(self.columns) as f64 * self.stride,
        ]
    }
    pub fn paint(self, model: &Model<'_>, frame: Frame, indices: Range<usize>) -> Nodes {
        self.paint_mapped(model, frame, indices, None)
    }
    pub fn paint_mapped(
        self,
        model: &Model<'_>,
        frame: Frame,
        indices: Range<usize>,
        positions: Option<&[usize]>,
    ) -> Nodes {
        let first = indices.start.max(self.first);
        let end = indices.end.min(self.end).min(model.ids.len());
        let y = frame[1] + ((first - self.first) / self.columns) as f64 * self.stride;
        let mut d = Draw {
            queue_focus: None,
            m: model,
            n: vec![],
            w: frame[2],
            h: frame[3],
            y,
        };
        if self.columns == 2 {
            d.cards(first, end)
        } else {
            for i in first..end {
                let index = positions.map_or(i, |map| map[i]);
                d.track(index, false)
            }
        }
        model.db.theme.apply(&mut d.n);
        d.n
    }
}
impl Draw<'_> {
    pub(super) fn outline(
        &mut self,
        frame: Frame,
        state: Option<TrackState>,
        label: String,
    ) -> String {
        if let Some(state) = state {
            self.node(frame, Item::TrackOutline(state));
            let status = match state {
                TrackState::Playing => "Сейчас играет",
                TrackState::Paused => "На паузе",
            };
            format!("{label}, {status}")
        } else {
            label
        }
    }
    pub(super) fn tracks(&mut self, first: usize, end: usize, cards: bool) {
        // Android can replay small blocks of recorded rows while scrolling.
        let inline_limit = if cfg!(target_os = "android") && !cards {
            9
        } else {
            48
        };
        if end.saturating_sub(first) <= inline_limit {
            if cards {
                self.cards(first, end)
            } else {
                for i in first..end {
                    self.track(i, false)
                }
            }
            return;
        }
        let selecting =
            self.m.page.collection() && self.m.db.session.browse.actions.selected.is_some();
        let rows = Rows {
            first,
            end,
            columns: if cards { 2 } else { 1 },
            stride: if cards {
                (self.w - 50.) / 2. + 58.
            } else if selecting {
                65.
            } else if self.m.page.compact_rows() {
                COMPACT_STRIDE
            } else {
                75.
            },
        };
        self.node([0., self.y, self.w, rows.height()], Item::Rows(rows));
        self.y += rows.height();
    }
}

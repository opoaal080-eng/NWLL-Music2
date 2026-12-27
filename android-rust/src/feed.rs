//! Geometry in logical points. Drawing, hit testing and horizontal scrolling
//! must agree on both the single-card and the multi-column layout.
use music::ui::{Frame, HomeFilter};

pub struct Shelf {
    pub side: f64,
    pub max: f64,
    pub featured: bool,
    area: Frame,
}

impl Shelf {
    pub fn new(area: Frame, count: usize, featured: bool) -> Self {
        let side = if featured { 96. } else { area[3] - 52. };
        let max = if featured {
            0.
        } else {
            (26. + count as f64 * (side + 14.) - area[2]).max(0.)
        };
        Self {
            side,
            max,
            featured,
            area,
        }
    }
    pub fn card(&self, index: usize, offset: f64) -> Frame {
        let [x, y, w, h] = self.area;
        let left = x + 20. + index as f64 * (self.side + 14.) - offset.clamp(0., self.max);
        [left, y, if self.featured { w - 40. } else { self.side }, h]
    }
}

pub fn filters([x, y, w, _]: Frame) -> [(HomeFilter, &'static str, Frame); 3] {
    let mut left = x + 18.;
    [
        (HomeFilter::All, "Всё", 62.),
        (HomeFilter::Playlists, "Плейлисты", 112.),
        (HomeFilter::Tracks, "Треки", 80.),
    ]
    .map(|(key, title, width)| {
        let width = width * ((w - 52.) / 254.).clamp(0., 1.);
        let frame = [left, y + 12., width, 32.];
        left += width + 8.;
        (key, title, frame)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn featured_card_keeps_insets_even_after_a_longer_row() {
        let layout = Shelf::new([0., 10., 390., 124.], 1, true);
        assert_eq!(layout.card(0, 200.), [20., 10., 350., 124.]);
        assert_eq!(layout.side + 28., 124.);
    }
    #[test]
    fn last_card_stops_twenty_points_from_the_edge() {
        let layout = Shelf::new([0., 0., 390., 205.], 8, false);
        let last = layout.card(7, layout.max);
        assert_eq!(last[0] + last[2], 370.);
    }
    #[test]
    fn filters_fit_small_screens() {
        for width in [300., 350., 390., 430.] {
            let pills = filters([0., 0., width, 58.]);
            let [x, _, w, _] = pills[2].2;
            assert!(x + w <= width - 18. + 1e-6);
        }
    }
}

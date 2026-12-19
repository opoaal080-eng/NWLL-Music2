//! Low-resolution, separable blur of the actual scene behind the bottom controls.
//! Pixel format is Android ARGB. Only the overlay has transparency.
use music::ui::{Frame, Item};

#[derive(Clone, Copy, Debug)]
pub struct Dock {
    pub middle: f64,
    pub fade: f64,
}
impl Dock {
    // Home starts its next page at the player edge. Extending its clip would
    // paint the filters through the transparent capsule even at rest.
    pub fn content_viewport(self, mut frame: Frame, home: bool, height: f64) -> Frame {
        let bottom = if home {
            self.middle - self.fade
        } else {
            height
        };
        frame[3] = (bottom - frame[1]).max(0.);
        frame
    }

    pub fn from_nodes(nodes: &[(Frame, Item)]) -> Option<Self> {
        nodes.iter().find_map(|([_, y, _, h], item)| {
            matches!(item, Item::MiniPlayerOutline).then_some(Self {
                middle: y + h / 2.,
                fade: h / 2.,
            })
        })
    }
}
pub fn opacity(panel: Dock, frame: Frame) -> f64 {
    let y = frame[1] + frame[3].min(75.) * 0.5;
    let top = panel.middle - panel.fade;
    1. - 0.96 * smooth((y - top + 12.) / 24.)
}
fn smooth(x: f64) -> f64 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Sliding windows keep the cost independent of the blur radius. Transpose the
// output each pass so both convolutions can read contiguous scan lines.
fn pass(input: &[i32], out: &mut [i32], w: usize, h: usize, radius: usize) {
    let count = (2 * radius + 1) as u32;
    for (y, row) in input.chunks_exact(w).enumerate() {
        let rgb = |i: usize| {
            let c = row[i.min(w - 1)] as u32;
            [c >> 16 & 255, c >> 8 & 255, c & 255]
        };
        let mut sum = [0_u32; 3];
        for i in 0..=2 * radius {
            let p = rgb(i.saturating_sub(radius));
            for k in 0..3 {
                sum[k] += p[k]
            }
        }
        for x in 0..w {
            let [r, g, b] = sum.map(|s| (s + count / 2) / count);
            out[x * h + y] = (r << 16 | g << 8 | b) as i32;
            let add = rgb(x + radius + 1);
            let sub = rgb(x.saturating_sub(radius));
            for k in 0..3 {
                sum[k] = sum[k] + add[k] - sub[k]
            }
        }
    }
}
pub fn frost(pixels: &mut [i32], scratch: &mut [i32], width: usize, fade_rows: f64, home: bool) {
    let height = pixels.len() / width;
    for radius in [4, 3] {
        pass(pixels, scratch, width, height, radius);
        pass(scratch, pixels, height, width, radius);
    }
    for (y, line) in pixels.chunks_exact_mut(width).enumerate() {
        let t = smooth(y as f64 / fade_rows.max(1.));
        let alpha = (255. * t).round() as u32;
        // Leave the home artwork visible. Other tabs fade to neutral glass.
        let tint = if home {
            0.09
        } else {
            0.42 + 0.38 * smooth(y as f64 / height as f64)
        };
        let mix = (256. * tint) as u32;
        for pixel in line {
            let channel =
                |shift: u32| (((*pixel as u32 >> shift) & 255) * (256 - mix) + 17 * mix + 128) >> 8;
            *pixel = (alpha << 24 | channel(16) << 16 | channel(8) << 8 | channel(0)) as i32;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smooth_alpha_and_soft_edges() {
        let mut p = vec![0xff000000u32 as i32; 32 * 64];
        for row in p.chunks_exact_mut(32) {
            row[16..].fill(-1)
        }
        frost(&mut p, &mut [0; 32 * 64], 32, 17., true);
        let a = |i: usize| p[32 * i] as u32 >> 24;
        assert_eq!(a(0), 0);
        assert_eq!(a(17), 255);
        for i in 1..64 {
            assert!((0..=24).contains(&(a(i) as i32 - a(i - 1) as i32)))
        }
        assert!((1..127).contains(&(p[32 * 30 + 15] & 255)));
        assert!((128..245).contains(&(p[32 * 30 + 16] & 255)));
    }
    #[test]
    fn tiny_uniform_surfaces_have_no_dark_border() {
        let mut p = vec![-1; 3];
        frost(&mut p, &mut [0; 3], 1, 1., true);
        assert_eq!(p[1], p[2]);
        assert!(p[1] & 255 > 210);
    }
}

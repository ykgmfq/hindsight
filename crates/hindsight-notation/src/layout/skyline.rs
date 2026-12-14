//! Per-system skylines in fixed-width bins, in system-local staff spaces.
//!
//! Built from the same outlines that are drawn, so placement and drawing agree.

use crate::Item;
use crate::items::item_outline;

/// Bin width in staff spaces.
pub const BIN: f32 = 0.1;

/// Topmost and bottommost point of the notation in each x bin. Empty bins read as the staff
/// itself: top 0.0 (top line), bottom 4.0 (bottom line).
#[derive(Clone, Debug, PartialEq)]
pub struct Skyline {
    top: Vec<f32>,
    bottom: Vec<f32>,
}

impl Skyline {
    /// A skyline over `[0, width]`.
    pub fn new(width: f32) -> Skyline {
        let n = ((width.max(0.0) / BIN).ceil() as usize) + 2;
        Skyline {
            top: vec![0.0; n],
            bottom: vec![4.0; n],
        }
    }

    /// The bin holding `x`, clamped to the skyline's range.
    fn bin(&self, x: f32) -> usize {
        ((x.max(0.0) / BIN).floor() as usize).min(self.top.len() - 1)
    }

    /// Raise the profile to cover a rectangle.
    pub fn add_rect(&mut self, x0: f32, x1: f32, y0: f32, y1: f32) {
        let (a, b) = (self.bin(x0), self.bin(x1));
        for i in a..=b {
            self.top[i] = self.top[i].min(y0);
            self.bottom[i] = self.bottom[i].max(y1);
        }
    }

    /// Adds one item's outline, covering every bin that a polygon edge spans.
    pub fn add_item(&mut self, item: &Item) {
        for poly in item_outline(item) {
            let mut prev: Option<crate::Point> = None;
            for p in poly {
                match prev {
                    None => self.add_rect(p.x, p.x, p.y, p.y),
                    Some(q) => {
                        let (x0, x1) = (q.x.min(p.x), q.x.max(p.x));
                        let (a, b) = (self.bin(x0), self.bin(x1));
                        for i in a..=b {
                            // y range of the edge within this bin
                            let bx0 = (i as f32 * BIN).max(x0);
                            let bx1 = ((i as f32 + 1.0) * BIN).min(x1);
                            let ya = edge_y(q, p, bx0);
                            let yb = edge_y(q, p, bx1.max(bx0));
                            self.top[i] = self.top[i].min(ya.min(yb));
                            self.bottom[i] = self.bottom[i].max(ya.max(yb));
                        }
                    }
                }
                prev = Some(p);
            }
        }
    }

    /// The smallest y (highest point) of the notation over `[x0, x1]`; at most 0.0.
    pub fn top_over(&self, x0: f32, x1: f32) -> f32 {
        let (a, b) = (self.bin(x0.min(x1)), self.bin(x0.max(x1)));
        self.top[a..=b].iter().copied().fold(0.0, f32::min)
    }

    /// The largest y (lowest point) of the notation over `[x0, x1]`; at least 4.0.
    pub fn bottom_over(&self, x0: f32, x1: f32) -> f32 {
        let (a, b) = (self.bin(x0.min(x1)), self.bin(x0.max(x1)));
        self.bottom[a..=b].iter().copied().fold(4.0, f32::max)
    }
}

/// The y of the edge from `a` to `b` at `x`, clamped to the edge's ends.
fn edge_y(a: crate::Point, b: crate::Point, x: f32) -> f32 {
    if (b.x - a.x).abs() < 1e-6 {
        return a.y;
    }
    let t = ((x - a.x) / (b.x - a.x)).clamp(0.0, 1.0);
    a.y + (b.y - a.y) * t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, Role};

    /// A thin ink line item.
    fn line(x0: f32, y0: f32, x1: f32, y1: f32) -> Item {
        Item::Line {
            from: Point { x: x0, y: y0 },
            to: Point { x: x1, y: y1 },
            thickness: 0.2,
            dash: None,
            role: Role::Ink,
        }
    }

    #[test]
    fn empty_skyline_is_the_staff() {
        let s = Skyline::new(10.0);
        assert_eq!(s.top_over(0.0, 10.0), 0.0);
        assert_eq!(s.bottom_over(0.0, 10.0), 4.0);
    }

    #[test]
    fn a_stem_raises_only_its_own_bins() {
        let mut s = Skyline::new(10.0);
        s.add_item(&line(5.0, 2.0, 5.0, -3.0));
        assert!((s.top_over(4.9, 5.1) - -3.0).abs() < 0.11);
        assert_eq!(s.top_over(0.0, 4.0), 0.0);
        assert_eq!(s.top_over(6.0, 9.0), 0.0);
    }

    #[test]
    fn a_slanted_beam_follows_its_slope() {
        let mut s = Skyline::new(10.0);
        s.add_item(&line(0.0, -2.0, 10.0, -4.0));
        assert!((s.top_over(0.0, 0.5) - -2.1).abs() < 0.3);
        assert!((s.top_over(9.5, 10.0) - -4.1).abs() < 0.3);
        s.add_item(&line(2.0, 6.0, 3.0, 6.0));
        assert!(s.bottom_over(2.0, 3.0) >= 6.0);
    }
}

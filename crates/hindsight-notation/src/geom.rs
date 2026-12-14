//! Geometry primitives shared by layout and SVG output.

/// Control-point offset of a quarter-circle cubic.
pub const ELLIPSE_KAPPA: f32 = 0.5523;
/// Segments per flattened cubic. Fixed, so output never depends on a tolerance.
pub const FLATTEN_SEGMENTS: usize = 8;

/// A position in layout px; y grows downwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

/// An axis-aligned rectangle given by its top-left corner and its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    /// Edges are inside.
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x <= self.x + self.width && p.y >= self.y && p.y <= self.y + self.height
    }

    /// Smallest rectangle containing both.
    pub fn union(&self, other: &Rect) -> Rect {
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = (self.x + self.width).max(other.x + other.width);
        let y1 = (self.y + self.height).max(other.y + other.height);
        Rect {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        }
    }

    /// True when the interiors overlap; rectangles that only touch do not intersect.
    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.x + other.width
            && other.x < self.x + self.width
            && self.y < other.y + other.height
            && other.y < self.y + self.height
    }
}

/// One command of a path, with the meaning of the SVG commands `M`, `L`, `C` and `Z`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCmd {
    MoveTo(Point),
    LineTo(Point),
    CubicTo(Point, Point, Point),
    Close,
}

/// The point at fraction `t` of the way from `a` to `b`.
fn lerp(a: Point, b: Point, t: f32) -> Point {
    Point {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
    }
}

/// Points of the cubic after `p0`, in order, ending exactly at `p3`.
pub fn flatten_cubic(p0: Point, p1: Point, p2: Point, p3: Point) -> Vec<Point> {
    let mut out = Vec::with_capacity(FLATTEN_SEGMENTS);
    for i in 1..FLATTEN_SEGMENTS {
        let t = i as f32 / FLATTEN_SEGMENTS as f32;
        let a = lerp(p0, p1, t);
        let b = lerp(p1, p2, t);
        let c = lerp(p2, p3, t);
        out.push(lerp(lerp(a, b, t), lerp(b, c, t), t));
    }
    out.push(p3);
    out
}

/// One polyline per subpath; a closed subpath repeats its first point at the end.
pub fn flatten_path(path: &[PathCmd]) -> Vec<Vec<Point>> {
    let mut polylines: Vec<Vec<Point>> = Vec::new();
    let mut current: Vec<Point> = Vec::new();
    for cmd in path {
        match *cmd {
            PathCmd::MoveTo(p) => {
                if current.len() > 1 {
                    polylines.push(std::mem::take(&mut current));
                }
                current.clear();
                current.push(p);
            }
            PathCmd::LineTo(p) => current.push(p),
            PathCmd::CubicTo(c1, c2, p) => {
                if let Some(&start) = current.last() {
                    current.extend(flatten_cubic(start, c1, c2, p));
                } else {
                    current.push(p);
                }
            }
            PathCmd::Close => {
                if let Some(&first) = current.first() {
                    current.push(first);
                }
                if current.len() > 1 {
                    polylines.push(std::mem::take(&mut current));
                }
                current.clear();
            }
        }
    }
    if current.len() > 1 {
        polylines.push(current);
    }
    polylines
}

/// Bounds of the flattened path; `None` for a path without points.
pub fn path_bounds(path: &[PathCmd]) -> Option<Rect> {
    let mut all: Vec<Point> = flatten_path(path).into_iter().flatten().collect();
    for cmd in path {
        if let PathCmd::MoveTo(p) | PathCmd::LineTo(p) = *cmd {
            all.push(p);
        }
    }
    let first = *all.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for p in &all {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    Some(Rect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}

/// Closed ellipse as four cubics, starting at the rightmost point and going clockwise (y down).
pub fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<PathCmd> {
    let (kx, ky) = (rx * ELLIPSE_KAPPA, ry * ELLIPSE_KAPPA);
    let p = |x: f32, y: f32| Point { x, y };
    vec![
        PathCmd::MoveTo(p(cx + rx, cy)),
        PathCmd::CubicTo(p(cx + rx, cy + ky), p(cx + kx, cy + ry), p(cx, cy + ry)),
        PathCmd::CubicTo(p(cx - kx, cy + ry), p(cx - rx, cy + ky), p(cx - rx, cy)),
        PathCmd::CubicTo(p(cx - rx, cy - ky), p(cx - kx, cy - ry), p(cx, cy - ry)),
        PathCmd::CubicTo(p(cx + kx, cy - ry), p(cx + rx, cy - ky), p(cx + rx, cy)),
        PathCmd::Close,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A point.
    fn p(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    /// A rectangle.
    fn r(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn rect_contains_includes_edges() {
        let a = r(1.0, 2.0, 4.0, 2.0);
        assert!(a.contains(p(1.0, 2.0)));
        assert!(a.contains(p(5.0, 4.0)));
        assert!(a.contains(p(3.0, 3.0)));
        assert!(!a.contains(p(0.9, 3.0)));
        assert!(!a.contains(p(3.0, 4.1)));
    }

    #[test]
    fn rect_union() {
        assert_eq!(
            r(0.0, 0.0, 2.0, 2.0).union(&r(1.0, -1.0, 4.0, 1.5)),
            r(0.0, -1.0, 5.0, 3.0)
        );
        let a = r(1.0, 1.0, 1.0, 1.0);
        assert_eq!(a.union(&a), a);
    }

    #[test]
    fn rect_intersects() {
        let a = r(0.0, 0.0, 2.0, 2.0);
        assert!(a.intersects(&r(1.0, 1.0, 2.0, 2.0)));
        assert!(a.intersects(&r(0.5, 0.5, 1.0, 1.0)));
        assert!(!a.intersects(&r(2.0, 0.0, 1.0, 1.0)));
        assert!(!a.intersects(&r(0.0, 3.0, 1.0, 1.0)));
    }

    #[test]
    fn cubic_flattening_has_fixed_segment_count_and_exact_ends() {
        let pts = flatten_cubic(p(0.0, 0.0), p(1.0, 0.0), p(2.0, 0.0), p(3.0, 0.0));
        assert_eq!(pts.len(), FLATTEN_SEGMENTS);
        assert_eq!(*pts.last().unwrap(), p(3.0, 0.0));
        // A straight cubic with evenly spaced control points is linear in t: x = 3t, t = 1/8.
        assert!((pts[0].x - 0.375).abs() < 1e-6);
        assert!((pts[3].x - 1.5).abs() < 1e-6);
    }

    #[test]
    fn cubic_midpoint() {
        // B(0.5) = (p0 + 3 p1 + 3 p2 + p3) / 8 = (0 + 0 + 6 + 4) / 8 horizontally, (0 + 12 + 12 + 0) / 8 vertically.
        let pts = flatten_cubic(p(0.0, 0.0), p(0.0, 4.0), p(2.0, 4.0), p(4.0, 0.0));
        let mid = pts[FLATTEN_SEGMENTS / 2 - 1];
        assert!((mid.x - 1.25).abs() < 1e-6, "{mid:?}");
        assert!((mid.y - 3.0).abs() < 1e-6, "{mid:?}");
    }

    #[test]
    fn flatten_path_splits_subpaths_and_closes() {
        let path = [
            PathCmd::MoveTo(p(0.0, 0.0)),
            PathCmd::LineTo(p(1.0, 0.0)),
            PathCmd::LineTo(p(1.0, 1.0)),
            PathCmd::Close,
            PathCmd::MoveTo(p(5.0, 5.0)),
            PathCmd::LineTo(p(6.0, 5.0)),
        ];
        let lines = flatten_path(&path);
        assert_eq!(
            lines,
            vec![
                vec![p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 0.0)],
                vec![p(5.0, 5.0), p(6.0, 5.0)],
            ]
        );
    }

    #[test]
    fn bounds_of_lines() {
        let path = [
            PathCmd::MoveTo(p(1.0, 5.0)),
            PathCmd::LineTo(p(-2.0, 3.0)),
            PathCmd::LineTo(p(4.0, 0.5)),
            PathCmd::Close,
        ];
        assert_eq!(path_bounds(&path), Some(r(-2.0, 0.5, 6.0, 4.5)));
        assert_eq!(path_bounds(&[]), None);
        assert_eq!(path_bounds(&[PathCmd::Close]), None);
    }

    #[test]
    fn bounds_of_ellipse_are_tight() {
        let path = ellipse_path(10.0, 20.0, 3.0, 2.0);
        let b = path_bounds(&path).unwrap();
        // The four-cubic circle overshoots by well under 0.03 of the radius at most.
        assert!(
            (b.x - 7.0).abs() < 0.05 && (b.width - 6.0).abs() < 0.1,
            "{b:?}"
        );
        assert!(
            (b.y - 18.0).abs() < 0.05 && (b.height - 4.0).abs() < 0.1,
            "{b:?}"
        );
    }

    #[test]
    fn ellipse_uses_the_fixed_constant() {
        let path = ellipse_path(0.0, 0.0, 2.0, 1.0);
        assert_eq!(path.len(), 6);
        assert_eq!(path[0], PathCmd::MoveTo(p(2.0, 0.0)));
        // 2.0 * 0.5523 = 1.1046 and 1.0 * 0.5523 = 0.5523.
        assert_eq!(
            path[1],
            PathCmd::CubicTo(p(2.0, 0.5523), p(1.1046, 1.0), p(0.0, 1.0))
        );
        assert_eq!(
            path[2],
            PathCmd::CubicTo(p(-1.1046, 1.0), p(-2.0, 0.5523), p(-2.0, 0.0))
        );
        assert_eq!(
            path[3],
            PathCmd::CubicTo(p(-2.0, -0.5523), p(-1.1046, -1.0), p(0.0, -1.0))
        );
        assert_eq!(
            path[4],
            PathCmd::CubicTo(p(1.1046, -1.0), p(2.0, -0.5523), p(2.0, 0.0))
        );
        assert_eq!(path[5], PathCmd::Close);
    }
}

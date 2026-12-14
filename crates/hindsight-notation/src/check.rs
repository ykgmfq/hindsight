//! Raster overlap check, compiled only with `test-hooks`.
//!
//! Every item is rasterised into its own mask at [`PX_PER_SPACE`] pixels per staff space,
//! without anti-aliasing (pixel-centre coverage), so shapes that merely touch do not overlap.
//! This is independent of the skyline code, which places items.

use crate::geom::PathCmd;
use crate::items::{ItemTag, TagKind};
use crate::{Item, Layout, MarkLayer};
use tiny_skia::{FillRule, Mask, Path, PathBuilder, Stroke, StrokeDash, Transform};

/// Raster resolution of the check.
pub const PX_PER_SPACE: f32 = 8.0;
/// Masks larger than this many pixels are skipped (a corrupt layout must not exhaust memory).
const MAX_MASK_PIXELS: u64 = 1 << 24;

/// Two overlapping items.
#[derive(Clone, Debug, PartialEq)]
pub struct Overlap {
    /// System index.
    pub system: usize,
    /// Indices into the system's items (notation) or the mark layer's items for that system.
    pub a: ItemRef,
    pub b: ItemRef,
}

/// An item of the notation or of the mark layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemRef {
    Notation(usize),
    Mark(usize),
}

impl ItemRef {
    /// Sort key: notation items before mark items, then by index.
    fn key(self) -> (u8, usize) {
        match self {
            ItemRef::Notation(i) => (0, i),
            ItemRef::Mark(i) => (1, i),
        }
    }
}

/// One rasterised item.
struct Raster {
    item: ItemRef,
    tag: ItemTag,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    mask: Mask,
}

impl Raster {
    /// Width of the mask in pixels.
    fn width(&self) -> usize {
        (self.x1 - self.x0) as usize
    }

    /// Whether the masks share a pixel, scanning the intersection of the boxes.
    fn shares_pixel(&self, other: &Raster) -> bool {
        let (x0, x1) = (self.x0.max(other.x0), self.x1.min(other.x1));
        let (y0, y1) = (self.y0.max(other.y0), self.y1.min(other.y1));
        let (a, b) = (self.mask.data(), other.mask.data());
        for y in y0..y1 {
            let ra = (y - self.y0) as usize * self.width();
            let rb = (y - other.y0) as usize * other.width();
            for x in x0..x1 {
                if a[ra + (x - self.x0) as usize] != 0 && b[rb + (x - other.x0) as usize] != 0 {
                    return true;
                }
            }
        }
        false
    }
}

/// A closed polygon through `points`, or `None` if the path builder rejects it.
fn polygon(points: impl IntoIterator<Item = (f32, f32)>) -> Option<Path> {
    let mut b = PathBuilder::new();
    for (i, (x, y)) in points.into_iter().enumerate() {
        if i == 0 {
            b.move_to(x, y);
        } else {
            b.line_to(x, y);
        }
    }
    b.close();
    b.finish()
}

/// `cmds` mapped by `p * scale + origin`, then by `k`, as an open or closed path.
fn cmd_path(cmds: &[PathCmd], scale: f32, ox: f32, oy: f32, k: f32) -> Option<Path> {
    let m = |p: crate::Point| ((p.x * scale + ox) * k, (p.y * scale + oy) * k);
    let mut b = PathBuilder::new();
    for cmd in cmds {
        match *cmd {
            PathCmd::MoveTo(p) => {
                let (x, y) = m(p);
                b.move_to(x, y);
            }
            PathCmd::LineTo(p) => {
                let (x, y) = m(p);
                b.line_to(x, y);
            }
            PathCmd::CubicTo(p1, p2, p3) => {
                let ((x1, y1), (x2, y2), (x3, y3)) = (m(p1), m(p2), m(p3));
                b.cubic_to(x1, y1, x2, y2, x3, y3);
            }
            PathCmd::Close => b.close(),
        }
    }
    b.finish()
}

/// The area an item covers, in grid pixels (`k` grid pixels per layout px).
fn item_area(item: &Item, k: f32) -> Option<Path> {
    // A stroke thinner than one grid pixel could vanish between pixel centres.
    let stroked = |path: &Path, thickness: f32, dash: Option<f32>| {
        let path = match dash.map(|d| d * k) {
            Some(d) if d > 0.0 => path.dash(&StrokeDash::new(vec![d, d], 0.0)?, 1.0)?,
            _ => path.clone(),
        };
        path.stroke(
            &Stroke {
                width: (thickness * k).max(1.0),
                ..Stroke::default()
            },
            1.0,
        )
    };
    match item {
        Item::Glyph {
            glyph,
            origin,
            staff_space,
            ..
        } => cmd_path(glyph.outline(), *staff_space, origin.x, origin.y, k),
        Item::Fill { path, .. } => cmd_path(path, 1.0, 0.0, 0.0, k),
        Item::Line {
            from,
            to,
            thickness,
            dash: None,
            ..
        } => {
            let t = (thickness * k).max(1.0) / k;
            let quad = crate::items::item_outline(&Item::Line {
                from: *from,
                to: *to,
                thickness: t,
                dash: None,
                role: crate::Role::Ink,
            });
            polygon(quad.first()?.iter().map(|p| (p.x * k, p.y * k)))
        }
        Item::Line {
            from,
            to,
            thickness,
            dash,
            ..
        } => {
            let mut b = PathBuilder::new();
            b.move_to(from.x * k, from.y * k);
            b.line_to(to.x * k, to.y * k);
            stroked(&b.finish()?, *thickness, *dash)
        }
        Item::Stroke {
            path,
            thickness,
            dash,
            ..
        } => stroked(&cmd_path(path, 1.0, 0.0, 0.0, k)?, *thickness, *dash),
        Item::Text { frame, .. } => polygon([
            (frame.x * k, frame.y * k),
            ((frame.x + frame.width) * k, frame.y * k),
            ((frame.x + frame.width) * k, (frame.y + frame.height) * k),
            (frame.x * k, (frame.y + frame.height) * k),
        ]),
    }
}

/// Rasterises `source`; `None` if it has no area, is not finite or its mask would be too large.
fn rasterise(item: ItemRef, tag: ItemTag, source: &Item, k: f32) -> Option<Raster> {
    let path = item_area(source, k)?;
    let b = path.bounds();
    let (x0, y0) = (b.left().floor(), b.top().floor());
    let (x1, y1) = (
        b.right().ceil().max(x0 + 1.0),
        b.bottom().ceil().max(y0 + 1.0),
    );
    if ![x0, y0, x1, y1]
        .iter()
        .all(|v| v.is_finite() && v.abs() < 1e7)
    {
        return None;
    }
    let (w, h) = ((x1 - x0) as u64, (y1 - y0) as u64);
    if w * h > MAX_MASK_PIXELS {
        return None;
    }
    let mut mask = Mask::new(w as u32, h as u32)?;
    mask.fill_path(
        &path,
        FillRule::Winding,
        false,
        Transform::from_translate(-x0, -y0),
    );
    Some(Raster {
        item,
        tag,
        x0: x0 as i32,
        y0: y0 as i32,
        x1: x1 as i32,
        y1: y1 as i32,
        mask,
    })
}

/// Same measure and element, both known.
fn same_element(a: &ItemTag, b: &ItemTag) -> bool {
    a.measure != usize::MAX
        && a.element != usize::MAX
        && a.measure == b.measure
        && a.element == b.element
}

/// Same beam group, both known.
fn same_group(a: &ItemTag, b: &ItemTag) -> bool {
    a.group != usize::MAX && a.group == b.group
}

/// `a`'s kind decides; `b_is_notation` is whether `b` is a notation item.
fn joined_one_way(a: &ItemTag, b: &ItemTag, b_is_notation: bool) -> bool {
    use TagKind::*;
    match (a.kind, b.kind) {
        (StaffLine, _) => true,
        (Stem, Head) | (Ledger, Head) | (Flag, Stem) | (GraceSlash, Stem) => same_element(a, b),
        // A stem pointing towards the staff passes through its own ledger lines.
        (Stem, Ledger) => same_element(a, b),
        (Beam, Stem) => same_group(a, b),
        (Ring, _) => b_is_notation && same_element(a, b),
        _ => false,
    }
}

/// Whether two items touch by design, so that sharing a pixel is not an overlap.
fn joined(a: &Raster, b: &Raster) -> bool {
    use TagKind::*;
    let (ta, tb) = (&a.tag, &b.tag);
    let a_notation = matches!(a.item, ItemRef::Notation(_));
    let b_notation = matches!(b.item, ItemRef::Notation(_));
    if joined_one_way(ta, tb, b_notation) || joined_one_way(tb, ta, a_notation) {
        return true;
    }
    match (ta.kind, tb.kind) {
        (Beam, Beam) => same_group(ta, tb),
        (Barline, Barline) => true,
        (Tuplet, Tuplet) => same_element(ta, tb),
        // The rings of the heads of one chord (a second apart) cannot avoid each other.
        (Ring, Ring) => same_element(ta, tb),
        // Ending brackets have no element: pieces of one bracket share the measure.
        (Ending, Ending) => ta.measure != usize::MAX && ta.measure == tb.measure,
        _ => false,
    }
}

/// Overlaps among the items of one system.
fn system_overlaps(rasters: &mut [Raster], system: usize, out: &mut Vec<Overlap>) {
    let mut order: Vec<usize> = (0..rasters.len()).collect();
    order.sort_by_key(|&i| (rasters[i].x0, i));
    let mut active: Vec<usize> = Vec::new();
    for &i in &order {
        let cur = &rasters[i];
        active.retain(|&j| rasters[j].x1 > cur.x0);
        for &j in &active {
            let other = &rasters[j];
            if other.y0 >= cur.y1 || cur.y0 >= other.y1 || joined(cur, other) {
                continue;
            }
            if cur.shares_pixel(other) {
                let (a, b) = if cur.item.key() <= other.item.key() {
                    (cur.item, other.item)
                } else {
                    (other.item, cur.item)
                };
                out.push(Overlap { system, a, b });
            }
        }
        active.push(i);
    }
}

/// Every pair of items whose rasters share a pixel, except pairs joined by design.
///
/// Notation items are compared among themselves always, and with the system's mark items (and
/// those among themselves) when `marks` is given. Sorted by system, then first, then second item.
pub fn overlaps(layout: &Layout, marks: Option<&MarkLayer>) -> Vec<Overlap> {
    let k = if layout.staff_space.is_finite() && layout.staff_space > 0.0 {
        PX_PER_SPACE / layout.staff_space
    } else {
        1.0
    };
    let mut out = Vec::new();
    for (s, system) in layout.systems.iter().enumerate() {
        let mut rasters = Vec::new();
        for (i, item) in system.items.iter().enumerate() {
            let tag = system
                .tags
                .get(i)
                .copied()
                .unwrap_or(ItemTag::new(TagKind::Marking));
            rasters.extend(rasterise(ItemRef::Notation(i), tag, item, k));
        }
        if let Some(m) = marks {
            let items = m.systems.get(s).map(Vec::as_slice).unwrap_or_default();
            for (i, item) in items.iter().enumerate() {
                let tag = m
                    .tags
                    .get(s)
                    .and_then(|t| t.get(i))
                    .copied()
                    .unwrap_or(ItemTag::new(TagKind::Mark));
                rasters.extend(rasterise(ItemRef::Mark(i), tag, item, k));
            }
        }
        system_overlaps(&mut rasters, s, &mut out);
    }
    out.sort_by_key(|o| (o.system, o.a.key(), o.b.key()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{Point, Rect, ellipse_path};
    use crate::svg::tests::layout_of;
    use crate::{Glyph, Role};

    /// A point.
    fn p(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    /// A filled axis-aligned box, in px.
    fn bx(x: f32, y: f32, w: f32, h: f32) -> Item {
        Item::Fill {
            path: vec![
                PathCmd::MoveTo(p(x, y)),
                PathCmd::LineTo(p(x + w, y)),
                PathCmd::LineTo(p(x + w, y + h)),
                PathCmd::LineTo(p(x, y + h)),
                PathCmd::Close,
            ],
            role: Role::Ink,
        }
    }

    /// A solid line item.
    fn line(x0: f32, y0: f32, x1: f32, y1: f32, thickness: f32) -> Item {
        Item::Line {
            from: p(x0, y0),
            to: p(x1, y1),
            thickness,
            dash: None,
            role: Role::Ink,
        }
    }

    /// A tag owned by a measure and element, in a beam group.
    fn tag(kind: TagKind, measure: usize, element: usize, group: usize) -> ItemTag {
        ItemTag {
            group,
            ..ItemTag::owned(kind, measure, element)
        }
    }

    /// One system with the items and tags; staff space 8 px, so the grid is 1:1 with px.
    fn one_system(items: Vec<(Item, ItemTag)>) -> Layout {
        let (items, tags): (Vec<_>, Vec<_>) = items.into_iter().unzip();
        let mut l = layout_of(200.0, 100.0, vec![items]);
        l.systems[0].tags = tags;
        l
    }

    /// A tag that belongs to no element or group.
    fn plain(kind: TagKind) -> ItemTag {
        ItemTag::new(kind)
    }

    #[test]
    fn overlapping_and_separate_items() {
        let l = one_system(vec![
            (bx(0.0, 0.0, 10.0, 10.0), plain(TagKind::Marking)),
            (bx(5.0, 5.0, 10.0, 10.0), plain(TagKind::Marking)),
            (bx(50.0, 50.0, 5.0, 5.0), plain(TagKind::Marking)),
            (bx(60.0, 50.0, 5.0, 5.0), plain(TagKind::Marking)),
        ]);
        assert_eq!(
            overlaps(&l, None),
            vec![Overlap {
                system: 0,
                a: ItemRef::Notation(0),
                b: ItemRef::Notation(1)
            }]
        );
    }

    #[test]
    fn touching_edges_do_not_overlap() {
        let l = one_system(vec![
            (bx(0.0, 0.0, 10.0, 10.0), plain(TagKind::Marking)),
            (bx(10.0, 0.0, 10.0, 10.0), plain(TagKind::Marking)),
            (bx(0.0, 10.0, 10.0, 10.0), plain(TagKind::Marking)),
        ]);
        assert!(overlaps(&l, None).is_empty());
    }

    #[test]
    fn staff_space_scales_the_grid() {
        // At 16 px per staff space the grid is 0.5 per px; a 3 px gap is 1.5 grid px.
        let mut l = one_system(vec![
            (bx(0.0, 0.0, 10.0, 10.0), plain(TagKind::Marking)),
            (bx(13.0, 0.0, 10.0, 10.0), plain(TagKind::Marking)),
        ]);
        l.staff_space = 16.0;
        assert!(overlaps(&l, None).is_empty());
        l.systems[0].items[1] = bx(8.0, 0.0, 10.0, 10.0);
        assert_eq!(overlaps(&l, None).len(), 1);
    }

    #[test]
    fn marks_are_compared_with_notation_and_each_other() {
        let l = one_system(vec![(bx(0.0, 0.0, 10.0, 10.0), plain(TagKind::Head))]);
        let marks = MarkLayer {
            systems: vec![vec![
                bx(5.0, 5.0, 10.0, 10.0),
                bx(12.0, 12.0, 10.0, 10.0),
                bx(100.0, 0.0, 4.0, 4.0),
            ]],
            skipped: 0,
            superseded: 0,
            overflowed: 0,
            tags: vec![vec![plain(TagKind::Mark); 3]],
        };
        let got = overlaps(&l, Some(&marks));
        let pairs: Vec<_> = got.iter().map(|o| (o.a, o.b)).collect();
        assert_eq!(
            pairs,
            vec![
                (ItemRef::Notation(0), ItemRef::Mark(0)),
                (ItemRef::Mark(0), ItemRef::Mark(1)),
            ]
        );
        assert!(overlaps(&l, None).is_empty());
    }

    #[test]
    fn staff_lines_overlap_nothing() {
        let l = one_system(vec![
            (line(0.0, 10.0, 100.0, 10.0, 1.0), plain(TagKind::StaffLine)),
            (bx(10.0, 5.0, 10.0, 10.0), plain(TagKind::Head)),
        ]);
        assert!(overlaps(&l, None).is_empty());
    }

    #[test]
    fn stem_on_its_head_is_joined_but_not_another_head() {
        let head = |m, e| {
            (
                Item::Glyph {
                    glyph: Glyph::NoteheadBlack,
                    origin: p(20.0, 20.0),
                    staff_space: 8.0,
                    role: Role::Ink,
                },
                tag(TagKind::Head, m, e, usize::MAX),
            )
        };
        // The stem runs up from the head's right edge into the head.
        let stem = |m, e| {
            (
                line(28.5, 22.0, 28.5, -10.0, 1.0),
                tag(TagKind::Stem, m, e, usize::MAX),
            )
        };
        assert!(overlaps(&one_system(vec![head(0, 3), stem(0, 3)]), None).is_empty());
        assert_eq!(
            overlaps(&one_system(vec![head(0, 3), stem(0, 4)]), None).len(),
            1
        );
        assert_eq!(
            overlaps(&one_system(vec![head(1, 3), stem(0, 3)]), None).len(),
            1
        );
    }

    #[test]
    fn beam_on_its_stems_by_group() {
        let stem = |g| {
            (
                line(10.5, 0.0, 10.5, 30.0, 1.0),
                tag(TagKind::Stem, 0, 0, g),
            )
        };
        let beam = |g| (bx(5.0, 25.0, 30.0, 4.0), tag(TagKind::Beam, 0, 0, g));
        assert!(overlaps(&one_system(vec![stem(2), beam(2)]), None).is_empty());
        assert_eq!(overlaps(&one_system(vec![stem(2), beam(3)]), None).len(), 1);
        // No group on either side is not "the same group".
        assert_eq!(
            overlaps(&one_system(vec![stem(usize::MAX), beam(usize::MAX)]), None).len(),
            1
        );
        // Two beam levels of one group may touch.
        let two = vec![
            (bx(0.0, 0.0, 30.0, 4.0), tag(TagKind::Beam, 0, 0, 1)),
            (bx(0.0, 2.0, 30.0, 4.0), tag(TagKind::Beam, 0, 0, 1)),
        ];
        assert!(overlaps(&one_system(two), None).is_empty());
    }

    #[test]
    fn ledger_flag_and_grace_slash_with_their_owners() {
        let cases = [
            (TagKind::Ledger, TagKind::Head),
            (TagKind::Flag, TagKind::Stem),
            (TagKind::GraceSlash, TagKind::Stem),
        ];
        for (a, b) in cases {
            let make = |e| {
                one_system(vec![
                    (bx(0.0, 0.0, 10.0, 10.0), tag(a, 0, 1, usize::MAX)),
                    (bx(5.0, 5.0, 10.0, 10.0), tag(b, 0, e, usize::MAX)),
                ])
            };
            assert!(overlaps(&make(1), None).is_empty(), "{a:?} {b:?}");
            assert_eq!(overlaps(&make(2), None).len(), 1, "{a:?} {b:?}");
        }
    }

    #[test]
    fn ring_around_its_own_note_only() {
        let notation = |e| {
            one_system(vec![
                (
                    bx(8.0, 8.0, 14.0, 14.0),
                    tag(TagKind::Head, 0, e, usize::MAX),
                ),
                (
                    bx(12.0, 0.0, 1.0, 30.0),
                    tag(TagKind::Stem, 0, e, usize::MAX),
                ),
            ])
        };
        let marks = |e| MarkLayer {
            systems: vec![vec![Item::Stroke {
                path: ellipse_path(15.0, 15.0, 10.0, 8.0),
                thickness: 1.0,
                dash: None,
                role: Role::Attention,
            }]],
            skipped: 0,
            superseded: 0,
            overflowed: 0,
            tags: vec![vec![tag(TagKind::Ring, 0, e, usize::MAX)]],
        };
        // The ring crosses its own head and stem; another note's ring may not.
        assert!(overlaps(&notation(5), Some(&marks(5))).is_empty());
        assert_eq!(overlaps(&notation(5), Some(&marks(6))).len(), 2);
    }

    #[test]
    fn barlines_and_bracket_pieces() {
        let l = one_system(vec![
            (bx(0.0, 0.0, 4.0, 20.0), plain(TagKind::Barline)),
            (bx(2.0, 0.0, 4.0, 20.0), plain(TagKind::Barline)),
            (
                line(50.5, 0.0, 50.5, 10.0, 1.0),
                tag(TagKind::Tuplet, 0, 1, usize::MAX),
            ),
            (
                line(40.0, 2.0, 60.0, 2.0, 2.0),
                tag(TagKind::Tuplet, 0, 1, usize::MAX),
            ),
            (
                line(80.5, 0.0, 80.5, 10.0, 1.0),
                tag(TagKind::Tie, 0, 1, usize::MAX),
            ),
            (
                line(70.0, 2.0, 90.0, 2.0, 2.0),
                tag(TagKind::Tie, 0, 1, usize::MAX),
            ),
        ]);
        let got = overlaps(&l, None);
        assert_eq!(
            got,
            vec![Overlap {
                system: 0,
                a: ItemRef::Notation(4),
                b: ItemRef::Notation(5)
            }]
        );
    }

    #[test]
    fn dashed_stroke_has_gaps() {
        let dashed = Item::Stroke {
            path: vec![
                PathCmd::MoveTo(p(0.0, 10.0)),
                PathCmd::LineTo(p(40.0, 10.0)),
            ],
            thickness: 2.0,
            dash: Some(4.0),
            role: Role::Ink,
        };
        // Dash 0-4, gap 4-8: a box in the first gap does not overlap, one on a dash does.
        let l = one_system(vec![
            (dashed.clone(), plain(TagKind::Marking)),
            (bx(5.0, 6.0, 2.0, 8.0), plain(TagKind::Marking)),
        ]);
        assert!(overlaps(&l, None).is_empty());
        let l = one_system(vec![
            (dashed, plain(TagKind::Marking)),
            (bx(1.0, 6.0, 2.0, 8.0), plain(TagKind::Marking)),
        ]);
        assert_eq!(overlaps(&l, None).len(), 1);
    }

    #[test]
    fn text_frames_count_as_rectangles() {
        let text = Item::Text {
            text: "12".into(),
            frame: Rect {
                x: 0.0,
                y: 0.0,
                width: 20.0,
                height: 10.0,
            },
            size: 8.0,
            align: crate::Align::Start,
            role: Role::Ink,
        };
        let l = one_system(vec![
            (text, plain(TagKind::Text)),
            (bx(15.0, 5.0, 10.0, 10.0), plain(TagKind::Marking)),
        ]);
        assert_eq!(overlaps(&l, None).len(), 1);
    }

    #[test]
    fn result_is_sorted_and_deterministic() {
        let items: Vec<_> = (0..6)
            .map(|i| (bx(i as f32 * 5.0, 0.0, 8.0, 8.0), plain(TagKind::Marking)))
            .collect();
        let l = one_system(items);
        let a = overlaps(&l, None);
        assert_eq!(a, overlaps(&l, None));
        let mut sorted = a.clone();
        sorted.sort_by_key(|o| (o.system, o.a.key(), o.b.key()));
        assert_eq!(a, sorted);
        // Only neighbours overlap: boxes 8 wide at a stride of 5.
        assert_eq!(a.len(), 5);
    }
}

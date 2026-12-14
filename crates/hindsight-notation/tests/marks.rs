//! `draw_marks`: one test per scenario and edge case.
//!
//! Marks are drawn on layouts with reserved room at 1000 px, the report views' setting. What a
//! shape looks like is read from its geometry (vertices, extremes), never from its role.
mod support;

use hindsight_notation::check::overlaps;
use hindsight_notation::{
    AboveShape, BelowShape, HeadShape, Item, JumpEnd, Layout, Mark, MarkLayer, Point, Rect, Role,
    TagKind, draw_marks,
};
use support::*;

/// A fixture and its layout at 1000 px with reserved room.
fn room_layout(name: &str) -> (std::sync::Arc<Loaded>, Layout) {
    let loaded = notation_of(name);
    let layout = loaded.layout(&request(1000.0, true));
    (loaded, layout)
}

/// The note id of the first head (not a tied continuation) of a fixture satisfying `pred`.
fn find_head(loaded: &Loaded, pred: impl Fn(&hindsight_core::NoteHead) -> bool) -> String {
    loaded
        .notation
        .measures
        .iter()
        .flat_map(|m| &m.elements)
        .flat_map(|e| &e.heads)
        .find(|h| !h.continuation && pred(h))
        .unwrap_or_else(|| panic!("{}: no such head", loaded.name))
        .note_id
        .clone()
}

/// An `Above` mark at tier `t`.
fn above(id: &str, shape: AboveShape, t: u8, role: Role) -> Mark {
    Mark::Above {
        note_id: id.into(),
        shape,
        tier: tier(t),
        role,
    }
}

/// A `Below` mark at tier `t`.
fn below(id: &str, shape: BelowShape, t: u8, role: Role) -> Mark {
    Mark::Below {
        note_id: id.into(),
        shape,
        tier: tier(t),
        role,
    }
}

/// The layer's items of the system holding `id`.
fn items_at<'a>(layout: &Layout, layer: &'a MarkLayer, id: &str) -> &'a [Item] {
    &layer.systems[layout.note(id).expect("entry").system_index]
}

/// Vertices of a filled shape.
fn vertices(item: &Item) -> Vec<Point> {
    match item {
        Item::Fill { path, .. } | Item::Stroke { path, .. } => path_points(path),
        other => panic!("not a path: {other:?}"),
    }
}

/// The first filled shape among `items`.
fn fill_of(items: &[Item]) -> &Item {
    items
        .iter()
        .find(|i| matches!(i, Item::Fill { .. }))
        .expect("a filled shape")
}

/// How many distinct vertices lie at the minimum and at the maximum of one axis.
fn extremes(pts: &[Point], axis: fn(&Point) -> f32) -> (usize, usize) {
    let lo = pts.iter().map(axis).fold(f32::INFINITY, f32::min);
    let hi = pts.iter().map(axis).fold(f32::NEG_INFINITY, f32::max);
    let mut seen: Vec<(i32, i32)> = Vec::new();
    let (mut at_lo, mut at_hi) = (0, 0);
    for p in pts {
        let key = ((p.x * 100.0).round() as i32, (p.y * 100.0).round() as i32);
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        if (axis(p) - lo).abs() < 0.01 {
            at_lo += 1;
        }
        if (axis(p) - hi).abs() < 0.01 {
            at_hi += 1;
        }
    }
    (at_lo, at_hi)
}

/// The x of a point, as an axis for [`extremes`].
fn x_of(p: &Point) -> f32 {
    p.x
}

/// The y of a point, as an axis for [`extremes`].
fn y_of(p: &Point) -> f32 {
    p.y
}

/// Notation items of the system whose box overlaps `r`, other than the kinds in `except`.
fn notation_overlapping(layout: &Layout, sys: usize, r: &Rect, except: &[TagKind]) -> Vec<String> {
    tagged(&layout.systems[sys])
        .filter(|(_, t)| !except.contains(&t.kind))
        .filter(|(i, _)| item_bounds(i).is_some_and(|b| rects_overlap(&b, r, 0.05)))
        .map(|(i, t)| format!("{:?} {:?}", t.kind, item_bounds(i)))
        .collect()
}

/// The vertical extent of a polygon between two x values.
fn polygon_y_over(poly: &[Point], x0: f32, x1: f32) -> Option<(f32, f32)> {
    let mut ys = Vec::new();
    for (k, p) in poly.iter().enumerate() {
        if p.x >= x0 && p.x <= x1 {
            ys.push(p.y);
        }
        let q = poly[(k + 1) % poly.len()];
        for x in [x0, x1] {
            if (p.x - x) * (q.x - x) < 0.0 {
                let t = (x - p.x) / (q.x - p.x);
                ys.push(p.y + t * (q.y - p.y));
            }
        }
    }
    let lo = ys.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = ys.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    (!ys.is_empty()).then_some((lo, hi))
}

// ---- triangles, chevrons and rings ---------------------------------------------------------

/// An `Above` triangle sits above the note's fingering and string marks, and points
/// up or down by its shape.
#[test]
fn an_above_triangle_sits_above_fingering_and_string_marks_and_points_by_shape() {
    let (loaded, layout) = room_layout("markings");
    let id = find_head(&loaded, |h| h.string.is_some() && h.fingering.is_some());
    let e = layout.note(&id).unwrap();
    let ss = layout.staff_space;

    for (shape, apex_is_top) in [
        (AboveShape::TriangleUp, true),
        (AboveShape::TriangleDown, false),
    ] {
        let layer = draw_marks(&layout, &[above(&id, shape, 4, Role::Attention)]);
        let items = items_at(&layout, &layer, &id);
        let tri = fill_of(items);
        let b = item_bounds(tri).unwrap();
        assert_eq!(
            (layer.skipped, layer.superseded, layer.overflowed),
            (0, 0, 0)
        );
        // tier-4 triangle: 1.2 x 1.0 staff spaces
        assert!(
            (b.width - 1.2 * ss).abs() < 0.05 * ss && (b.height - ss).abs() < 0.05 * ss,
            "{b:?}"
        );

        // above the note's markings and head
        let marks: Vec<Rect> = tagged(&layout.systems[e.system_index])
            .filter(|(_, t)| t.kind == TagKind::Marking)
            .filter_map(|(i, _)| item_bounds(i))
            .filter(|m| e.hit.x <= center(m).x && center(m).x < right(&e.hit))
            .collect();
        assert!(
            marks.len() >= 2,
            "the note has a string and a fingering mark"
        );
        for m in &marks {
            assert!(
                bottom(&b) <= m.y + 0.01,
                "triangle {b:?} not above marking {m:?}"
            );
        }
        assert!(bottom(&b) <= e.head.y + 0.01);
        assert!(notation_overlapping(&layout, e.system_index, &b, &[]).is_empty());

        // pointing: one vertex at the top and two at the bottom for up, the reverse for down
        let (at_top, at_bottom) = extremes(&vertices(tri), y_of);
        let (apex, base) = if apex_is_top {
            (at_top, at_bottom)
        } else {
            (at_bottom, at_top)
        };
        assert_eq!(
            (apex, base),
            (1, 2),
            "{shape:?}: vertices {:?}",
            vertices(tri)
        );
    }
}

/// A `Below` chevron sits below the stem and beam, pointing left or right.
#[test]
fn a_below_chevron_sits_below_the_stem_and_beam_and_points_left_or_right() {
    // stems on a plain note
    let (loaded, layout) = room_layout("markings");
    let id = find_head(&loaded, |_| true);
    let e = layout.note(&id).unwrap();
    for (shape, apex_is_left) in [
        (BelowShape::ChevronLeft, true),
        (BelowShape::ChevronRight, false),
    ] {
        let layer = draw_marks(&layout, &[below(&id, shape, 4, Role::Late)]);
        let items = items_at(&layout, &layer, &id);
        let b = items_bounds(items);
        let ss = layout.staff_space;
        assert!(
            (b.width - ss).abs() < 0.05 * ss && (b.height - 1.2 * ss).abs() < 0.05 * ss,
            "{b:?}"
        );
        assert!(b.y >= bottom(&e.head) - 0.01);
        for (item, tag) in tagged(&layout.systems[e.system_index]) {
            if let Some(ib) = item_bounds(item)
                && rects_overlap(
                    &Rect {
                        y: 0.0,
                        height: 1.0e6,
                        ..b
                    },
                    &ib,
                    0.05,
                )
            {
                assert!(
                    b.y >= bottom(&ib) - 0.01,
                    "chevron {b:?} not below {:?} {ib:?}",
                    tag.kind
                );
            }
        }
        let (at_left, at_right) = extremes(&vertices(fill_of(items)), x_of);
        let (apex, base) = if apex_is_left {
            (at_left, at_right)
        } else {
            (at_right, at_left)
        };
        // the band's two arms each end in two corners at the open side
        assert_eq!((apex, base), (1, 4), "{shape:?}");
    }

    // under a beam
    let (loaded, layout) = room_layout("beams");
    let first_beamed = loaded
        .notation
        .measures
        .iter()
        .flat_map(|m| &m.elements)
        .find(|e| !e.beams.is_empty() && e.heads.len() == 1)
        .expect("a beamed note")
        .heads[0]
        .note_id
        .clone();
    let e = layout.note(&first_beamed).unwrap();
    let layer = draw_marks(
        &layout,
        &[below(
            &first_beamed,
            BelowShape::ChevronRight,
            4,
            Role::Late,
        )],
    );
    let b = items_bounds(items_at(&layout, &layer, &first_beamed));
    for (item, tag) in tagged(&layout.systems[e.system_index]) {
        if tag.kind != TagKind::Beam {
            continue;
        }
        if let Item::Fill { path, .. } = item
            && let Some((_, max_y)) = polygon_y_over(&path_points(path), b.x, right(&b))
        {
            assert!(
                b.y >= max_y - 0.01,
                "chevron {b:?} not below the beam (ends at y {max_y})"
            );
        }
    }
    assert!(overlaps(&layout, Some(&layer)).is_empty());
}

/// Tiers 1 to 4 are 0.4, 0.6, 0.8 and 1.0 of the tier-4 bounds, in both dimensions.
#[test]
fn tier_bounds_are_04_06_08_and_10_of_tier_4() {
    let (loaded, layout) = room_layout("markings");
    let id = find_head(&loaded, |_| true);
    let size_of = |m: Mark| {
        let layer = draw_marks(&layout, &[m]);
        let b = items_bounds(items_at(&layout, &layer, &id));
        (b.width, b.height)
    };
    for kind in 0..2 {
        let make = |t: u8| {
            if kind == 0 {
                above(&id, AboveShape::TriangleUp, t, Role::Early)
            } else {
                below(&id, BelowShape::ChevronLeft, t, Role::Early)
            }
        };
        let full = size_of(make(4));
        for (t, scale) in [(1, 0.4), (2, 0.6), (3, 0.8), (4, 1.0)] {
            let (w, h) = size_of(make(t));
            assert!(
                (w / full.0 - scale).abs() < 0.02,
                "kind {kind} tier {t}: width {w} of {}",
                full.0
            );
            assert!(
                (h / full.1 - scale).abs() < 0.02,
                "kind {kind} tier {t}: height {h} of {}",
                full.1
            );
        }
    }
}

/// A ring's bounds contain the head and its accidental; a dashed ring has a dash.
#[test]
fn a_ring_contains_the_head_and_its_accidental_and_a_dashed_ring_has_a_dash() {
    let (loaded, layout) = room_layout("accidentals");
    let id = find_head(&loaded, |h| h.accidental.is_some());
    let e = layout.note(&id).unwrap();
    let ss = layout.staff_space;
    // the head's own accidental: the nearest accidental glyph left of the head, at its height
    let acc = tagged(&layout.systems[e.system_index])
        .filter(|(_, t)| t.kind == TagKind::Accidental)
        .filter_map(|(i, _)| item_bounds(i))
        .filter(|b| right(b) <= e.head.x + 0.01 && b.x > e.head.x - 3.0 * ss)
        .filter(|b| (center(b).y - center(&e.head).y).abs() < 1.2 * ss)
        .max_by(|a, b| right(a).partial_cmp(&right(b)).unwrap())
        .expect("the head has an accidental");

    let ring = draw_marks(
        &layout,
        &[Mark::Head {
            note_id: id.clone(),
            shape: HeadShape::Ring,
            role: Role::Flat,
        }],
    );
    let items = items_at(&layout, &ring, &id);
    assert!(
        items
            .iter()
            .all(|i| matches!(i, Item::Stroke { dash: None, .. })),
        "{items:?}"
    );
    let rb = items_bounds(items);
    assert!(
        rect_contains_rect(&rb, &e.head, 0.01),
        "ring {rb:?} head {:?}",
        e.head
    );
    assert!(
        rect_contains_rect(&rb, &acc, 0.01),
        "ring {rb:?} accidental {acc:?}"
    );

    let dashed = draw_marks(
        &layout,
        &[Mark::Head {
            note_id: id.clone(),
            shape: HeadShape::DashedRing,
            role: Role::Flat,
        }],
    );
    let items = items_at(&layout, &dashed, &id);
    assert!(
        items
            .iter()
            .any(|i| matches!(i, Item::Stroke { dash: Some(d), .. } if *d > 0.0)),
        "a dashed ring has a dash: {items:?}"
    );
    assert!(rect_contains_rect(&items_bounds(items), &e.head, 0.01));
}

// ---- "+" -----------------------------------------------------------------------------------

/// `times` "+" marks after a note, or before the first note for `None`.
fn plus_after(id: Option<&str>, times: usize) -> Vec<Mark> {
    (0..times)
        .map(|_| Mark::After {
            note_id: id.map(str::to_string),
            role: Role::Late,
        })
        .collect()
}

/// Items grouped into signs: clusters whose x ranges overlap, left to right.
fn clusters(items: &[Item]) -> Vec<Rect> {
    let mut rects: Vec<Rect> = items.iter().filter_map(item_bounds).collect();
    rects.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
    let mut out: Vec<Rect> = Vec::new();
    for r in rects {
        match out.last_mut() {
            Some(last) if r.x < right(last) - 0.01 => *last = last.union(&r),
            _ => out.push(r),
        }
    }
    out
}

/// A "+" sits at the top staff line halfway to the next column; with
/// no note before the first note it sits before it; several for one note are evenly spaced.
#[test]
fn a_plus_sits_at_the_top_staff_line_halfway_to_the_next_column() {
    let (_, layout) = room_layout("scale_g_major");
    let ss = layout.staff_space;
    let notes: Vec<_> = layout.notes().collect();
    let (a, b) = (notes[1], notes[2]);
    assert_eq!(a.system_index, b.system_index);
    let top = layout.systems[a.system_index].staff_top;

    let layer = draw_marks(&layout, &plus_after(Some(&a.note_id), 1));
    let signs = clusters(&layer.systems[a.system_index]);
    assert_eq!(signs.len(), 1);
    let c = center(&signs[0]);
    assert!(
        (c.y - top).abs() < 0.35 * ss,
        "plus at y {}, top line {top}",
        c.y
    );
    let halfway = (center(&a.head).x + center(&b.head).x) / 2.0;
    assert!(
        (c.x - halfway).abs() < 0.5 * ss,
        "plus at x {}, halfway {halfway}",
        c.x
    );
    assert!(signs[0].width <= 0.9 * ss + 0.05 && signs[0].height <= 0.9 * ss + 0.05);
    assert!(overlaps(&layout, Some(&layer)).is_empty());

    // before the first note
    let first = notes[0];
    let layer = draw_marks(&layout, &plus_after(None, 1));
    let signs = clusters(&layer.systems[first.system_index]);
    assert_eq!(signs.len(), 1);
    assert_eq!(layer.skipped, 0);
    assert!(
        right(&signs[0]) <= first.head.x + 0.01,
        "plus {:?} before head {:?}",
        signs[0],
        first.head
    );
    let start_right = tagged(&layout.systems[first.system_index])
        .filter(|(_, t)| matches!(t.kind, TagKind::Clef | TagKind::KeySig | TagKind::TimeSig))
        .filter_map(|(i, _)| item_bounds(i))
        .map(|r| right(&r))
        .fold(0.0, f32::max);
    assert!(
        signs[0].x >= start_right - 0.01,
        "plus {:?} over the system start",
        signs[0]
    );
    assert!((center(&signs[0]).y - layout.systems[first.system_index].staff_top).abs() < 0.35 * ss);

    // three for one note: evenly spaced, between the two columns. Reserved room is for one "+" at
    // full size, so take the widest gap of a fixture with long notes, where three fit unshrunk.
    let (_, layout) = room_layout("durations");
    let notes: Vec<_> = layout.notes().collect();
    let (a, b) = notes
        .windows(2)
        .filter(|w| w[0].system_index == w[1].system_index)
        .map(|w| (w[0], w[1]))
        .max_by(|(a, b), (c, d)| {
            (b.head.x - a.head.x)
                .partial_cmp(&(d.head.x - c.head.x))
                .unwrap()
        })
        .unwrap();
    assert!(b.head.x - a.head.x >= 6.0 * ss, "no wide gap in durations");
    let layer = draw_marks(&layout, &plus_after(Some(&a.note_id), 3));
    assert_eq!(layer.overflowed, 0);
    let signs = clusters(&layer.systems[a.system_index]);
    assert_eq!(signs.len(), 3, "{signs:?}");
    let gaps: Vec<f32> = signs
        .windows(2)
        .map(|w| center(&w[1]).x - center(&w[0]).x)
        .collect();
    assert!((gaps[0] - gaps[1]).abs() < 0.05 * ss, "gaps {gaps:?}");
    assert!(gaps[0] > 0.0);
    assert!(signs[0].x >= a.head.x && right(&signs[2]) <= right(&b.head) + 0.01);
    assert_eq!(
        layer.superseded, 0,
        "several \"+\" for one note are all drawn"
    );
}

// ---- jumps ---------------------------------------------------------------------------------

/// A jump mark.
fn jump(from: JumpEnd, to: JumpEnd, label: &str) -> Mark {
    Mark::Jump {
        from,
        to,
        label: label.into(),
        role: Role::Attention,
    }
}

/// Which way the arrow of a jump points (left = true) and where its tail is.
fn arrow(items: &[Item]) -> (bool, f32) {
    let head = fill_of(items);
    let (at_left, at_right) = extremes(&vertices(head), x_of);
    let points_left = match (at_left, at_right) {
        (1, n) if n >= 2 => true,
        (n, 1) if n >= 2 => false,
        other => panic!("no clear arrow head: {other:?} {:?}", vertices(head)),
    };
    let xs: Vec<f32> = items
        .iter()
        .filter_map(|i| match i {
            Item::Line { from, to, .. } => Some([from.x, to.x]),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(!xs.is_empty(), "an arrow has a shaft");
    // The arrow occupies `[start, start + 3 ss]` whichever way it points, so its left end is
    // where the jump starts.
    let tail = vertices(head)
        .iter()
        .map(|p| p.x)
        .chain(xs)
        .fold(f32::INFINITY, f32::min);
    (points_left, tail)
}

/// The index of the first system that has mark items.
fn first_item_system(layer: &MarkLayer) -> usize {
    layer
        .systems
        .iter()
        .position(|s| !s.is_empty())
        .expect("a mark was drawn")
}

/// A jump points back for an earlier or equal target and forward for a later one; a measure end
/// starts at the measure's start, a note end at the note.
#[test]
fn a_jump_points_back_or_forward_and_starts_at_its_measure_or_note() {
    // Wide enough for every measure of the scale in one system.
    let loaded = notation_of("scale_g_major");
    let layout = loaded.layout(&request(3000.0, true));
    assert!(loaded.notation.measures.len() >= 4);
    let one_system = layout.systems.len() == 1;
    assert!(one_system, "scale_g_major fits one system at 3000 px");
    let m = |i| JumpEnd::Measure(i);

    for (from, to, back) in [(3, 1, true), (1, 3, false), (2, 2, true)] {
        let layer = draw_marks(&layout, &[jump(m(from), m(to), "label")]);
        assert_eq!((layer.skipped, layer.overflowed), (0, 0));
        let items = &layer.systems[first_item_system(&layer)];
        let (points_left, tail) = arrow(items);
        assert_eq!(points_left, back, "jump from measure {from} to {to}");

        // the tail is at the start of the starting measure: after the last head before it,
        // before its first head
        let before = layout
            .notes()
            .filter(|e| e.measure_index < from)
            .map(|e| right(&e.head))
            .fold(0.0, f32::max);
        let first = layout
            .notes()
            .filter(|e| e.measure_index == from)
            .map(|e| e.head.x)
            .fold(f32::INFINITY, f32::min);
        assert!(
            before - 0.01 <= tail && tail <= first + 0.01,
            "tail at {tail}, measure {from} starts between {before} and {first}"
        );
        // label beside it
        assert!(
            items
                .iter()
                .any(|i| matches!(i, Item::Text { text, .. } if text == "label"))
        );
    }

    // a note end starts at the note, in its hit area
    let notes: Vec<_> = layout.notes().collect();
    let (from, to) = (notes[5], notes[1]);
    let layer = draw_marks(
        &layout,
        &[jump(
            JumpEnd::Note(from.note_id.clone()),
            JumpEnd::Note(to.note_id.clone()),
            "da capo",
        )],
    );
    let (points_left, tail) = arrow(&layer.systems[first_item_system(&layer)]);
    assert!(points_left);
    assert!(
        from.hit.x <= tail && tail <= right(&from.hit),
        "tail {tail} outside {:?}",
        from.hit
    );

    // a note to a later note in the same measure: forward
    let layer = draw_marks(
        &layout,
        &[jump(
            JumpEnd::Note(notes[1].note_id.clone()),
            JumpEnd::Note(notes[2].note_id.clone()),
            "x",
        )],
    );
    assert!(!arrow(&layer.systems[first_item_system(&layer)]).0);
}

/// A jump starting in an ending keeps clear of the ending brackets.
#[test]
fn a_jump_keeps_clear_of_ending_brackets_on_endings() {
    let (loaded, layout) = room_layout("endings");
    let starts: Vec<usize> = loaded
        .notation
        .measures
        .iter()
        .filter(|m| {
            [&m.barline_left, &m.barline_right]
                .iter()
                .any(|b| b.as_ref().and_then(|b| b.ending.as_ref()).is_some())
        })
        .map(|m| m.index)
        .collect();
    assert!(starts.len() >= 2);
    // Two jumps fit the two reserved lanes wherever they sit; more over one stretch would overflow.
    let last = *starts.last().unwrap();
    let marks = vec![
        jump(
            JumpEnd::Measure(starts[0]),
            JumpEnd::Measure(0),
            "da capo al segno",
        ),
        jump(
            JumpEnd::Measure(last),
            JumpEnd::Measure((last + 1).min(loaded.notation.measures.len() - 1)),
            "salta",
        ),
    ];
    let layer = draw_marks(&layout, &marks);
    assert_eq!((layer.skipped, layer.overflowed), (0, 0));
    for (si, items) in layer.systems.iter().enumerate() {
        for item in items {
            let Some(b) = item_bounds(item) else { continue };
            let hit =
                notation_overlapping(&layout, si, &b, &[TagKind::StaffLine, TagKind::Barline]);
            assert!(
                hit.is_empty(),
                "system {si}: mark item {b:?} overlaps {hit:?}"
            );
        }
    }
    assert!(overlaps(&layout, Some(&layer)).is_empty());
}

// ---- purity and unknown targets ------------------------------------------------------------

/// The layout is equal before and after `draw_marks`, and equal
/// between two layouts of the same request.
#[test]
fn the_layout_is_unchanged_by_marks_and_equal_between_two_layouts() {
    for name in ["endings", "dense_marks"] {
        let loaded = notation_of(name);
        let req = request(1000.0, true);
        let layout = loaded.layout(&req);
        let before = layout.clone();
        let marks = marks_every_kind(&layout, tier(4), true);
        let layer = draw_marks(&layout, &marks);
        assert!(layer.systems.iter().any(|s| !s.is_empty()));
        assert!(layout == before, "{name}: draw_marks changed the layout");
        assert!(
            loaded.layout(&req) == before,
            "{name}: two layouts of one request differ"
        );
        // and the same marks give the same layer
        assert!(
            draw_marks(&layout, &marks) == layer,
            "{name}: draw_marks is not repeatable"
        );
    }
}

/// Marks naming an unknown note or measure are skipped and counted; the
/// rest are drawn.
#[test]
fn marks_naming_an_unknown_note_or_measure_are_skipped_and_counted() {
    let (_, layout) = room_layout("scale_g_major");
    let ids = entry_ids(&layout);
    let good = vec![
        above(&ids[0], AboveShape::TriangleUp, 3, Role::Sharp),
        below(&ids[1], BelowShape::ChevronLeft, 2, Role::Flat),
        Mark::Head {
            note_id: ids[2].clone(),
            shape: HeadShape::Ring,
            role: Role::Early,
        },
        Mark::After {
            note_id: Some(ids[3].clone()),
            role: Role::Late,
        },
        Mark::After {
            note_id: None,
            role: Role::Late,
        },
        jump(JumpEnd::Measure(1), JumpEnd::Measure(0), "ok"),
    ];
    let bad = vec![
        above("no-such-note", AboveShape::TriangleDown, 4, Role::Sharp),
        below("", BelowShape::ChevronRight, 1, Role::Flat),
        Mark::Head {
            note_id: "m99-v1-n1".into(),
            shape: HeadShape::DashedRing,
            role: Role::Early,
        },
        Mark::After {
            note_id: Some("nope".into()),
            role: Role::Late,
        },
        jump(
            JumpEnd::Measure(9999),
            JumpEnd::Measure(0),
            "from unknown measure",
        ),
        jump(
            JumpEnd::Measure(0),
            JumpEnd::Measure(layout.systems.last().unwrap().measures.end),
            "to the end",
        ),
        jump(
            JumpEnd::Note("nope".into()),
            JumpEnd::Measure(0),
            "from unknown note",
        ),
        jump(
            JumpEnd::Measure(0),
            JumpEnd::Note("nope".into()),
            "to unknown note",
        ),
    ];
    let clean = draw_marks(&layout, &good);
    assert_eq!(clean.skipped, 0);
    assert!(clean.systems[0].len() >= good.len());

    let mut all = good.clone();
    all.splice(2..2, bad.clone());
    let mixed = draw_marks(&layout, &all);
    assert_eq!(mixed.skipped, bad.len());
    assert_eq!(mixed.superseded, 0);
    assert_eq!(
        mixed.systems, clean.systems,
        "the rest is drawn as if the others were absent"
    );

    let only_bad = draw_marks(&layout, &bad);
    assert_eq!(only_bad.skipped, bad.len());
    assert!(only_bad.systems.iter().all(Vec::is_empty));
}

// ---- superseding, roles and layers ---------------------------------------------------------

/// Several above, below or head marks for one note: the last is drawn and the
/// others are counted.
#[test]
fn several_marks_for_one_place_draw_the_last_and_count_the_others_as_superseded() {
    let (_, layout) = room_layout("scale_g_major");
    let ids = entry_ids(&layout);
    let id = &ids[2];
    let other = &ids[3];

    let sets: [(Vec<Mark>, Mark); 3] = [
        (
            vec![
                above(id, AboveShape::TriangleUp, 4, Role::Sharp),
                above(id, AboveShape::TriangleDown, 2, Role::Flat),
                above(id, AboveShape::TriangleUp, 3, Role::Late),
            ],
            above(id, AboveShape::TriangleUp, 3, Role::Late),
        ),
        (
            vec![
                below(id, BelowShape::ChevronLeft, 4, Role::Sharp),
                below(id, BelowShape::ChevronRight, 1, Role::Flat),
                below(id, BelowShape::ChevronRight, 3, Role::Late),
            ],
            below(id, BelowShape::ChevronRight, 3, Role::Late),
        ),
        (
            vec![
                Mark::Head {
                    note_id: id.clone(),
                    shape: HeadShape::Ring,
                    role: Role::Sharp,
                },
                Mark::Head {
                    note_id: id.clone(),
                    shape: HeadShape::DashedRing,
                    role: Role::Late,
                },
                Mark::Head {
                    note_id: id.clone(),
                    shape: HeadShape::Ring,
                    role: Role::Flat,
                },
            ],
            Mark::Head {
                note_id: id.clone(),
                shape: HeadShape::Ring,
                role: Role::Flat,
            },
        ),
    ];
    for (several, last) in sets {
        let layer = draw_marks(&layout, &several);
        assert_eq!(layer.superseded, 2, "{several:?}");
        assert_eq!(layer.skipped, 0);
        let alone = draw_marks(&layout, &[last]);
        assert_eq!(layer.systems, alone.systems, "only the last mark is drawn");
    }

    // different places and different notes are not superseded
    let layer = draw_marks(
        &layout,
        &[
            above(id, AboveShape::TriangleUp, 4, Role::Sharp),
            below(id, BelowShape::ChevronLeft, 4, Role::Sharp),
            Mark::Head {
                note_id: id.clone(),
                shape: HeadShape::Ring,
                role: Role::Sharp,
            },
            above(other, AboveShape::TriangleUp, 4, Role::Sharp),
        ],
    );
    assert_eq!(layer.superseded, 0);
}

/// All roles, for the role test.
const ROLES: [Role; 6] = [
    Role::Ink,
    Role::Sharp,
    Role::Flat,
    Role::Early,
    Role::Late,
    Role::Attention,
];

/// The role of an item.
fn role_of(item: &Item) -> Role {
    match item {
        Item::Glyph { role, .. }
        | Item::Line { role, .. }
        | Item::Fill { role, .. }
        | Item::Stroke { role, .. }
        | Item::Text { role, .. } => *role,
    }
}

/// A shape's geometry with the role blanked out, for comparison.
fn geometry(items: &[Item]) -> Vec<String> {
    items
        .iter()
        .map(|i| {
            let mut s = format!("{i:?}");
            for r in ROLES {
                s = s.replace(&format!("role: {r:?}"), "role: _");
            }
            s
        })
        .collect()
}

/// Every mark item has the role it was given, and shapes of opposite
/// directions differ in geometry, not only in role.
#[test]
fn mark_items_keep_their_role_and_opposite_shapes_differ_in_geometry() {
    let (_, layout) = room_layout("scale_g_major");
    let ids = entry_ids(&layout);
    for role in ROLES {
        let marks = vec![
            above(&ids[0], AboveShape::TriangleUp, 4, role),
            below(&ids[1], BelowShape::ChevronLeft, 4, role),
            Mark::Head {
                note_id: ids[2].clone(),
                shape: HeadShape::Ring,
                role,
            },
            Mark::Head {
                note_id: ids[3].clone(),
                shape: HeadShape::DashedRing,
                role,
            },
            Mark::After {
                note_id: Some(ids[4].clone()),
                role,
            },
            jump(JumpEnd::Measure(2), JumpEnd::Measure(0), "x"),
            Mark::Jump {
                from: JumpEnd::Measure(1),
                to: JumpEnd::Measure(3),
                label: "y".into(),
                role,
            },
        ];
        let layer = draw_marks(&layout, &marks);
        let count: usize = layer.systems.iter().map(Vec::len).sum();
        assert!(count >= marks.len());
        let own = draw_marks(&layout, &marks[..5]);
        for item in own.systems.iter().flatten() {
            assert_eq!(role_of(item), role);
        }
    }

    let id = &ids[0];
    let up = draw_marks(
        &layout,
        &[above(id, AboveShape::TriangleUp, 4, Role::Attention)],
    );
    let down = draw_marks(
        &layout,
        &[above(id, AboveShape::TriangleDown, 4, Role::Attention)],
    );
    assert_ne!(geometry(&up.systems[0]), geometry(&down.systems[0]));
    let left = draw_marks(
        &layout,
        &[below(id, BelowShape::ChevronLeft, 4, Role::Attention)],
    );
    let right_ = draw_marks(
        &layout,
        &[below(id, BelowShape::ChevronRight, 4, Role::Attention)],
    );
    assert_ne!(geometry(&left.systems[0]), geometry(&right_.systems[0]));
    // forward and back arrows
    let back = draw_marks(
        &layout,
        &[jump(JumpEnd::Measure(3), JumpEnd::Measure(1), "j")],
    );
    let forward = draw_marks(
        &layout,
        &[jump(JumpEnd::Measure(1), JumpEnd::Measure(3), "j")],
    );
    assert_ne!(geometry(&back.systems[0]), geometry(&forward.systems[0]));
    // ring and dashed ring
    let ring = draw_marks(
        &layout,
        &[Mark::Head {
            note_id: id.clone(),
            shape: HeadShape::Ring,
            role: Role::Late,
        }],
    );
    let dashed = draw_marks(
        &layout,
        &[Mark::Head {
            note_id: id.clone(),
            shape: HeadShape::DashedRing,
            role: Role::Late,
        }],
    );
    assert_ne!(geometry(&ring.systems[0]), geometry(&dashed.systems[0]));
}

/// The mark layer has one item list per layout system, and a mark's items go to the system of
/// its note.
#[test]
fn the_mark_layer_has_one_item_list_per_system() {
    let loaded = notation_of("endings");
    for w in WIDTHS {
        let layout = loaded.layout(&request(w, true));
        assert!(
            layout.systems.len() > 1,
            "endings has several systems at {w} px"
        );
        let empty = draw_marks(&layout, &[]);
        assert_eq!(empty.systems.len(), layout.systems.len());
        assert!(empty.systems.iter().all(Vec::is_empty));
        assert_eq!(
            (empty.skipped, empty.superseded, empty.overflowed),
            (0, 0, 0)
        );

        let all = draw_marks(&layout, &marks_every_kind(&layout, tier(2), false));
        assert_eq!(all.systems.len(), layout.systems.len());
        assert!(all.systems.iter().all(|s| !s.is_empty()));

        // a mark for a note in the last system draws only there
        let last = layout.systems.len() - 1;
        let id = layout.systems[last].notes[0].note_id.clone();
        let layer = draw_marks(
            &layout,
            &[above(&id, AboveShape::TriangleUp, 4, Role::Late)],
        );
        for (i, items) in layer.systems.iter().enumerate() {
            assert_eq!(!items.is_empty(), i == last, "system {i}");
        }
    }
}

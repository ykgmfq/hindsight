//! Mark placement.
//!
//! Everything is placed in system-local staff spaces (x from the system's left edge, top staff
//! line at y = 0, y down) and converted to logical px once at the end. Items are built in the
//! order: rings, above/below stacks, "+" groups, jumps. Nothing is ever changed in the layout.

use crate::geom::{PathCmd, Point, Rect, ellipse_path};
use crate::items::{ItemTag, SysBuilder, TagKind, scale_item};
use crate::layout::text::{FRAME_HEIGHT_EM, estimate_width, text_item};
use crate::layout::{MeasurePrivate, NotePrivate, SysPrivate};
use crate::{
    AboveShape, Align, BelowShape, HeadShape, Item, JumpEnd, Layout, Mark, MarkLayer, Role,
};
use hindsight_core::Rational;
use std::collections::HashMap;

/// Gap to anything else.
const GAP: f32 = 0.3;
/// Tier-4 triangle, chevron and "+" sizes.
const TRI_W: f32 = 1.2;
const TRI_H: f32 = 1.0;
const CHEV_W: f32 = 1.0;
const CHEV_H: f32 = 1.2;
const PLUS_SIZE: f32 = 0.9;
/// Arm thickness of the "+", as a fraction of its size.
const PLUS_ARM: f32 = 1.0 / 3.0;
/// Vertical thickness of a chevron's arms, as a fraction of its height.
const CHEV_ARM: f32 = 0.35;
/// Smallest scale a "+" shrinks to.
const MIN_PLUS_SCALE: f32 = 0.5;
/// Ring padding and stroke. Padding plus half the stroke equals [`GAP`], so a ring never reaches
/// into the gap of an above or below mark of the same note.
pub(crate) const RING_PAD: f32 = 0.25;
const RING_THICKNESS: f32 = 0.1;
const DASH: f32 = 0.4;
const RING_CLEAR: f32 = 0.01;
/// Half a ring's stroke plus the clearance `draw_marks` keeps; the room `layout` reserves around a ring.
pub(crate) const RING_HALF: f32 = RING_THICKNESS / 2.0 + RING_CLEAR;
/// Room `layout` reserves per head above (a tier-4 triangle) and below (a tier-4 chevron), each with its gap.
pub(crate) const RESERVE_ABOVE: f32 = TRI_H + GAP;
pub(crate) const RESERVE_BELOW: f32 = CHEV_H + GAP;
/// Jump arrow.
const ARROW_LEN: f32 = 3.0;
const ARROW_HEAD_LEN: f32 = 0.8;
const ARROW_HEAD_HALF: f32 = 0.4;
const SHAFT_THICKNESS: f32 = 0.15;
const LABEL_SIZE: f32 = 1.2;
/// Lanes above the room before a jump counts as overflowing.
const JUMP_LANES: usize = 2;
/// Float slack for room checks.
const EPS: f32 = 1e-3;
/// Slack around a barline when looking for one inside a "+".
const BARLINE_PAD: f32 = 0.1;

/// Places `marks` on `layout` without changing it, and never panics.
/// Cost is linear in the number of marks: jump lanes and ring avoidance scan only the jumps and
/// rings of one system.
pub fn draw_marks(layout: &Layout, marks: &[Mark]) -> MarkLayer {
    let n = layout.systems.len();
    let mut cx = Ctx {
        layout,
        out: vec![SysBuilder::default(); n],
        rings: vec![Vec::new(); n],
        top_used: vec![0.0; n],
        skipped: 0,
        superseded: 0,
        overflowed: 0,
    };
    cx.run(marks);
    cx.finish()
}

/// A slot on a note; a later mark in the same slot of the same note supersedes an earlier one.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Place {
    Above,
    Below,
    Head,
}

/// Shape of a mark in a stack above or below a column.
#[derive(Clone, Copy)]
enum StackShape {
    Tri { up: bool },
    Chev { left: bool },
}

/// A triangle or chevron waiting to be stacked; `idx` is its position in the request, which
/// keeps the stacking order stable.
struct Stacked<'a> {
    idx: usize,
    note: &'a NotePrivate,
    shape: StackShape,
    scale: f32,
    role: Role,
}

/// The marks stacked on one side of one column.
struct Bucket<'a> {
    sys: usize,
    column: usize,
    above: bool,
    marks: Vec<Stacked<'a>>,
}

/// The "+" marks that share one gap, with their roles in request order.
struct PlusGroup {
    sys: usize,
    gap: (f32, f32),
    roles: Vec<Role>,
}

/// A jump with its start position and direction resolved; `left` means the arrow points left.
struct JumpReq<'a> {
    sys: usize,
    x: f32,
    left: bool,
    label: &'a str,
    role: Role,
}

/// One end of a jump.
struct End {
    sys: usize,
    x: f32,
    measure: usize,
    offset: Rational,
}

/// Outer bounds of a placed ring, system-local.
#[derive(Clone, Copy)]
struct RingBox {
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
}

/// State of one `draw_marks` call.
struct Ctx<'a> {
    layout: &'a Layout,
    out: Vec<SysBuilder>,
    rings: Vec<Vec<RingBox>>,
    /// Topmost local y of any mark placed above the notation, per system.
    top_used: Vec<f32>,
    skipped: usize,
    superseded: usize,
    overflowed: usize,
}

/// The tag of an item that belongs to a mark but to no note.
fn mark_tag() -> ItemTag {
    ItemTag::new(TagKind::Mark)
}

/// Shorthand for building a [`Point`].
fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

/// A closed path through `points`.
fn polygon(points: &[Point]) -> Vec<PathCmd> {
    let mut path = Vec::with_capacity(points.len() + 1);
    for (i, p) in points.iter().enumerate() {
        path.push(if i == 0 {
            PathCmd::MoveTo(*p)
        } else {
            PathCmd::LineTo(*p)
        });
    }
    path.push(PathCmd::Close);
    path
}

/// Triangle in the box `[cx - w/2, cx + w/2] x [y0, y0 + h]`.
fn triangle_path(cx: f32, y0: f32, scale: f32, up: bool) -> Vec<PathCmd> {
    let (hw, h) = (TRI_W * scale / 2.0, TRI_H * scale);
    if up {
        polygon(&[pt(cx, y0), pt(cx + hw, y0 + h), pt(cx - hw, y0 + h)])
    } else {
        polygon(&[pt(cx - hw, y0), pt(cx + hw, y0), pt(cx, y0 + h)])
    }
}

/// Chevron (a bent band) in the box `[cx - w/2, cx + w/2] x [y0, y0 + h]`.
fn chevron_path(cx: f32, y0: f32, scale: f32, left: bool) -> Vec<PathCmd> {
    let (w, h) = (CHEV_W * scale, CHEV_H * scale);
    let (ym, arm) = (y0 + h / 2.0, h * CHEV_ARM);
    // Horizontal depth of the inner tip, from the arms' slope.
    let inner = arm * w / (h / 2.0);
    // Points for a chevron pointing left in x measured from the tip.
    let local = [
        (0.0, ym),
        (w, y0),
        (w, y0 + arm),
        (inner, ym),
        (w, y0 + h - arm),
        (w, y0 + h),
    ];
    let pts: Vec<Point> = local
        .iter()
        .map(|&(dx, y)| {
            if left {
                pt(cx - w / 2.0 + dx, y)
            } else {
                pt(cx + w / 2.0 - dx, y)
            }
        })
        .collect();
    polygon(&pts)
}

/// Plus-shaped polygon centred on (`cx`, `cy`).
fn plus_path(cx: f32, cy: f32, scale: f32) -> Vec<PathCmd> {
    let q = PLUS_SIZE * scale / 2.0;
    let t = PLUS_SIZE * scale * PLUS_ARM / 2.0;
    polygon(&[
        pt(cx - t, cy - q),
        pt(cx + t, cy - q),
        pt(cx + t, cy - t),
        pt(cx + q, cy - t),
        pt(cx + q, cy + t),
        pt(cx + t, cy + t),
        pt(cx + t, cy + q),
        pt(cx - t, cy + q),
        pt(cx - t, cy + t),
        pt(cx - q, cy + t),
        pt(cx - q, cy - t),
        pt(cx - t, cy - t),
    ])
}

/// Width and height of a stacked mark.
fn stack_size(shape: StackShape, scale: f32) -> (f32, f32) {
    match shape {
        StackShape::Tri { .. } => (TRI_W * scale, TRI_H * scale),
        StackShape::Chev { .. } => (CHEV_W * scale, CHEV_H * scale),
    }
}

/// Whether all four numbers of `r` are finite.
fn finite_rect(r: &Rect) -> bool {
    r.x.is_finite() && r.y.is_finite() && r.width.is_finite() && r.height.is_finite()
}

/// A barline (a measure's right edge) lies within `[x0, x1]`.
fn barline_in(sp: &SysPrivate, x0: f32, x1: f32) -> bool {
    let k = sp.measures.partition_point(|m| m.x1 < x0 - BARLINE_PAD);
    sp.measures.get(k).is_some_and(|m| m.x1 <= x1 + BARLINE_PAD)
}

impl<'a> Ctx<'a> {
    /// The private data of system `s`, if usable.
    fn sys(&self, s: usize) -> Option<&'a SysPrivate> {
        let layout = self.layout;
        let sp = layout.private.systems.get(s)?;
        (s < layout.systems.len()
            && sp.staff_space.is_finite()
            && sp.staff_space > 0.0
            && sp.origin_y.is_finite())
        .then_some(sp)
    }

    /// A drawn note by id, with its system index.
    fn note(&self, id: &str) -> Option<(usize, &'a NotePrivate)> {
        let &(s, i) = self.layout.private.index.get(id)?;
        let sp = self.sys(s)?;
        let np = sp.notes.get(i)?;
        (np.cx.is_finite() && np.column < sp.columns.len()).then_some((s, np))
    }

    /// The system and private data of a measure.
    fn measure(&self, index: usize) -> Option<(usize, &'a MeasurePrivate)> {
        let layout = self.layout;
        let s = layout.systems.partition_point(|y| y.measures.end <= index);
        if !layout.systems.get(s)?.measures.contains(&index) {
            return None;
        }
        let sp = self.sys(s)?;
        let k = sp.measures.partition_point(|m| m.index < index);
        let m = sp.measures.get(k)?;
        (m.index == index && m.x0.is_finite()).then_some((s, m))
    }

    /// Where one end of a jump lies, or `None` if its note or measure is unknown.
    fn end(&self, e: &JumpEnd) -> Option<End> {
        match e {
            JumpEnd::Note(id) => {
                let (sys, np) = self.note(id)?;
                let col = &self.sys(sys)?.columns[np.column];
                Some(End {
                    sys,
                    x: if col.x0.is_finite() { col.x0 } else { np.cx },
                    measure: np.measure_index,
                    offset: np.offset,
                })
            }
            JumpEnd::Measure(i) => {
                let (sys, m) = self.measure(*i)?;
                Some(End {
                    sys,
                    x: m.x0,
                    measure: m.index,
                    offset: Rational::new(0, 1),
                })
            }
        }
    }

    /// Adds an item with the plain mark tag to system `s`.
    fn put(&mut self, s: usize, item: Item) {
        self.out[s].push(item, mark_tag());
    }

    /// Records that something was placed as high as `y` above the notation of system `s`.
    fn note_top(&mut self, s: usize, y: f32) {
        self.top_used[s] = self.top_used[s].min(y);
    }

    /// Outermost ring edge over `[x0, x1]`: the smallest top (above) or largest bottom (below).
    fn ring_limit(&self, s: usize, x0: f32, x1: f32, above: bool) -> Option<f32> {
        let hits = self.rings[s].iter().filter(|r| r.x0 < x1 && x0 < r.x1);
        // A hair of clearance, so that float rounding never makes a mark touch the stroke.
        if above {
            hits.map(|r| r.y0 - RING_CLEAR).reduce(f32::min)
        } else {
            hits.map(|r| r.y1 + RING_CLEAR).reduce(f32::max)
        }
    }

    /// Whether `r` intersects the box of any ring in system `s`.
    fn ring_hits(&self, s: usize, r: &Rect) -> bool {
        self.rings[s]
            .iter()
            .any(|g| g.x0 < r.x + r.width && r.x < g.x1 && g.y0 < r.y + r.height && r.y < g.y1)
    }

    /// Places all marks: rings first, so that the others can avoid them, then stacks, "+" groups
    /// and jumps.
    fn run(&mut self, marks: &[Mark]) {
        // Resolve notes and find the last mark per place and note.
        let mut notes: Vec<Option<(usize, &NotePrivate)>> = vec![None; marks.len()];
        let mut last: HashMap<(Place, &str), usize> = HashMap::new();
        for (i, m) in marks.iter().enumerate() {
            let (place, id) = match m {
                Mark::Above { note_id, .. } => (Place::Above, note_id),
                Mark::Below { note_id, .. } => (Place::Below, note_id),
                Mark::Head { note_id, .. } => (Place::Head, note_id),
                _ => continue,
            };
            match self.note(id) {
                Some(found) => {
                    notes[i] = Some(found);
                    last.insert((place, id.as_str()), i);
                }
                None => self.skipped += 1,
            }
        }

        let mut rings = Vec::new();
        let mut buckets: Vec<Bucket> = Vec::new();
        let mut bucket_of: HashMap<(usize, usize, bool), usize> = HashMap::new();
        let mut plus_groups: Vec<PlusGroup> = Vec::new();
        let mut plus_of: HashMap<Option<&str>, usize> = HashMap::new();
        let mut jumps: Vec<JumpReq> = Vec::new();
        for (i, m) in marks.iter().enumerate() {
            match m {
                Mark::Above {
                    note_id,
                    shape,
                    tier,
                    role,
                } => {
                    let Some((s, np)) = notes[i] else { continue };
                    if last[&(Place::Above, note_id.as_str())] != i {
                        self.superseded += 1;
                        continue;
                    }
                    let shape = StackShape::Tri {
                        up: *shape == AboveShape::TriangleUp,
                    };
                    let st = Stacked {
                        idx: i,
                        note: np,
                        shape,
                        scale: tier.scale(),
                        role: *role,
                    };
                    stack_into(&mut buckets, &mut bucket_of, s, true, st);
                }
                Mark::Below {
                    note_id,
                    shape,
                    tier,
                    role,
                } => {
                    let Some((s, np)) = notes[i] else { continue };
                    if last[&(Place::Below, note_id.as_str())] != i {
                        self.superseded += 1;
                        continue;
                    }
                    let shape = StackShape::Chev {
                        left: *shape == BelowShape::ChevronLeft,
                    };
                    let st = Stacked {
                        idx: i,
                        note: np,
                        shape,
                        scale: tier.scale(),
                        role: *role,
                    };
                    stack_into(&mut buckets, &mut bucket_of, s, false, st);
                }
                Mark::Head {
                    note_id,
                    shape,
                    role,
                } => {
                    let Some((s, np)) = notes[i] else { continue };
                    if last[&(Place::Head, note_id.as_str())] != i {
                        self.superseded += 1;
                        continue;
                    }
                    rings.push((s, np, *shape, *role));
                }
                Mark::After { note_id, role } => {
                    let Some((sys, gap)) = self.plus_gap(note_id.as_deref()) else {
                        self.skipped += 1;
                        continue;
                    };
                    let key = note_id.as_deref();
                    let g = *plus_of.entry(key).or_insert_with(|| {
                        plus_groups.push(PlusGroup {
                            sys,
                            gap,
                            roles: Vec::new(),
                        });
                        plus_groups.len() - 1
                    });
                    plus_groups[g].roles.push(*role);
                }
                Mark::Jump {
                    from,
                    to,
                    label,
                    role,
                } => {
                    let (Some(a), Some(b)) = (self.end(from), self.end(to)) else {
                        self.skipped += 1;
                        continue;
                    };
                    let left = (b.measure, b.offset) <= (a.measure, a.offset);
                    jumps.push(JumpReq {
                        sys: a.sys,
                        x: a.x,
                        left,
                        label,
                        role: *role,
                    });
                }
            }
        }

        for (s, np, shape, role) in rings {
            self.place_ring(s, np, shape, role);
        }
        for b in buckets {
            self.place_stack(b);
        }
        for g in &plus_groups {
            self.place_plus(g);
        }
        let mut lanes: Vec<Vec<Vec<(f32, f32)>>> = vec![Vec::new(); self.out.len()];
        for j in &jumps {
            self.place_jump(j, &mut lanes[j.sys]);
        }
    }

    /// The system and the gap `[x1, next_x0]` of a "+".
    fn plus_gap(&self, note_id: Option<&str>) -> Option<(usize, (f32, f32))> {
        let (s, gap) = match note_id {
            Some(id) => {
                let (s, np) = self.note(id)?;
                let col = &self.sys(s)?.columns[np.column];
                (s, (col.x1, col.next_x0))
            }
            None => {
                let sp = self.sys(0)?;
                let col = sp.columns.first()?;
                // After the clef, key and time signature, not over them.
                let start = sp.measures.first().map_or(0.0, |m| m.x0);
                (0, (start, col.x0))
            }
        };
        (gap.0.is_finite() && gap.1.is_finite()).then_some((s, gap))
    }

    /// Draws a ring around the head and accidental of `np` and records its box, so that stacks,
    /// "+" marks and jumps keep clear of it.
    fn place_ring(&mut self, s: usize, np: &NotePrivate, shape: HeadShape, role: Role) {
        let r = np.head_and_accidental;
        if !finite_rect(&r) {
            self.skipped += 1;
            return;
        }
        let (cx, cy) = (r.x + r.width / 2.0, r.y + r.height / 2.0);
        let rx = r.width.max(0.0) / 2.0 + RING_PAD;
        let ry = r.height.max(0.0) / 2.0 + RING_PAD;
        let dash = (shape == HeadShape::DashedRing).then_some(DASH);
        let item = Item::Stroke {
            path: ellipse_path(cx, cy, rx, ry),
            thickness: RING_THICKNESS,
            dash,
            role,
        };
        self.out[s].push(
            item,
            ItemTag::owned(TagKind::Ring, np.measure_index, np.element),
        );
        let h = RING_THICKNESS / 2.0;
        self.rings[s].push(RingBox {
            x0: cx - rx - h,
            x1: cx + rx + h,
            y0: cy - ry - h,
            y1: cy + ry + h,
        });
        self.note_top(s, cy - ry - h);
    }

    /// Stacks the marks of one column and side outward, the lowest head nearest the staff.
    fn place_stack(&mut self, mut b: Bucket) {
        let Some(sp) = self.sys(b.sys) else { return };
        let Some(col) = sp.columns.get(b.column) else {
            return;
        };
        b.marks.sort_by_key(|m| (m.note.rank_in_column, m.idx));
        let ranges: Vec<(f32, f32)> = b
            .marks
            .iter()
            .map(|m| {
                let hw = stack_size(m.shape, m.scale).0 / 2.0;
                (m.note.cx - hw, m.note.cx + hw)
            })
            .collect();
        let lo = ranges.iter().map(|r| r.0).fold(f32::INFINITY, f32::min);
        let hi = ranges.iter().map(|r| r.1).fold(f32::NEG_INFINITY, f32::max);
        let reserve = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };

        // `cursor` is the edge nearest the notation; `limit` the edge of the reserved room.
        let (mut cursor, limit) = if b.above {
            let sky = ranges
                .iter()
                .map(|r| sp.skyline.top_over(r.0, r.1))
                .fold(0.0, f32::min);
            let ring = self
                .ring_limit(b.sys, lo, hi, true)
                .unwrap_or(f32::INFINITY);
            ((sky - GAP).min(ring), sky - reserve(col.reserve_above))
        } else {
            let sky = ranges
                .iter()
                .map(|r| sp.skyline.bottom_over(r.0, r.1))
                .fold(4.0, f32::max);
            let ring = self
                .ring_limit(b.sys, lo, hi, false)
                .unwrap_or(f32::NEG_INFINITY);
            ((sky + GAP).max(ring), sky + reserve(col.reserve_below))
        };

        for m in &b.marks {
            let (_, h) = stack_size(m.shape, m.scale);
            let y0 = if b.above { cursor - h } else { cursor };
            let y_out = if b.above { y0 } else { y0 + h };
            let over = if b.above {
                y_out < limit - EPS
            } else {
                y_out > limit + EPS
            };
            if sp.reserved && over {
                self.overflowed += 1;
            }
            cursor = if b.above { y_out - GAP } else { y_out + GAP };
            let path = match m.shape {
                StackShape::Tri { up } => triangle_path(m.note.cx, y0, m.scale, up),
                StackShape::Chev { left } => chevron_path(m.note.cx, y0, m.scale, left),
            };
            self.put(b.sys, Item::Fill { path, role: m.role });
            if b.above {
                self.note_top(b.sys, y0);
            }
        }
    }

    /// Places one "+" group, evenly spaced in its gap and shrunk together if needed.
    fn place_plus(&mut self, g: &PlusGroup) {
        let Some(sp) = self.sys(g.sys) else { return };
        let n = g.roles.len();
        let gw = (g.gap.1 - g.gap.0).max(0.0);
        let d = gw / (n as f32 + 1.0);
        // Edge margin and, for several, the clearance between neighbours both stay >= GAP.
        let fit = if n >= 2 {
            (d - GAP) / PLUS_SIZE
        } else {
            (d - GAP) / (PLUS_SIZE / 2.0)
        };
        let mut scale = fit.min(1.0);
        if scale.is_nan() || scale < MIN_PLUS_SCALE {
            scale = MIN_PLUS_SCALE;
            self.overflowed += n;
        }
        let half = PLUS_SIZE * scale / 2.0;
        let centres: Vec<f32> = (0..n)
            .map(|k| g.gap.0 + gw * (k as f32 + 1.0) / (n as f32 + 1.0))
            .collect();

        let mut free = true;
        let mut base = f32::INFINITY;
        for &c in &centres {
            let (x0, x1) = (c - half, c + half);
            let sky = sp.skyline.top_over(x0, x1);
            let boxed = Rect {
                x: x0,
                y: -half,
                width: 2.0 * half,
                height: 2.0 * half,
            };
            if sky < -half - EPS || barline_in(sp, x0, x1) || self.ring_hits(g.sys, &boxed) {
                free = false;
            }
            let ring = self
                .ring_limit(g.sys, x0, x1, true)
                .unwrap_or(f32::INFINITY);
            base = base.min((sky - GAP).min(ring));
        }
        let cy = if free { 0.0 } else { base - half };
        for (&c, &role) in centres.iter().zip(&g.roles) {
            self.put(
                g.sys,
                Item::Fill {
                    path: plus_path(c, cy, scale),
                    role,
                },
            );
        }
        if !free {
            self.note_top(g.sys, cy - half);
        }
    }

    /// Draws one jump arrow with its label in the first lane of `lanes` that has room.
    fn place_jump(&mut self, j: &JumpReq, lanes: &mut Vec<Vec<(f32, f32)>>) {
        let Some(sp) = self.sys(j.sys) else { return };
        let label_w = estimate_width(j.label, LABEL_SIZE);
        let total = ARROW_LEN + GAP + label_w;
        let mut left = j.x;
        if sp.width.is_finite() && left + total > sp.width {
            left = sp.width - total;
        }
        let left = left.max(0.0);
        let range = (left, left + total);

        let lane = (0..)
            .find(|&k| {
                lanes.get(k).is_none_or(|l| {
                    l.iter()
                        .all(|r| !(range.0 < r.1 + GAP && r.0 < range.1 + GAP))
                })
            })
            .unwrap_or(0);
        if lanes.len() <= lane {
            lanes.resize(lane + 1, Vec::new());
        }
        lanes[lane].push(range);
        if sp.reserved && lane >= JUMP_LANES {
            self.overflowed += 1;
        }

        let room = if sp.room_top.is_finite() {
            sp.room_top
        } else {
            sp.skyline.top_over(0.0, f32::MAX)
        };
        let base = if sp.reserved {
            room
        } else {
            room.min(self.top_used[j.sys])
        };
        let lane_h = if sp.lane_height.is_finite() && sp.lane_height > 0.0 {
            sp.lane_height
        } else {
            FRAME_HEIGHT_EM * LABEL_SIZE + GAP
        };
        let yc = base - (lane as f32 + 0.5) * lane_h;

        let (tip, tail, head_base) = if j.left {
            (left, left + ARROW_LEN, left + ARROW_HEAD_LEN)
        } else {
            (left + ARROW_LEN, left, left + ARROW_LEN - ARROW_HEAD_LEN)
        };
        self.put(
            j.sys,
            Item::Line {
                from: pt(tail, yc),
                to: pt(head_base, yc),
                thickness: SHAFT_THICKNESS,
                dash: None,
                role: j.role,
            },
        );
        self.put(
            j.sys,
            Item::Fill {
                path: polygon(&[
                    pt(tip, yc),
                    pt(head_base, yc - ARROW_HEAD_HALF),
                    pt(head_base, yc + ARROW_HEAD_HALF),
                ]),
                role: j.role,
            },
        );
        let label_x = left + ARROW_LEN + GAP;
        self.put(
            j.sys,
            text_item(j.label, LABEL_SIZE, label_x, yc, Align::Start, j.role),
        );
    }

    /// Converts the items to logical px and returns the finished layer.
    fn finish(self) -> MarkLayer {
        let layout = self.layout;
        let mut systems = Vec::with_capacity(self.out.len());
        #[cfg(feature = "test-hooks")]
        let mut tags = Vec::with_capacity(self.out.len());
        for (s, b) in self.out.into_iter().enumerate() {
            let (k, oy) = match layout.private.systems.get(s) {
                Some(sp) => (sp.staff_space, sp.origin_y),
                None => (1.0, 0.0),
            };
            systems.push(b.items.iter().map(|i| scale_item(i, k, 0.0, oy)).collect());
            #[cfg(feature = "test-hooks")]
            tags.push(b.tags);
        }
        MarkLayer {
            systems,
            skipped: self.skipped,
            superseded: self.superseded,
            overflowed: self.overflowed,
            #[cfg(feature = "test-hooks")]
            tags,
        }
    }
}

/// Adds `st` to the bucket for its system, column and side, creating the bucket on first use.
fn stack_into<'a>(
    buckets: &mut Vec<Bucket<'a>>,
    bucket_of: &mut HashMap<(usize, usize, bool), usize>,
    sys: usize,
    above: bool,
    st: Stacked<'a>,
) {
    let column = st.note.column;
    let b = *bucket_of.entry((sys, column, above)).or_insert_with(|| {
        buckets.push(Bucket {
            sys,
            column,
            above,
            marks: Vec::new(),
        });
        buckets.len() - 1
    });
    buckets[b].marks.push(st);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::path_bounds;
    use crate::items::item_bounds;
    use crate::layout::skyline::Skyline;
    use crate::layout::{ColPrivate, Private, SysPrivate};
    use crate::{NoteEntry, System, Tier};

    const SS: f32 = 10.0;
    const OY0: f32 = 100.0;
    const OY1: f32 = 300.0;
    const TOL: f32 = 1e-3;

    /// A rectangle.
    fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    /// A column with room for `heads` stacked marks above and below.
    fn col(x0: f32, x1: f32, next_x0: f32, heads: usize) -> ColPrivate {
        ColPrivate {
            x0,
            x1,
            next_x0,
            reserve_above: 1.3 * heads as f32,
            reserve_below: 1.5 * heads as f32,
            grace: false,
        }
    }

    /// A one-staff-space-high note at `cx` whose head and accidental box is just its head.
    #[allow(clippy::too_many_arguments)]
    fn note(
        column: usize,
        cx: f32,
        head_y: f32,
        measure: usize,
        element: usize,
        offset: i64,
        rank: usize,
        heads: usize,
    ) -> NotePrivate {
        NotePrivate {
            column,
            cx,
            head: rect(cx - 0.6, head_y, 1.2, 1.0),
            head_and_accidental: rect(cx - 0.6, head_y, 1.2, 1.0),
            measure_index: measure,
            element,
            offset: Rational::new(offset, 1),
            rank_in_column: rank,
            heads_in_column: heads,
        }
    }

    /// The public entry of a note whose hit area is its head.
    fn entry(id: &str, np: &NotePrivate, order: usize, system: usize) -> NoteEntry {
        NoteEntry {
            note_id: id.to_string(),
            order,
            head: np.head,
            hit: np.head,
            measure_index: np.measure_index,
            system_index: system,
        }
    }

    /// Two systems (px origin 100 and 300, 10 px per staff space).
    ///
    /// System 0, 40 wide, reserved room, room top -5, lane height 1.9, measures 0 (x 2..15) and 1
    /// (15.2..38):
    /// - column 0 (x 5.0..6.2, next 10.0): note "a" at cx 5.6 with an accidental to its left;
    /// - column 1 (10.0..11.2, next 16.0): a two-note chord "b" (rank 0) and "c" (rank 1) at cx 10.6;
    /// - column 2 (16.0..17.2, next 30.0): note "d" at cx 16.6 in measure 1.
    ///
    /// System 1: measure 2 (x 3..20), column 0 (x 5.0..6.2, next 12.0) with note "e", not reserved.
    fn synth() -> Layout {
        let mut a = note(0, 5.6, 1.0, 0, 0, 0, 0, 1);
        a.head_and_accidental = rect(3.8, 0.0, 2.4, 3.0);
        let b = note(1, 10.6, 3.0, 0, 1, 1, 0, 2);
        let c = note(1, 10.6, 2.0, 0, 1, 1, 1, 2);
        let d = note(2, 16.6, 2.0, 1, 2, 0, 0, 1);
        let e = note(0, 5.6, 2.0, 2, 0, 0, 0, 1);
        let sys0 = SysPrivate {
            staff_space: SS,
            origin_y: OY0,
            width: 40.0,
            skyline: Skyline::new(40.0),
            columns: vec![
                col(5.0, 6.2, 10.0, 1),
                col(10.0, 11.2, 16.0, 2),
                col(16.0, 17.2, 30.0, 1),
            ],
            notes: vec![a.clone(), b.clone(), c.clone(), d.clone()],
            measures: vec![
                MeasurePrivate {
                    index: 0,
                    x0: 2.0,
                    x1: 15.0,
                },
                MeasurePrivate {
                    index: 1,
                    x0: 15.2,
                    x1: 38.0,
                },
            ],
            reserved: true,
            room_top: -5.0,
            lane_height: 1.9,
        };
        let sys1 = SysPrivate {
            staff_space: SS,
            origin_y: OY1,
            width: 40.0,
            skyline: Skyline::new(40.0),
            columns: vec![col(5.0, 6.2, 12.0, 1)],
            notes: vec![e.clone()],
            measures: vec![MeasurePrivate {
                index: 2,
                x0: 3.0,
                x1: 20.0,
            }],
            reserved: false,
            room_top: 0.0,
            lane_height: 1.9,
        };
        let index = [
            ("a", (0, 0)),
            ("b", (0, 1)),
            ("c", (0, 2)),
            ("d", (0, 3)),
            ("e", (1, 0)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        let system = |measures, y, notes| System {
            measures,
            bounds: rect(0.0, y - 80.0, 400.0, 160.0),
            staff_top: y,
            items: Vec::new(),
            notes,
            #[cfg(feature = "test-hooks")]
            tags: Vec::new(),
        };
        Layout {
            systems: vec![
                system(
                    0..2,
                    OY0,
                    vec![
                        entry("a", &a, 0, 0),
                        entry("b", &b, 1, 0),
                        entry("c", &c, 2, 0),
                        entry("d", &d, 3, 0),
                    ],
                ),
                system(2..3, OY1, vec![entry("e", &e, 4, 1)]),
            ],
            width: 400.0,
            height: 400.0,
            staff_space: SS,
            reserve_mark_room: true,
            private: Private {
                index,
                systems: vec![sys0, sys1],
            },
        }
    }

    /// A triangle mark above a note.
    fn above(id: &str, up: bool, tier: u8) -> Mark {
        Mark::Above {
            note_id: id.into(),
            shape: if up {
                AboveShape::TriangleUp
            } else {
                AboveShape::TriangleDown
            },
            tier: Tier::new(tier).unwrap(),
            role: Role::Sharp,
        }
    }

    /// A chevron mark below a note.
    fn below(id: &str, left: bool, tier: u8) -> Mark {
        Mark::Below {
            note_id: id.into(),
            shape: if left {
                BelowShape::ChevronLeft
            } else {
                BelowShape::ChevronRight
            },
            tier: Tier::new(tier).unwrap(),
            role: Role::Flat,
        }
    }

    /// A ring mark around a head.
    fn head(id: &str, dashed: bool) -> Mark {
        Mark::Head {
            note_id: id.into(),
            shape: if dashed {
                HeadShape::DashedRing
            } else {
                HeadShape::Ring
            },
            role: Role::Attention,
        }
    }

    /// A "+" mark after a note, or before the first note for `None`.
    fn after(id: Option<&str>) -> Mark {
        Mark::After {
            note_id: id.map(String::from),
            role: Role::Late,
        }
    }

    /// A jump mark.
    fn jump(from: JumpEnd, to: JumpEnd, label: &str) -> Mark {
        Mark::Jump {
            from,
            to,
            label: label.into(),
            role: Role::Early,
        }
    }

    /// The bounds of an item.
    fn b(item: &Item) -> Rect {
        item_bounds(item).unwrap()
    }

    /// Asserts that two numbers are equal within [`TOL`].
    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < TOL, "{a} != {b}");
    }

    /// Asserts that a rectangle has the given edges, within [`TOL`].
    fn near_rect(r: Rect, x0: f32, y0: f32, x1: f32, y1: f32) {
        near(r.x, x0);
        near(r.y, y0);
        near(r.x + r.width, x1);
        near(r.y + r.height, y1);
    }

    /// Local staff-space y to px of system 0.
    fn y0(y: f32) -> f32 {
        OY0 + y * SS
    }

    #[test]
    fn triangle_sizes_follow_the_tiers_in_both_dimensions() {
        let l = synth();
        for (tier, k) in [(1, 0.4), (2, 0.6), (3, 0.8), (4, 1.0)] {
            let up = draw_marks(&l, &[above("a", true, tier)]);
            let r = b(&up.systems[0][0]);
            near(r.width, 1.2 * k * SS);
            near(r.height, 1.0 * k * SS);
            let chev = draw_marks(&l, &[below("a", true, tier)]);
            let r = b(&chev.systems[0][0]);
            near(r.width, 1.0 * k * SS);
            near(r.height, 1.2 * k * SS);
        }
    }

    #[test]
    fn triangle_points_where_it_says() {
        let l = synth();
        let m = draw_marks(&l, &[above("a", true, 4), above("d", false, 4)]);
        let Item::Fill { path, .. } = &m.systems[0][0] else {
            panic!("fill")
        };
        // Up: apex at the top centre, base below.
        assert_eq!(path[0], PathCmd::MoveTo(pt(56.0, y0(-1.3))));
        assert_eq!(path[1], PathCmd::LineTo(pt(62.0, y0(-0.3))));
        let Item::Fill { path, .. } = &m.systems[0][1] else {
            panic!("fill")
        };
        // Down: apex at the bottom centre.
        assert_eq!(path[2], PathCmd::LineTo(pt(166.0, y0(-1.3 + 1.0))));
    }

    #[test]
    fn chevron_points_left_and_right() {
        let l = synth();
        let m = draw_marks(&l, &[below("a", true, 4), below("d", false, 4)]);
        let Item::Fill { path, .. } = &m.systems[0][0] else {
            panic!("fill")
        };
        // Left: tip at the left edge, vertical middle; arms end at the right edge.
        assert_eq!(path[0], PathCmd::MoveTo(pt(51.0, y0(4.3 + 0.6))));
        assert_eq!(path[1], PathCmd::LineTo(pt(61.0, y0(4.3))));
        let Item::Fill { path, .. } = &m.systems[0][1] else {
            panic!("fill")
        };
        // Right: tip at the right edge.
        assert_eq!(path[0], PathCmd::MoveTo(pt(171.0, y0(4.3 + 0.6))));
        assert_eq!(path[1], PathCmd::LineTo(pt(161.0, y0(4.3))));
        // The inner tip lies between the outer tip and the arm ends.
        let (PathCmd::LineTo(inner), PathCmd::MoveTo(tip)) = (path[3], path[0]) else {
            panic!("points")
        };
        assert!(inner.x < tip.x && inner.x > 161.0);
    }

    #[test]
    fn above_and_below_sit_a_gap_beyond_the_skyline() {
        let mut l = synth();
        // Something 2 high over "d" (x 16..17.2) and 1 deep under it.
        l.private.systems[0].skyline.add_rect(15.5, 17.7, -2.0, 5.0);
        let m = draw_marks(&l, &[above("d", true, 4), below("d", true, 4)]);
        near_rect(b(&m.systems[0][0]), 160.0, y0(-3.3), 172.0, y0(-2.3));
        near_rect(b(&m.systems[0][1]), 161.0, y0(5.3), 171.0, y0(6.5));
        // A note elsewhere is not pushed out by it.
        let m = draw_marks(&l, &[above("a", true, 4)]);
        near_rect(b(&m.systems[0][0]), 50.0, y0(-1.3), 62.0, y0(-0.3));
    }

    #[test]
    fn marks_of_one_note_in_a_system_use_its_origin() {
        let l = synth();
        let m = draw_marks(&l, &[above("e", true, 4)]);
        assert!(m.systems[0].is_empty());
        near_rect(b(&m.systems[1][0]), 50.0, OY1 - 13.0, 62.0, OY1 - 3.0);
    }

    #[test]
    fn chord_marks_stack_outward_with_the_lower_head_nearest() {
        let l = synth();
        // Given upper head first.
        let m = draw_marks(&l, &[above("c", true, 2), above("b", true, 4)]);
        assert_eq!(m.overflowed, 0);
        let it = &m.systems[0];
        // Lower head b (tier 4) first, 0.3 above the staff top; c (tier 2) 0.3 above it.
        assert_eq!(it.len(), 2);
        let r0 = b(&m.systems[0][0]);
        let r1 = b(&m.systems[0][1]);
        near(r0.x, 100.0);
        near(r0.y + r0.height, y0(-0.3));
        near(r1.height, 6.0);
        near(r1.y + r1.height, y0(-1.6));
    }

    #[test]
    fn chord_marks_below_stack_downward() {
        let l = synth();
        let m = draw_marks(&l, &[below("c", true, 4), below("b", false, 4)]);
        assert_eq!(m.overflowed, 0);
        let (r0, r1) = (b(&m.systems[0][0]), b(&m.systems[0][1]));
        // b (rank 0) first at 4 + 0.3, then c at 4.3 + 1.2 + 0.3.
        near(r0.y, y0(4.3));
        near(r1.y, y0(5.8));
        near(r1.y + r1.height, y0(7.0));
    }

    #[test]
    fn stacks_only_include_the_same_side_and_column() {
        let l = synth();
        let m = draw_marks(
            &l,
            &[
                above("b", true, 4),
                below("c", true, 4),
                above("a", true, 4),
            ],
        );
        // b's and a's marks both sit directly above the staff: different columns do not stack.
        let tops: Vec<f32> = m.systems[0].iter().map(|i| b(i).y + b(i).height).collect();
        near(tops[0], y0(-0.3));
        near(tops[2], y0(-0.3));
        near(b(&m.systems[0][1]).y, y0(4.3));
    }

    #[test]
    fn overflow_is_counted_only_when_the_room_is_exceeded() {
        let mut l = synth();
        let marks = [above("b", true, 4), above("c", true, 4)];
        assert_eq!(draw_marks(&l, &marks).overflowed, 0);
        // Room for one mark only: the second overflows but is still drawn.
        l.private.systems[0].columns[1].reserve_above = 1.3;
        let m = draw_marks(&l, &marks);
        assert_eq!((m.overflowed, m.systems[0].len()), (1, 2));
        // No reserved room: never an overflow.
        l.private.systems[0].reserved = false;
        assert_eq!(draw_marks(&l, &marks).overflowed, 0);
    }

    #[test]
    fn ring_contains_head_and_accidental() {
        let l = synth();
        let m = draw_marks(&l, &[head("a", false), head("b", true)]);
        let Item::Stroke {
            path,
            thickness,
            dash,
            ..
        } = &m.systems[0][0]
        else {
            panic!("stroke")
        };
        // Union rect (3.8, 0, 2.4, 3): centre (5.0, 1.5), radii 1.2 + 0.25 and 1.5 + 0.25.
        let bx = path_bounds(path).unwrap();
        near_rect(bx, 35.5, y0(-0.25), 64.5, y0(3.25));
        near(*thickness, 1.0);
        assert_eq!(*dash, None);
        let inner = rect(38.0, y0(0.0), 24.0, 30.0);
        assert!(bx.x < inner.x && bx.x + bx.width > inner.x + inner.width);
        assert!(bx.y < inner.y && bx.y + bx.height > inner.y + inner.height);
        let Item::Stroke { dash, .. } = &m.systems[0][1] else {
            panic!("stroke")
        };
        assert_eq!(*dash, Some(4.0));
    }

    #[test]
    fn marks_clear_the_ring_of_their_own_note() {
        let l = synth();
        let m = draw_marks(&l, &[head("a", false), above("a", true, 4)]);
        let ring = b(&m.systems[0][0]);
        let tri = b(&m.systems[0][1]);
        assert!(tri.y + tri.height <= ring.y + TOL);
    }

    #[test]
    fn plus_sits_halfway_in_the_gap_on_the_top_line() {
        let l = synth();
        let m = draw_marks(&l, &[after(Some("a"))]);
        // Gap [6.2, 10.0] -> centre 8.1, 0.9 square centred on y = 0.
        near_rect(b(&m.systems[0][0]), 76.5, y0(-0.45), 85.5, y0(0.45));
        let Item::Fill { path, .. } = &m.systems[0][0] else {
            panic!("fill")
        };
        assert_eq!(path.len(), 13);
        // Before the first note: gap [2.0, 5.0], from the end of the system start.
        let m = draw_marks(&l, &[after(None)]);
        near_rect(b(&m.systems[0][0]), 30.5, y0(-0.45), 39.5, y0(0.45));
        assert_eq!(m.overflowed, 0);
    }

    #[test]
    fn plus_moves_above_the_skyline_when_the_top_line_is_busy() {
        let mut l = synth();
        l.private.systems[0].skyline.add_rect(7.0, 9.0, -2.0, -1.0);
        let m = draw_marks(&l, &[after(Some("a"))]);
        // 0.3 above the skyline at -2.0: bottom at -2.3, top at -3.2.
        near_rect(b(&m.systems[0][0]), 76.5, y0(-3.2), 85.5, y0(-2.3));
    }

    #[test]
    fn plus_avoids_a_barline_in_the_gap() {
        let l = synth();
        // Gap [11.2, 16.0] holds the barline of measure 0 at 15.0; "+" at 13.6 is clear...
        let m = draw_marks(&l, &[after(Some("b"))]);
        near_rect(b(&m.systems[0][0]), 131.5, y0(-0.45), 140.5, y0(0.45));
        // ...but a narrow gap puts the barline under the centre.
        let mut l = synth();
        l.private.systems[0].columns[1].x1 = 14.0;
        l.private.systems[0].columns[1].next_x0 = 16.0;
        let m = draw_marks(&l, &[after(Some("b"))]);
        near_rect(b(&m.systems[0][0]), 145.5, y0(-1.2), 154.5, y0(-0.3));
    }

    #[test]
    fn several_plus_are_spaced_evenly_and_all_drawn() {
        let l = synth();
        let m = draw_marks(&l, &[after(Some("a")), after(Some("a"))]);
        assert_eq!((m.systems[0].len(), m.superseded, m.overflowed), (2, 0, 0));
        // Gap 3.8 wide: centres at 6.2 + 3.8/3 and 6.2 + 2 * 3.8/3, full size.
        let (r0, r1) = (b(&m.systems[0][0]), b(&m.systems[0][1]));
        near(r0.x + r0.width / 2.0, (6.2 + 3.8 / 3.0) * SS);
        near(r1.x + r1.width / 2.0, (6.2 + 2.0 * 3.8 / 3.0) * SS);
        near(r0.width, 9.0);
    }

    #[test]
    fn plus_groups_shrink_together_and_then_overflow() {
        let l = synth();
        // Three: spacing 0.95, scale (0.95 - 0.3) / 0.9.
        let m = draw_marks(&l, &[after(Some("a")), after(Some("a")), after(Some("a"))]);
        let k = (0.95 - 0.3) / 0.9;
        assert_eq!(m.overflowed, 0);
        for i in &m.systems[0] {
            near(b(i).width, 9.0 * k);
        }
        // Five: needs 0.37 < 0.5; drawn at 0.5 and counted.
        let five = vec![after(Some("a")); 5];
        let m = draw_marks(&l, &five);
        assert_eq!((m.overflowed, m.systems[0].len()), (5, 5));
        near(b(&m.systems[0][0]).width, 4.5);
    }

    #[test]
    fn jump_direction_follows_measure_and_offset() {
        let l = synth();
        // b is in measure 0 at offset 1; a at offset 0 is earlier, d in measure 1 later.
        let m = draw_marks(
            &l,
            &[
                jump(JumpEnd::Note("b".into()), JumpEnd::Note("a".into()), "x"),
                jump(JumpEnd::Note("b".into()), JumpEnd::Note("b".into()), "x"),
                jump(JumpEnd::Note("a".into()), JumpEnd::Note("b".into()), "x"),
                jump(JumpEnd::Measure(0), JumpEnd::Note("a".into()), "x"),
                jump(JumpEnd::Measure(0), JumpEnd::Measure(1), "x"),
            ],
        );
        assert_eq!(m.skipped, 0);
        let tips: Vec<(f32, f32)> = m.systems[0]
            .iter()
            .filter_map(|i| match i {
                Item::Fill { path, .. } => match path[0] {
                    PathCmd::MoveTo(p) => Some((p.x, p.y)),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        // Arrow heads: left-pointing at the left end (x of b's column = 10.0), right at the
        // right end (+3).
        let xs: Vec<f32> = tips.iter().map(|t| t.0).collect();
        assert_eq!(xs, [100.0, 100.0, 80.0, 20.0, 50.0]);
    }

    #[test]
    fn jump_arrow_and_label_geometry() {
        let l = synth();
        let m = draw_marks(
            &l,
            &[jump(JumpEnd::Measure(1), JumpEnd::Measure(0), "da capo")],
        );
        let it = &m.systems[0];
        assert_eq!(it.len(), 3);
        // Lane 0 centre: -5 - 0.95; measure 1 starts at 15.2; left-pointing.
        let yc = -5.0 - 0.95;
        let Item::Line {
            from,
            to,
            thickness,
            role,
            ..
        } = &it[0]
        else {
            panic!("line")
        };
        assert_eq!((*role, from.x, to.x), (Role::Early, 182.0, 160.0));
        near(from.y, y0(yc));
        near(*thickness, 1.5);
        near_rect(b(&it[1]), 152.0, y0(yc - 0.4), 160.0, y0(yc + 0.4));
        // Label: 7 characters -> (4.2 + 0.2) * 1.2 wide, 1.3 * 1.2 high, 0.3 after the arrow.
        let Item::Text {
            text,
            frame,
            size,
            align,
            ..
        } = &it[2]
        else {
            panic!("text")
        };
        assert_eq!((text.as_str(), *align), ("da capo", Align::Start));
        near(*size, 12.0);
        near_rect(*frame, 185.0, y0(yc) - 7.8, 185.0 + 52.8, y0(yc) + 7.8);
        // Right-pointing: tip at the right end.
        let m = draw_marks(&l, &[jump(JumpEnd::Measure(0), JumpEnd::Measure(1), "x")]);
        let Item::Line { from, to, .. } = &m.systems[0][0] else {
            panic!("line")
        };
        assert_eq!((from.x, to.x), (20.0, 42.0));
        near_rect(b(&m.systems[0][1]), 42.0, y0(yc - 0.4), 50.0, y0(yc + 0.4));
    }

    #[test]
    fn overlapping_jumps_move_up_a_lane_and_the_third_overflows() {
        let l = synth();
        let j = |label: &str| jump(JumpEnd::Measure(0), JumpEnd::Measure(0), label);
        let m = draw_marks(&l, &[j("a"), j("b"), j("c")]);
        let ys: Vec<f32> = [0, 3, 6]
            .iter()
            .map(|&i| match &m.systems[0][i] {
                Item::Line { from, .. } => from.y,
                _ => panic!("line"),
            })
            .collect();
        near(ys[0], y0(-5.95));
        near(ys[1], y0(-7.85));
        near(ys[2], y0(-9.75));
        assert_eq!(m.overflowed, 1);
        // Far apart: same lane.
        let m = draw_marks(
            &l,
            &[
                jump(JumpEnd::Measure(0), JumpEnd::Measure(0), "a"),
                jump(JumpEnd::Measure(1), JumpEnd::Measure(0), "a"),
            ],
        );
        let (Item::Line { from: f0, .. }, Item::Line { from: f1, .. }) =
            (&m.systems[0][0], &m.systems[0][3])
        else {
            panic!("line")
        };
        near(f0.y, f1.y);
        assert_eq!(m.overflowed, 0);
    }

    #[test]
    fn jumps_stay_inside_the_system_and_start_on_their_own_system() {
        let l = synth();
        // Measure 1 starts at 15.2; a long label would run past 40, so the jump shifts left.
        let m = draw_marks(
            &l,
            &[jump(
                JumpEnd::Measure(1),
                JumpEnd::Measure(0),
                "a rather long label that does not fit",
            )],
        );
        let Item::Text { frame, .. } = &m.systems[0][2] else {
            panic!("text")
        };
        assert!(frame.x + frame.width <= 400.0 + TOL && frame.x >= 0.0);
        // A jump starting in measure 2 lands in system 1, above its notation, unreserved: the
        // lane sits on the notation top (0 here).
        let m = draw_marks(&l, &[jump(JumpEnd::Measure(2), JumpEnd::Measure(0), "x")]);
        assert!(m.systems[0].is_empty());
        let Item::Line { from, .. } = &m.systems[1][0] else {
            panic!("line")
        };
        near(from.y, OY1 - 9.5);
        assert_eq!(from.x, 60.0);
    }

    #[test]
    fn unreserved_jumps_clear_marks_drawn_above() {
        let mut l = synth();
        l.private.systems[0].reserved = false;
        l.private.systems[0].room_top = 0.0;
        let m = draw_marks(
            &l,
            &[
                above("a", true, 4),
                jump(JumpEnd::Measure(0), JumpEnd::Measure(0), "x"),
            ],
        );
        let Item::Line { from, .. } = &m.systems[0][1] else {
            panic!("line")
        };
        // The triangle's top is at -1.3; the lane lies above it.
        near(from.y, y0(-1.3 - 0.95));
    }

    #[test]
    fn unknown_notes_and_measures_are_skipped() {
        let l = synth();
        let m = draw_marks(
            &l,
            &[
                above("zz", true, 4),
                above("zz", true, 3),
                below("zz", true, 4),
                head("zz", false),
                after(Some("zz")),
                jump(JumpEnd::Measure(99), JumpEnd::Measure(0), "x"),
                jump(JumpEnd::Measure(0), JumpEnd::Note("zz".into()), "x"),
                above("a", true, 4),
            ],
        );
        assert_eq!((m.skipped, m.superseded, m.overflowed), (7, 0, 0));
        assert_eq!(m.systems[0].len(), 1);
    }

    #[test]
    fn the_last_mark_per_place_and_note_wins() {
        let l = synth();
        let m = draw_marks(
            &l,
            &[
                above("a", true, 4),
                above("a", false, 2),
                below("a", true, 4),
                head("a", false),
                head("a", true),
                head("a", true),
                after(Some("a")),
                after(Some("a")),
            ],
        );
        assert_eq!((m.superseded, m.skipped), (3, 0));
        // above(last), below, ring(last), two "+": five items.
        assert_eq!(m.systems[0].len(), 5);
        let Item::Fill { path, .. } = &m.systems[0][1] else {
            panic!("fill")
        };
        // The surviving triangle is the tier-2 down one.
        assert_eq!(
            path[1],
            PathCmd::LineTo(pt(5.6 * SS + 3.6, y0(-0.3 - RING_CLEAR - 0.6)))
        );
    }

    #[test]
    fn empty_and_broken_layouts_never_panic() {
        let empty = Layout {
            systems: Vec::new(),
            width: 0.0,
            height: 0.0,
            staff_space: 8.0,
            reserve_mark_room: false,
            private: Private {
                index: Default::default(),
                systems: Vec::new(),
            },
        };
        let marks = [
            above("a", true, 4),
            after(None),
            jump(JumpEnd::Measure(0), JumpEnd::Measure(0), ""),
        ];
        let m = draw_marks(&empty, &marks);
        assert_eq!((m.systems.len(), m.skipped), (0, 3));
        assert_eq!(
            draw_marks(&synth(), &[])
                .systems
                .iter()
                .map(Vec::len)
                .sum::<usize>(),
            0
        );

        let mut l = synth();
        l.private.systems[0].notes[0].cx = f32::NAN;
        l.private.systems[0].columns[1].reserve_above = f32::NAN;
        l.private.systems[0].columns[2].next_x0 = f32::INFINITY;
        l.private.systems[0].room_top = f32::NAN;
        l.private.systems[0].lane_height = f32::NAN;
        l.private.systems[1].staff_space = 0.0;
        let marks = [
            above("a", true, 4),
            above("b", true, 4),
            after(Some("d")),
            head("e", false),
            jump(JumpEnd::Measure(0), JumpEnd::Measure(0), "x"),
        ];
        let m = draw_marks(&l, &marks);
        assert_eq!(m.skipped, 3);
    }

    #[test]
    fn output_is_identical_for_identical_input() {
        let l = synth();
        let marks = vec![
            above("c", true, 3),
            above("b", false, 4),
            below("b", true, 1),
            head("a", true),
            after(Some("a")),
            after(Some("a")),
            jump(JumpEnd::Note("d".into()), JumpEnd::Note("a".into()), "back"),
            jump(JumpEnd::Measure(0), JumpEnd::Measure(2), "skip"),
        ];
        let first = draw_marks(&l, &marks);
        for _ in 0..5 {
            assert_eq!(draw_marks(&l.clone(), &marks.clone()), first);
        }
    }

    #[test]
    fn drawing_does_not_change_the_layout() {
        let l = synth();
        let before = l.clone();
        let _ = draw_marks(&l, &[above("a", true, 4), head("a", false), after(None)]);
        assert_eq!(l, before);
    }

    #[test]
    fn roles_are_carried_over() {
        let l = synth();
        let m = draw_marks(
            &l,
            &[above("a", true, 4), below("a", true, 4), head("a", false)],
        );
        let roles: Vec<Role> = m.systems[0]
            .iter()
            .map(|i| match i {
                Item::Fill { role, .. } | Item::Stroke { role, .. } => *role,
                _ => panic!("shape"),
            })
            .collect();
        assert_eq!(roles, [Role::Attention, Role::Sharp, Role::Flat]);
    }

    #[cfg(feature = "test-hooks")]
    #[test]
    fn tags_name_marks_and_rings() {
        let l = synth();
        let m = draw_marks(
            &l,
            &[
                head("b", false),
                above("a", true, 4),
                below("a", true, 4),
                after(Some("a")),
                jump(JumpEnd::Measure(0), JumpEnd::Measure(1), "x"),
            ],
        );
        assert_eq!(m.tags.len(), 2);
        assert_eq!(m.tags[0].len(), m.systems[0].len());
        assert!(m.tags[1].is_empty());
        let kinds: Vec<TagKind> = m.tags[0].iter().map(|t| t.kind).collect();
        use TagKind::{Mark, Ring};
        assert_eq!(kinds, [Ring, Mark, Mark, Mark, Mark, Mark, Mark]);
        // The ring is owned by its note: measure 0, element 1.
        assert_eq!((m.tags[0][0].measure, m.tags[0][0].element), (0, 1));
        assert_eq!(m.tags[0][1].measure, usize::MAX);
    }
}

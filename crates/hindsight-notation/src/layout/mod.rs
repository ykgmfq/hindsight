//! The layout driver and the private data `draw_marks` reads.
//!
//! Everything inside `layout` works in **system-local staff spaces** (see `items.rs`) and is
//! converted to logical px once, when a system is finished.

pub mod barlines;
mod beams;
mod columns;
pub mod context;
mod entries;
mod markings;
mod notes;
pub mod skyline;
pub mod staff;
mod systems;
pub mod text;
mod ties;

use crate::items::scale_item;
use crate::{Item, Layout, LayoutRequest, Rect, System};
use context::Context;
use hindsight_core::{Notation, Rational};
use std::collections::HashMap;

/// What `draw_marks` needs of a finished layout. Staff spaces, system-local (x from the system's
/// left edge, y with the top staff line at 0, y down).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Private {
    /// Note id → (system index, index in that system's `notes`).
    pub index: HashMap<String, (usize, usize)>,
    /// One per layout system.
    pub systems: Vec<SysPrivate>,
}

/// Private data of one system.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SysPrivate {
    /// Logical px per staff space.
    pub staff_space: f32,
    /// px y of local y = 0, i.e. `System.staff_top`.
    pub origin_y: f32,
    /// System width in staff spaces.
    pub width: f32,
    /// Skyline of the notation items of the system. With reserved room it leaves out the measure
    /// number and the ending brackets, which sit above the reserved room (`room_top`); without
    /// it, it holds every item.
    pub skyline: skyline::Skyline,
    /// Columns of the system in x order (grace columns included).
    pub columns: Vec<ColPrivate>,
    /// One per entry of `System.notes`, same order.
    pub notes: Vec<NotePrivate>,
    /// The measures of the system in order.
    pub measures: Vec<MeasurePrivate>,
    /// Whether room for marks was reserved.
    pub reserved: bool,
    /// Local y of the top of the notation plus reserved mark room (the lowest y any reserved
    /// above-mark may reach); jump lanes lie above it. Equals the skyline's overall top when
    /// no room is reserved.
    pub room_top: f32,
    /// Height of one jump lane in staff spaces (arrow and label); 0 for none.
    pub lane_height: f32,
}

/// One time column of a system.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ColPrivate {
    /// Left edge of the column's content (accidentals included).
    pub x0: f32,
    /// Right edge of the column's content (heads, dots, flags and displaced heads included).
    pub x1: f32,
    /// Left edge of the next column's content in this system, or the system's right edge of
    /// content for the last column. The gap [x1, next_x0] is where a "+" goes.
    pub next_x0: f32,
    /// Reserved heights in staff spaces above and below the notation of this column
    /// (zero when no room is reserved).
    pub reserve_above: f32,
    pub reserve_below: f32,
    /// Grace column.
    pub grace: bool,
}

/// One drawn note (non-continuation head).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NotePrivate {
    /// Index into `SysPrivate::columns`.
    pub column: usize,
    /// Notehead centre x.
    pub cx: f32,
    /// Notehead bounds.
    pub head: crate::Rect,
    /// Union of the head and its accidental, if drawn.
    pub head_and_accidental: crate::Rect,
    /// Measure and element indices, as in `ItemTag`.
    pub measure_index: usize,
    pub element: usize,
    /// Offset in the measure, for jump direction.
    pub offset: Rational,
    /// Rank of this head among the heads of its column, low pitch first (0 = lowest), and the
    /// number of heads in the column (all voices).
    pub rank_in_column: usize,
    pub heads_in_column: usize,
}

/// One measure of a system.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MeasurePrivate {
    pub index: usize,
    /// x of the measure's start (just after the previous barline or the system start) and its
    /// end (its right barline).
    pub x0: f32,
    pub x1: f32,
}

/// Lays out `notation` for `request`; never fails and never panics.
pub fn layout(notation: &Notation, request: &LayoutRequest) -> Layout {
    let req = request.clamped();
    let ss = req.staff_space;
    let reserve = req.reserve_mark_room;
    let width_ss = req.width / ss;

    let mut ctx = Context::new();
    let mut plans: Vec<columns::MeasurePlan<'_>> = notation
        .measures
        .iter()
        .map(|m| columns::plan_measure(m, &mut ctx, reserve))
        .collect();
    ties::pair(&mut plans);
    for p in plans.iter_mut() {
        columns::finalize(p, reserve);
    }
    let specs = systems::break_systems(&plans, width_ss);
    let ends = systems::ending_info(&plans);

    let mut group_base = 0;
    let mut cursor = 0.0_f32;
    let mut order = 0;
    let mut out_systems: Vec<System> = Vec::with_capacity(specs.len());
    let mut sys_private: Vec<SysPrivate> = Vec::with_capacity(specs.len());
    let mut index: HashMap<String, (usize, usize)> = HashMap::new();
    let mut max_width = 0.0_f32;
    for (si, spec) in specs.iter().enumerate() {
        let justified = si + 1 < specs.len() && spec.natural <= width_ss;
        let built = systems::build(
            &mut plans,
            spec,
            justified.then_some(width_ss),
            &ends,
            reserve,
            &mut group_base,
        );
        let top_local = built.top;
        let bottom_local = built.bottom;
        if si > 0 {
            cursor += 2.0 * ss;
        }
        let staff_top = cursor - top_local * ss;
        let width_px = if justified {
            req.width
        } else {
            built.width * ss
        };
        max_width = max_width.max(width_px);
        let height_px = (bottom_local - top_local) * ss;
        let bounds = Rect {
            x: 0.0,
            y: cursor,
            width: width_px,
            height: height_px,
        };
        cursor += height_px;
        let (entries, privs) = entries::build(
            built.draws,
            &built.columns,
            built.width,
            top_local,
            bottom_local,
            ss,
            staff_top,
            si,
            order,
        );
        order += entries.len();
        for (k, e) in entries.iter().enumerate() {
            index.insert(e.note_id.clone(), (si, k));
        }
        let items: Vec<Item> = built
            .b
            .items
            .iter()
            .map(|i| scale_item(i, ss, 0.0, staff_top))
            .collect();
        out_systems.push(System {
            measures: spec.first..spec.last,
            bounds,
            staff_top,
            items,
            notes: entries,
            #[cfg(feature = "test-hooks")]
            tags: built.b.tags,
        });
        sys_private.push(SysPrivate {
            staff_space: ss,
            origin_y: staff_top,
            width: built.width,
            skyline: built.sky,
            columns: built.columns,
            notes: privs,
            measures: built.measures,
            reserved: reserve,
            room_top: built.room_top,
            lane_height: systems::LANE_HEIGHT,
        });
    }
    Layout {
        systems: out_systems,
        width: if max_width > 0.0 {
            max_width
        } else {
            req.width
        },
        height: cursor,
        staff_space: ss,
        reserve_mark_room: reserve,
        private: Private {
            index,
            systems: sys_private,
        },
    }
}

//! `layout()`: the driver and the private data `draw_marks` reads.
//!
//! Everything inside `layout` works in **system-local staff spaces** (see `items.rs`) and is
//! converted to logical px once, when a system is finished.

pub mod barlines;
pub mod context;
pub mod skyline;
pub mod staff;
pub mod text;

use crate::{Layout, LayoutRequest};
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
    /// Skyline of every notation item of the system.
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

/// Lay out the notation. Never fails and never panics.
pub fn layout(notation: &Notation, request: &LayoutRequest) -> Layout {
    let _ = (notation, request.clamped());
    todo!("layout core")
}

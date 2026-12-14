//! Notation renderer: lays out the engine's written notation as a cello staff, places
//! deviation marks, and writes a deterministic SVG. No I/O, no fonts, no GUI, no global state.

pub mod detmath;
pub mod geom;
pub mod glyph;
mod items;
mod layout;
mod marks;
mod svg;

#[cfg(feature = "test-hooks")]
pub mod check;

pub use geom::{PathCmd, Point, Rect};
pub use glyph::Glyph;
#[cfg(feature = "test-hooks")]
pub use items::{ItemTag, TagKind};
pub use layout::layout;
pub use marks::draw_marks;
pub use svg::svg;

/// Default staff space in logical px.
pub const DEFAULT_STAFF_SPACE: f32 = 8.0;
/// Smallest staff space.
pub const MIN_STAFF_SPACE: f32 = 4.0;
/// Largest staff space.
pub const MAX_STAFF_SPACE: f32 = 32.0;
/// Smallest layout width.
pub const MIN_WIDTH: f32 = 100.0;

/// What the app asks of `layout`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutRequest {
    /// Logical px available.
    pub width: f32,
    /// Logical px per staff space (zoom).
    pub staff_space: f32,
    /// Report views: room for the largest marks, so marks never move the notation.
    pub reserve_mark_room: bool,
}

impl Default for LayoutRequest {
    fn default() -> Self {
        LayoutRequest {
            width: MIN_WIDTH,
            staff_space: DEFAULT_STAFF_SPACE,
            reserve_mark_room: false,
        }
    }
}

impl LayoutRequest {
    /// Zero, negative and non-finite values become the minimum; large staff spaces the maximum.
    pub(crate) fn clamped(&self) -> LayoutRequest {
        let width = if self.width.is_finite() && self.width > MIN_WIDTH {
            self.width
        } else {
            MIN_WIDTH
        };
        let staff_space = if !self.staff_space.is_finite() || self.staff_space <= MIN_STAFF_SPACE {
            MIN_STAFF_SPACE
        } else if self.staff_space > MAX_STAFF_SPACE {
            MAX_STAFF_SPACE
        } else {
            self.staff_space
        };
        LayoutRequest {
            width,
            staff_space,
            reserve_mark_room: self.reserve_mark_room,
        }
    }
}

/// The drawn score.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// Systems in order.
    pub systems: Vec<System>,
    /// The widest system's width.
    pub width: f32,
    /// From the top of the first system to the bottom of the last.
    pub height: f32,
    /// After clamping.
    pub staff_space: f32,
    /// As requested.
    pub reserve_mark_room: bool,
    pub(crate) private: layout::Private,
}

impl Layout {
    /// All note entries in reading order.
    pub fn notes(&self) -> impl Iterator<Item = &NoteEntry> {
        self.systems.iter().flat_map(|s| s.notes.iter())
    }

    /// The entry of an engine note, if the layout has it.
    pub fn note(&self, note_id: &str) -> Option<&NoteEntry> {
        let &(s, n) = self.private.index.get(note_id)?;
        self.systems.get(s)?.notes.get(n)
    }

    /// The note whose hit area contains the point, if any.
    pub fn note_at(&self, point: Point) -> Option<&NoteEntry> {
        // Systems are stacked top to bottom and do not overlap: binary search by y.
        let i = self
            .systems
            .partition_point(|s| s.bounds.y + s.bounds.height < point.y);
        let sys = self.systems.get(i)?;
        if point.y < sys.bounds.y {
            return None;
        }
        // `notes` is in reading order, which is not sorted by hit x when the heads of a column
        // are split sideways (displaced heads, two voices), so a binary search on x would be
        // wrong. A system holds a few dozen entries, so scan them.
        sys.notes.iter().find(|n| n.hit.contains(point))
    }
}

/// One line of music.
#[derive(Clone, Debug, PartialEq)]
pub struct System {
    /// Range of measure indices; never empty.
    pub measures: std::ops::Range<usize>,
    /// Rectangle of the system, including mark room when reserved.
    pub bounds: Rect,
    /// y of the top staff line.
    pub staff_top: f32,
    /// Drawing order; the role is always `Role::Ink`.
    pub items: Vec<Item>,
    /// Reading order.
    pub notes: Vec<NoteEntry>,
    /// One tag per item (tests only).
    #[cfg(feature = "test-hooks")]
    pub tags: Vec<ItemTag>,
}

/// Where one engine note is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteEntry {
    /// Engine `ScoreNote.id`; first head of a tie chain only.
    pub note_id: String,
    /// Strictly increasing across the layout.
    pub order: usize,
    /// Notehead bounds.
    pub head: Rect,
    /// Contains `head`; hit areas never overlap.
    pub hit: Rect,
    /// Measure holding the head.
    pub measure_index: usize,
    /// System holding the head.
    pub system_index: usize,
}

/// One thing to draw.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// A glyph; the painter scales the outline by `staff_space`.
    Glyph {
        glyph: Glyph,
        origin: Point,
        staff_space: f32,
        role: Role,
    },
    /// A straight line with a thickness.
    Line {
        from: Point,
        to: Point,
        thickness: f32,
        dash: Option<f32>,
        role: Role,
    },
    /// A filled path.
    Fill { path: Vec<PathCmd>, role: Role },
    /// A stroked path.
    Stroke {
        path: Vec<PathCmd>,
        thickness: f32,
        dash: Option<f32>,
        role: Role,
    },
    /// The painter draws `text` in the system font at `size` px, vertically centred in `frame`,
    /// aligned by `align`, and shrinks it until it fits `frame`.
    Text {
        text: String,
        frame: Rect,
        size: f32,
        align: Align,
        role: Role,
    },
}

/// Horizontal alignment of text in its frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

/// Colour role; the renderer attaches no meaning to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Ink,
    Sharp,
    Flat,
    Early,
    Late,
    Attention,
}

/// A request to draw one sign.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Above {
        note_id: String,
        shape: AboveShape,
        tier: Tier,
        role: Role,
    },
    Below {
        note_id: String,
        shape: BelowShape,
        tier: Tier,
        role: Role,
    },
    Head {
        note_id: String,
        shape: HeadShape,
        role: Role,
    },
    /// `None`: before the first note.
    After { note_id: Option<String>, role: Role },
    /// Label already translated.
    Jump {
        from: JumpEnd,
        to: JumpEnd,
        label: String,
        role: Role,
    },
}

/// One end of a jump; a measure end stands for the measure's start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JumpEnd {
    Note(String),
    Measure(usize),
}

/// Shapes above a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AboveShape {
    TriangleUp,
    TriangleDown,
}

/// Shapes below a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BelowShape {
    ChevronLeft,
    ChevronRight,
}

/// Shapes around a head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadShape {
    Ring,
    DashedRing,
}

/// Size tier 1 to 4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tier(u8);

impl Tier {
    /// `Some` for 1 to 4.
    pub fn new(n: u8) -> Option<Tier> {
        (1..=4).contains(&n).then_some(Tier(n))
    }
    /// The tier number.
    pub fn get(self) -> u8 {
        self.0
    }
    /// The size of this tier's marks relative to tier 4, in both dimensions.
    pub fn scale(self) -> f32 {
        match self.0 {
            1 => 0.4,
            2 => 0.6,
            3 => 0.8,
            _ => 1.0,
        }
    }
}

/// The marks' items, per layout system.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkLayer {
    /// One item list per layout system, same order.
    pub systems: Vec<Vec<Item>>,
    /// Marks naming an unknown note or measure.
    pub skipped: usize,
    /// Replaced by a later mark in the same place for the same note.
    pub superseded: usize,
    /// Drawn outside the reserved room.
    pub overflowed: usize,
    /// One tag per item (tests only).
    #[cfg(feature = "test-hooks")]
    pub tags: Vec<Vec<ItemTag>>,
}

/// SVG export options.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SvgOptions {
    /// All roles in shades of grey.
    pub greyscale: bool,
    /// Outline every text frame.
    pub show_text_frames: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The width and staff space of a request after clamping.
    fn clamp(width: f32, staff_space: f32) -> (f32, f32) {
        let c = LayoutRequest {
            width,
            staff_space,
            reserve_mark_room: false,
        }
        .clamped();
        (c.width, c.staff_space)
    }

    #[test]
    fn invalid_values_become_the_minimum() {
        for bad in [0.0, -5.0, f32::NAN, f32::NEG_INFINITY, f32::INFINITY] {
            assert_eq!(clamp(bad, bad), (MIN_WIDTH, MIN_STAFF_SPACE));
        }
        assert_eq!(clamp(f32::INFINITY, 8.0).0, MIN_WIDTH);
    }

    #[test]
    fn staff_space_above_the_maximum_is_clamped() {
        assert_eq!(clamp(500.0, 100.0), (500.0, MAX_STAFF_SPACE));
        assert_eq!(clamp(500.0, f32::INFINITY).1, MIN_STAFF_SPACE);
        assert_eq!(clamp(500.0, 8.0), (500.0, 8.0));
    }

    #[test]
    fn tiers_scale() {
        assert!(Tier::new(0).is_none() && Tier::new(5).is_none());
        let s: Vec<f32> = (1..=4).map(|n| Tier::new(n).unwrap().scale()).collect();
        assert_eq!(s, [0.4, 0.6, 0.8, 1.0]);
    }
}

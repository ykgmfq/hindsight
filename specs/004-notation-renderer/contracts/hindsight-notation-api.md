# Contract: `hindsight-notation` library API

**Status**: Normative for this feature.
It replaces [002 contracts/notation-renderer.md](../../002-desktop-app/contracts/notation-renderer.md), which is now history.
Changes from that contract are listed in [research R3](../research.md#r3-public-api-refined-from-the-handed-over-contract).

The Rust signatures below are normative.
Field meanings and rules are in [data-model.md](../data-model.md).

## Crate

- `crates/hindsight-notation`, library only.
- Runtime dependency: `hindsight-core` (API ≥ 1.1.0), for `Notation` and its parts.
- No I/O, no fonts, no GUI, no threads, no global state.
  Every function is pure: its output depends only on its arguments.
- Feature `test-hooks` (tests only): item tags and the raster overlap check (`tiny-skia`).
- Ships `BRAVURA-OFL.txt`, the licence of the glyph outlines.

## API

```rust
use hindsight_core::Notation;

pub const DEFAULT_STAFF_SPACE: f32 = 8.0;
pub const MIN_STAFF_SPACE: f32 = 4.0;
pub const MAX_STAFF_SPACE: f32 = 32.0;
pub const MIN_WIDTH: f32 = 100.0;

// ---------- geometry ----------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point { pub x: f32, pub y: f32 }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect { pub x: f32, pub y: f32, pub width: f32, pub height: f32 }
impl Rect { pub fn contains(&self, p: Point) -> bool; }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCmd { MoveTo(Point), LineTo(Point), CubicTo(Point, Point, Point), Close }

// ---------- layout ----------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutRequest {
    pub width: f32,              // logical px available
    pub staff_space: f32,        // logical px per staff space (zoom)
    pub reserve_mark_room: bool, // report views: room for the largest marks, so marks never move the notation
}
impl Default for LayoutRequest;  // width MIN_WIDTH, DEFAULT_STAFF_SPACE, no reserved room

/// Never fails and never panics, for any notation the engine returns and any request.
pub fn layout(notation: &Notation, request: &LayoutRequest) -> Layout;

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub systems: Vec<System>,
    pub width: f32,              // > request width only when one measure is wider (FR-011)
    pub height: f32,
    pub staff_space: f32,        // after clamping
    pub reserve_mark_room: bool,
    // private: note index, skylines, reserved room
}

impl Layout {
    /// All note entries in reading order.
    pub fn notes(&self) -> impl Iterator<Item = &NoteEntry>;
    /// The entry of an engine note, if the layout has it.
    pub fn note(&self, note_id: &str) -> Option<&NoteEntry>;
    /// The note whose hit area contains the point, if any.
    pub fn note_at(&self, point: Point) -> Option<&NoteEntry>;
}

#[derive(Clone, Debug, PartialEq)]
pub struct System {
    pub measures: std::ops::Range<usize>,
    pub bounds: Rect,
    pub staff_top: f32,
    pub items: Vec<Item>,        // drawing order; role is always Role::Ink
    pub notes: Vec<NoteEntry>,   // reading order
}

#[derive(Clone, Debug, PartialEq)]
pub struct NoteEntry {
    pub note_id: String,         // engine ScoreNote.id; first head of a tie chain only
    pub order: usize,            // strictly increasing across the layout
    pub head: Rect,              // notehead bounds
    pub hit: Rect,               // contains head; hit areas never overlap
    pub measure_index: usize,
    pub system_index: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Glyph  { glyph: Glyph, origin: Point, staff_space: f32, role: Role },
    Line   { from: Point, to: Point, thickness: f32, dash: Option<f32>, role: Role },
    Fill   { path: Vec<PathCmd>, role: Role },
    Stroke { path: Vec<PathCmd>, thickness: f32, dash: Option<f32>, role: Role },
    /// The painter draws `text` in the system font at `size` px, vertically centred in `frame`,
    /// aligned by `align`, and shrinks it until it fits `frame`.
    Text   { text: String, frame: Rect, size: f32, align: Align, role: Role },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align { Start, Center, End }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role { Ink, Sharp, Flat, Early, Late, Attention }

/// SMuFL glyphs used by the renderer, with outlines from Bravura (SIL OFL 1.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Glyph { /* one variant per glyph of research R5 */ }
impl Glyph {
    /// Outline in staff spaces, y down, relative to the glyph origin.
    pub fn outline(self) -> &'static [PathCmd];
    /// Bounding box in staff spaces, relative to the glyph origin.
    pub fn bounds(self) -> Rect;
    /// The SMuFL name, e.g. "noteheadBlack".
    pub fn smufl_name(self) -> &'static str;
}

// ---------- marks ----------

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Above { note_id: String, shape: AboveShape, tier: Tier, role: Role },
    Below { note_id: String, shape: BelowShape, tier: Tier, role: Role },
    Head  { note_id: String, shape: HeadShape, role: Role },
    After { note_id: Option<String>, role: Role },   // None: before the first note
    Jump  { from: JumpEnd, to: JumpEnd, label: String, role: Role }, // label already translated
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JumpEnd { Note(String), Measure(usize) }  // measure index; stands for the measure's start

#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum AboveShape { TriangleUp, TriangleDown }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum BelowShape { ChevronLeft, ChevronRight }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum HeadShape  { Ring, DashedRing }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tier(u8);
impl Tier {
    pub fn new(n: u8) -> Option<Tier>;  // Some for 1..=4
    pub fn get(self) -> u8;
    pub fn scale(self) -> f32;          // 0.4, 0.6, 0.8, 1.0
}

/// Never changes the layout and never panics. Linear in the number of marks.
pub fn draw_marks(layout: &Layout, marks: &[Mark]) -> MarkLayer;

#[derive(Clone, Debug, PartialEq)]
pub struct MarkLayer {
    pub systems: Vec<Vec<Item>>,  // one list per layout system, same order
    pub skipped: usize,           // unknown note or measure (FR-021)
    pub superseded: usize,        // replaced by a later mark in the same place for the same note
    pub overflowed: usize,        // drawn outside the reserved room
}

// ---------- SVG ----------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SvgOptions { pub greyscale: bool, pub show_text_frames: bool }

/// A self-contained SVG document, byte-identical for identical input. For tests and review.
pub fn svg(layout: &Layout, marks: Option<&MarkLayer>, options: &SvgOptions) -> String;
```

## Guarantees

1. **Linking** (FR-014, SC-002): for every head with `continuation = false` in the notation, exactly one `NoteEntry` with its `note_id`; no other entries.
2. **Reading order** (FR-015): `order` is 0, 1, 2, … over `Layout::notes()`, following the key in [data-model.md](../data-model.md#noteentry).
3. **Hit areas** (FR-014a): each contains its head, and no two overlap.
4. **Width** (FR-009, FR-011): a system is wider than the request only if it holds one measure that does not fit on its own.
   At `DEFAULT_STAFF_SPACE` and 360 px, a measure of up to eight eighth notes fits a system (SC-005), with or without reserved room.
5. **Notation set** (FR-004, FR-005): exactly the elements of FR-004 are drawn; anything else in the score is ignored without failing.
6. **No overlaps** (FR-008, FR-019): no two notation items overlap except where joined by design; with reserved room, no mark overlaps a notation item or another mark, except a ring and its own note's items.
7. **Marks do not move notation** (FR-020): `draw_marks` takes `&Layout` and returns only new items.
8. **Colour** (FR-022, FR-023): items carry roles, never colours; every mark's direction is given by its shape and position.
9. **Determinism** (FR-025, FR-026): equal inputs give equal `Layout`, `MarkLayer` and SVG bytes, on every run and machine.
10. **Robustness** (SC-001, FR-012, spec Edge Cases): no function fails or panics on an inconsistent, empty or rest-only score, an invalid request, or a mark that names an unknown note or measure.
11. **Performance** (SC-003, SC-004): `layout` of a 3,000-note score in under 50 ms, and `draw_marks` with 3,000 marks in under 5 ms, in release on a typical laptop.
12. **Report-agnostic** (FR-024): no type in this API refers to takes, reports, analyses, cents, milliseconds, ratings or tier cut-offs.

## What the desktop app does with it

- Calls `layout` on resize and zoom with the widget width and its staff space, and `reserve_mark_room = true` in report views.
- Turns a report into `Mark`s (`present::marks`), mapping report measure numbers to indices through its `Notation`, and calls `draw_marks` when the pass, attempt or report changes.
- Paints `System.items`, then `MarkLayer.systems`, mapping each `Role` to the current style's colour, and fitting `Text` into its frame.
- Uses `note_at` for clicks, `notes()` for keyboard order, and `note(id)` to scroll to a note.

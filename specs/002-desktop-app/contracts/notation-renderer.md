# Contract: notation renderer the desktop app needs (`hindsight-notation`)

**Status**: History.
The renderer feature's [spec](../../004-notation-renderer/spec.md) and [API contract](../../004-notation-renderer/contracts/hindsight-notation-api.md) have taken over from this file, and the changes are listed in its [research R3](../../004-notation-renderer/research.md#r3-public-api-refined-from-the-handed-over-contract).
The text below is kept as it was handed over.

## Scope

- A library crate, `crates/hindsight-notation`, that lays out the engine's `Notation` as a deterministic display list.
- **Dependencies**: `hindsight-core` (types only) and nothing GUI-related.
  It has no GTK, no font loading and no I/O.
- **Drawing**: the crate does not draw on screen.
  The desktop app paints its output with GSK.
  An SVG writer is included for golden tests and debugging.
- **Notation subset**: exactly FR-004 of the [desktop app spec](../spec.md): one cello staff with clefs, key and time signatures, notes, rests, ties, accidentals, barlines, repeats, endings, and string and fingering marks, in systems that wrap with the given width.
  Stems, flags, beams, dots and tuplet numbers are drawn as part of the notes.
- **Annotations**: the crate also draws the deviation marks, from generic annotations the app passes in (shape, size tier, colour role, label).
  It places them clear of the notation, and the goldens show them.
- **Out of scope**: anything that knows about takes, reports or deviations.
  The crate never sees cents, milliseconds, ratings or report types.
  Turning a report into annotations, and choosing tier cut-offs, is the app's job.

## API (normative shape; the renderer feature may refine names, not content)

```rust
pub struct LayoutParams {
    pub width: f32,                 // available width, in logical px
    pub staff_space: f32,           // logical px per staff space (zoom)
    pub reserve_annotation_room: bool, // true for report views: room for tier-4 marks above and below every note,
                                       // so adding or changing annotations never moves the notation
}

pub fn layout(notation: &hindsight_core::Notation, params: &LayoutParams) -> Layout;

pub struct Layout {
    pub systems: Vec<System>,
    pub width: f32,                 // ≥ params.width only when one measure is wider (R5 of 002 research)
    pub height: f32,
}

pub struct System {
    pub measures: std::ops::Range<usize>,
    pub bounds: Rect,               // in layout coordinates (logical px)
    pub items: Vec<Item>,           // drawing order
    pub notes: Vec<NoteAnchor>,     // reading order
}

pub enum Item {
    Glyph { glyph: Glyph, origin: Point, scale: f32, role: Role },  // Glyph::outline() gives path commands
    Line  { from: Point, to: Point, thickness: f32, dash: Option<f32>, role: Role },
    Fill  { path: Vec<PathCmd>, role: Role },                        // beams, ties, brackets, mark shapes
    Stroke { path: Vec<PathCmd>, thickness: f32, dash: Option<f32>, role: Role }, // rings, arrows
    Text  { text: String, origin: Point, size: f32, role: Role },    // measure, volta and tuplet numbers, string numerals, fingerings, jump labels
}

/// Colour roles; the painter maps them to colours for the current style. Notation uses `Ink` only.
pub enum Role { Ink, Sharp, Flat, Early, Late, Attention }

pub struct NoteAnchor {
    pub note_id: String,            // engine ScoreNote.id (first head of a tie chain only)
    pub order: usize,               // strictly increasing reading order across the whole layout
    pub head: Rect,                 // notehead bounds: hit testing
    pub measure_index: usize,
}

/// One mark to draw on a laid-out score. Size and meaning are chosen by the caller.
pub enum Annotation {
    Above { note_id: String, shape: AboveShape, tier: Tier, role: Role },  // intonation
    Below { note_id: String, shape: BelowShape, tier: Tier, role: Role },  // onset
    Head  { note_id: String, shape: HeadShape, role: Role },               // wrong pitch, missed
    After { note_id: Option<String>, role: Role },                         // extra note: "+" after the note (or at the start)
    Jump  { from_note_id: String, to_note_id: String, label: String, role: Role }, // label already translated by the caller
}
pub enum AboveShape { TriangleUp, TriangleDown }
pub enum BelowShape { ChevronLeft, ChevronRight }
pub enum HeadShape  { Ring, DashedRing }
pub struct Tier(u8);                // 1–4; scales 0.4, 0.6, 0.8, 1.0 of the tier-4 size

/// Items to draw over each system, in the same order as `layout.systems`. Cheap: never re-lays out.
pub fn annotate(layout: &Layout, annotations: &[Annotation]) -> Vec<Vec<Item>>;

pub fn svg(layout: &Layout, overlay: Option<&[Vec<Item>]>) -> String;   // deterministic, for goldens and debugging
```

- **Colour**: items carry a `Role`, never a colour.
  The painter maps roles to colours for light, dark and high-contrast styles.
  Every shape differs by role-independent geometry, so direction never depends on colour (FR-030).
- **Annotations for unknown notes**: an annotation naming a note id not in the layout is skipped and counted in a debug assertion, never a panic.
- **Glyphs**: `Glyph` is an enum of the SMuFL glyphs used, with outlines extracted from Bravura (SIL OFL 1.1) into a checked-in, generated table.
  The licence ships in the crate, and the extraction script is build tooling (`uv` + fontTools).

## Requirements on the renderer feature

1. **Linking**: every engine note (non-continuation head with `note_id`) gets exactly one `NoteAnchor`.
   No anchor names an id absent from `Notation`.
2. **Determinism**: the same `Notation` and `LayoutParams` give a byte-identical `svg()`.
3. **Adaptivity**: systems wrap to `width`.
   At 360 logical px and the default staff space, a measure of up to eight eighth notes fits a system without horizontal overflow.
4. **Annotation placement**:
   - With `reserve_annotation_room`, `Above` and `Below` marks of every tier sit clear of every other item: fingering, string marks, ledger lines, beams, ties, and each other.
   - `Head` rings enclose the notehead and its accidental.
   - A `Jump` arrow sits above its measure and does not overlap volta brackets.
   - `annotate` never changes the layout, so switching passes or attempts in the app is a redraw only.
5. **Performance**: `layout` of a 3,000-note score in under 50 ms (release, typical laptop).
   This lets the app re-lay out on resize within SC-004.
6. **Inconsistent scores**: these are laid out as written.
   Measures that are too short or too long get their natural width and never fail.
7. **Tests**:
   - SVG goldens for every engine score fixture, plus focused fixtures for each FR-004 element.
   - Goldens with annotations: every shape and every tier, on dense passages (ledger lines, beams, fingerings).
   - Property tests: linking and reading order on all fixtures, and no overlap between annotation items and notation items.
   - A layout benchmark, and an `annotate` benchmark (3,000 annotations in under 5 ms).

## Layout approach (input from 002 research R5)

- Logarithmic duration spacing, greedy system filling with justification, and clef and key repeated at each system start.
- Stems follow MusicXML `<stem>`, or else the middle-line rule.
  Beams follow MusicXML `<beam>`, with slope clamped to one staff space.
- Accidentals follow MusicXML `<accidental>`, or else the key and measure context.
- Ties are drawn across systems as two halves.
- Repeat barlines have dots, and volta brackets are numbered.
- String marks are Roman numerals `I`–`IV`, fingering `0`–`4` and the thumb, placed above the note, between the staff and the annotation room.

## Annotation geometry (input from 002 research R6)

| Annotation | Shape | Position |
|---|---|---|
| `Above` `TriangleUp` / `TriangleDown` | filled triangle pointing up / down | above the note, outside fingering and string marks |
| `Below` `ChevronLeft` / `ChevronRight` | filled chevron pointing left / right | below the note, outside stems and beams |
| `Head` `Ring` | solid ring around head and accidental | on the head |
| `Head` `DashedRing` | dashed ring | on the head |
| `After` | small `+` | at the top line, halfway to the next note |
| `Jump` | arrow with label | above the from measure, pointing back (restart) or forward (skip) |

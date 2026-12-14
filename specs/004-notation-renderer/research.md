# Research: Notation Renderer

**Feature**: [spec.md](./spec.md) | **Plan**: [plan.md](./plan.md) | **Date**: 2026-12-14

Each entry records a decision, why it was made, and what else was considered.
Every open point in the Technical Context is settled here.
The handed-over requirements are in [002 contracts/notation-renderer.md](../002-desktop-app/contracts/notation-renderer.md), and the layout and mark approaches in [002 research R5 and R6](../002-desktop-app/research.md#r5-notation-layout).
This file takes over their detail.

## R1. Crate and dependencies

**Decision**: One new library crate, `crates/hindsight-notation`, in the existing workspace (`members = ["crates/*"]`).
Its only runtime dependency is `hindsight-core`, for the `Notation` types (engine API 1.1.0).
It has no other runtime dependency: no GUI, font, XML, SVG or hashing library.

Test-only dependencies:
- `tiny-skia`, an optional dependency enabled by the crate's `test-hooks` feature, which rasterises items for the overlap check (R15).
- `hindsight-core` with its full engine, to import fixture scores in tests.
  It is already the runtime dependency, so this adds nothing.

**Rationale**: The handed-over contract asks for a crate that builds and tests without GUI libraries (002 R19).
Everything it does is geometry over plain data, which the standard library covers.
Depending on `hindsight-core` for types means the crate also links FFmpeg, because the engine crate has no types-only feature.
That costs nothing extra: the desktop app links the engine anyway, CI already installs FFmpeg, and local builds already need `LIBRARY_PATH` set.
This feature does not change the engine (spec Assumptions), so a types-only split of `hindsight-core` is left out.

**Alternatives considered**:
- **A types-only feature in `hindsight-core`** (no FFmpeg): cleaner linking, but it changes the engine crate, which this feature rules out.
  It can be added later without touching this crate's API.
- **Copying the `Notation` types into this crate, or reading notation JSON**: a second definition that can drift from the engine's, which is what the engine contract's single-parse design exists to prevent (002 R3).
- **`kurbo`, `lyon` or `tiny-skia` at runtime** for paths and flattening: the renderer needs only cubic Béziers, flattening and bounds, which are a few dozen lines.
  A dependency would add surface for no gain (Principle V).

## R2. Where the notation comes from, and ordering with the engine run

**Decision**: The renderer takes `&hindsight_core::Notation` as delivered by the `003-engine-notation-api` run, as fixed in the engine's 1.1.0 contract and schema on that branch.
That run's spec, plan and tasks are written, and its code is not.
This feature's implementation starts after it merges.
Tests get notation the way the app does: they create an `Engine`, import a fixture with `import_score`, and call `Engine::notation`.

The 1.1.0 shape the renderer relies on, from the 003 contract and schema:
- `NotationMeasure { index, number, attributes, mid_attributes, barline_left, barline_right, elements }`, with `attributes` always set on measure 0.
- `NotationElement { voice, offset, duration, kind: rest | chord, whole_measure, note_type, dots, tuplet, grace, stem, beams, heads }`, sorted by offset, then voice in order of first appearance, then document order.
  A grace element has duration 0 and the offset of the note it precedes.
- `NoteHead { written, accidental, tie_start, tie_stop, note_id, continuation, string, fingering }`, with `note_id` always set (unpitched and cue notes are left out by the engine).
- `Barline { style, repeat, ending }` and `TimeSignature { beats, beat_type }`, reused from the score model.
- `note_type` includes `breve` and `128th`.
  `accidental` includes `natural_sharp`, `natural_flat` and `other`.

**Rationale**: Getting the notation through the engine in tests proves the renderer works on exactly what the app will pass, including the linking invariant.

**Alternatives considered**: Hand-built `Notation` values in tests.
They are kept for a few unit tests of single rules (for example accidental derivation), but every fixture-level test goes through the engine.

## R3. Public API, refined from the handed-over contract

**Decision**: The API in [contracts/hindsight-notation-api.md](./contracts/hindsight-notation-api.md) keeps the handed-over content and refines it as follows:

| Handed over | Now | Why |
|---|---|---|
| `LayoutParams { width, staff_space, reserve_annotation_room }` | `LayoutRequest { width, staff_space, reserve_mark_room }` | The spec's terms (layout request, marks). |
| `NoteAnchor { note_id, order, head, measure_index }` | `NoteEntry { …, hit, system_index }` | Hit area (clarification 2026-12-14, FR-014a). The system index saves the app a search. |
| `Item::Text { text, origin, size, role }` | `Item::Text { text, frame, size, align, role }` | The text box the painter must fit the text into (clarification 2026-12-14, FR-023a). |
| `Annotation` | `Mark` | The spec's term. |
| `Jump { from_note_id, to_note_id, … }` | `Jump { from: JumpEnd, to: JumpEnd, … }` with `JumpEnd::Note(id)` or `JumpEnd::Measure(index)` | Jumps without note ids (clarification 2026-12-14). A measure is named by its index, which is unique, while measure numbers can repeat. The app maps the report's measure number to an index through the `Notation` it already holds. |
| `annotate(&Layout, &[Annotation]) -> Vec<Vec<Item>>` | `draw_marks(&Layout, &[Mark]) -> MarkLayer` | `MarkLayer` adds the counts the spec asks for: skipped marks (FR-021), plus superseded and overflowing ones (R12). |
| `svg(&Layout, Option<&[Vec<Item>]>)` | `svg(&Layout, Option<&MarkLayer>, &SvgOptions)` | Greyscale export for SC-010, and optional text-box outlines for debugging. |
| – | `Layout::note(id)`, `Layout::note_at(point)`, `Layout::notes()` | Lookups the app needs for selection, so it does not rebuild them. |

The `Notation` stays borrowed: a `Layout` owns no part of it, and holds only the strings it outputs (note ids, text).

**Rationale**: The contract allows names to be refined, not content.
Each change above adds what a clarification requires or uses the spec's vocabulary.

## R4. Coordinates and units

**Decision**:
- Output is in logical pixels, with the origin at the top-left of the layout and y pointing down, as in GSK and SVG.
- Public numbers are `f32`, as in the handed-over contract and in GSK.
- Inside, layout works in staff spaces and converts to pixels once per item when it is emitted.
- Glyph outlines are stored in staff spaces, y down, with the origin at the SMuFL glyph origin.
  `Item::Glyph` carries the pixel origin and the staff space in pixels, and the painter scales the outline.

**Rationale**: Engraving rules are stated in staff spaces (Bravura's engraving defaults are too).
Emitting pixels means the painter and the SVG writer do no layout arithmetic.

## R5. Glyphs: Bravura outlines as a generated table

**Decision**:
- `tools/extract_glyphs.py` in the crate is a `uv` script with inline dependencies (PEP 723: `fontTools`).
  It reads a local `Bravura.otf` and `bravura_metadata.json` of a pinned Bravura release, checks both files' SHA-256 against values in the script, and writes `src/glyph/table.rs`.
  The developer downloads the two files from the release named in the script.
  The font is not checked in.
- The table holds, per glyph: its SMuFL name, its outline as path commands in staff spaces, y down (font units ÷ 250, y negated, quadratic curves raised to cubics), its bounding box (`glyphBBoxes`), and the anchors the layout uses (`stemUpSE`, `stemDownNW`, from `glyphsWithAnchors`).
- It also holds Bravura's `engravingDefaults` the layout uses: staff line, stem, beam, ledger line, leger extension, thin and thick barline, barline separation, repeat dot separation, tie mid-thickness and end thickness, bracket thickness.
- `Glyph` is a Rust enum with one variant per extracted glyph.
- The SIL Open Font License text ships in the crate as `BRAVURA-OFL.txt`, and the generated table's header names the Bravura version and the licence.

**Glyph set** (SMuFL names):
- Clefs: `gClef`, `fClef`, `cClef`, `gClef8vb`, and `gClefChange`, `fClefChange`, `cClefChange` for clef changes inside a measure (the small treble-8vb change uses `gClef8vb` at the change scale).
- Noteheads: `noteheadDoubleWhole`, `noteheadWhole`, `noteheadHalf`, `noteheadBlack`.
- Flags: `flag8thUp` to `flag128thUp`, `flag8thDown` to `flag128thDown`.
- Rests: `restDoubleWhole`, `restWhole`, `restHalf`, `restQuarter`, `rest8th` to `rest128th`.
- Accidentals: `accidentalSharp`, `accidentalFlat`, `accidentalNatural`, `accidentalDoubleSharp`, `accidentalDoubleFlat`, `accidentalNaturalSharp`, `accidentalNaturalFlat`.
- Time signatures: `timeSig0` to `timeSig9`.
- Dots: `augmentationDot`, `repeatDot`.
- Fingering: `fingering0` to `fingering4`, and `stringsThumbPosition` for the thumb.

Text that the spec lists as text (measure numbers, ending numbers, tuplet numbers, string numerals, jump labels) is not drawn with glyphs (R10).

**Rationale**: Outlines as data mean the renderer loads no font, does no I/O and needs nothing installed (FR-003).
The SHA-256 check makes regeneration reproducible: the same release always gives the same table, so goldens stay stable.
The constitution allows any tooling for build scripts, and `uv` is the project's Python tool.

**Alternatives considered**:
- **Parsing the font at runtime** (`ttf-parser`): a dependency, and the font file has to ship as an asset that is read or embedded.
- **Leland or Petaluma**: Bravura is the SMuFL reference font, with the most complete metadata, and the one 002 R2 chose.
- **Checking in the font**: about 500 KB of binary that the build never reads.

## R6. Horizontal spacing

**Decision**:
- **Columns**: within a measure, every distinct offset that has an element in any voice forms a column.
  Grace notes get columns of their own just before their main note's column.
  Mid-measure clef changes get a column at their offset, before the notes at that offset.
- **Ideal space after a column**: `space(d) = 1.2 + 1.0 × log2(d / d_min)` staff spaces, where `d` is the shortest duration starting in that column (the time to the next column, for the last one, the time to the measure's end) and `d_min` is a sixteenth.
  It is clamped below at 1.2 staff spaces.
  So a quarter gets about 3.2 staff spaces and a half about 4.2: a longer note gets more space, growing more slowly than its duration (FR-010).
- **Minimum widths**: each column is at least as wide as its contents: accidentals (stacked, R8), heads (including a second-column head of a chord with a second), dots, and with reserved room, the widest tier-4 mark and the gap for one "+" (R12).
  Its ideal space never goes below its content width plus 0.5 staff space.
- **Measure parts**: a measure's width is its left barline (or repeat), any attribute change at its start (clef, key, time), its columns, and its right barline.
  A measure with no elements gets a minimum width of 4 staff spaces (empty measures, rest-only scores).
  A whole-measure rest gets a column of 4 staff spaces, whatever the time signature, and is centred (spec Edge Cases).
- **Inconsistent measures** are spaced by their content, never by the time signature, so they get their natural width (FR-012).
- **Deterministic log**: `log2` is computed by the crate's own `detmath::log2`, which uses only IEEE-754 operations that are exactly rounded (addition, multiplication, division, square root) and bit manipulation (R13).

**Rationale**: Logarithmic spacing is the standard engraving rule and was chosen in 002 R5.
Columns shared by voices keep simultaneous notes aligned.
A content-width floor makes "no overlap" a property of the spacing, not something to repair afterwards.

**Alternatives considered**: Gourlay-style spring spacing over the whole system (better optical balance, more code), and linear spacing (wastes width on long notes, crowds short ones).

## R7. Systems, justification and system starts

**Decision**:
- Measures fill systems greedily, in order, up to the available width (FR-009).
- Each system starts with its clef and key signature, and the first system also with the time signature.
  A clef, key or time change at the first measure of a system is drawn in that system's start, not repeated (spec Edge Case "Clef or key change at a system break").
- Every system but the last is stretched to the full width: the slack is spread over the columns in proportion to their ideal space, so short notes stretch less than long ones.
  The last system keeps its natural width.
- A measure that does not fit an empty system on its own gets a system of its own at its natural width.
  The layout's width is then the widest system (FR-011).
- The measure number is printed as the measure's `number` string, above the staff at the start of every system except the first (FR-004, clarification 2026-12-14).
- **Vertical**: each system's height comes from its notation skyline (R12) plus, with reserved room, the mark room.
  Systems are stacked with a gap of 2 staff spaces between the lowest point of one and the highest point of the next.
- **Cautionary** clefs, keys and times at the end of a system and courtesy accidentals are not drawn (spec Assumptions).

**Rationale**: As chosen in 002 R5.
Greedy breaking is linear and adequate for single-staff exercises and pieces of up to about 3,000 notes; optimal breaking is out of scope (spec Assumptions).

## R8. Vertical placement: pitches, stems, beams, voices, accidentals

**Decision**:
- **Staff positions** come from the written pitch and the clef in force (bass F/4, tenor C/4, treble G/2, treble 8vb G/2 with octave change −1, drawn as written).
  Ledger lines are drawn for every head outside the staff, extending `legerLineExtension` beyond the head on each side.
- **Stems**: the element's `stem` when given (`none` draws no stem), otherwise the middle-line rule (down on or above the middle line, up below it; a chord uses the head farthest from the middle line).
  With two voices in a measure, voice order 1 points up and voice order 2 down, unless the score says otherwise (FR-007).
  Stems are 3.5 staff spaces long, lengthened so that a note beyond the staff reaches the middle line.
- **Beams** follow `beams` (begin, continue, end, forward and backward hook) per level.
  A beam group's slope follows its first and last notes and is clamped to at most one staff space over the group (FR-007).
  All stems in the group are lengthened to reach the beam.
  Beam thickness and level spacing come from Bravura's engraving defaults.
  An element with a flaggable type and no beams gets a flag.
- **Dots** sit to the right of the head, in a space (moved up from a line).
- **Tuplets**: the number (as text, R10) sits centred over the group on the stem side.
  A bracket is drawn when the group is not fully beamed.
- **Chords**: heads share one stem.
  A second (two heads a step apart) puts one head on the other side of the stem.
- **Two voices**: rests of voice 1 move up and rests of voice 2 move down by two staff spaces, so they do not collide (spec Edge Cases).
- **Grace notes**: drawn at 0.6 of normal size, with a slash through the stem and flag when `grace.slash` is set.
- **Accidentals** (FR-006):
  - A head's `accidental` is drawn when present.
    `other` is drawn as the accidental that matches the head's `alter`.
  - When absent, the accidental is derived: the expected alteration of a staff step comes from the key signature, overridden by any earlier accidental on that step and octave in the same measure.
    A head whose `alter` differs from the expected one gets the matching accidental.
    A tied continuation never gets a derived accidental.
  - In a chord, accidentals are stacked in columns from the right, the topmost head nearest the head, so they never overlap (spec Edge Cases).
- **Key signatures**: sharps and flats at their standard positions for the clef.
  A key change that removes accidentals is preceded by naturals for the removed ones (FR-004).
- **Time signatures**: numerals (`timeSig0` to `timeSig9`).
  The engine's notation does not say whether a score uses common or cut time, so those symbols are not drawn (spec Assumptions).

## R9. Ties, barlines, repeats and endings

**Decision**:
- **Ties** are filled crescent shapes (two cubic Béziers) from head to head, curving away from the stem.
  A tie whose end lies in a later system is drawn as two halves: to the end of the first system, and from the start of the next.
  A tie with `tie_start` and no later head that stops it is drawn as a short curve of 2 staff spaces (spec Edge Cases).
- **Barlines**: a measure's `barline_right` (or the measure boundary) gives regular, `light-light` (double) and `light-heavy` (final).
  Repeat barlines get two `repeatDot`s in the middle spaces.
  An end repeat at the end of a system and a start repeat at the start of the next are each drawn in full.
- **Endings**: a bracket starts at the `start` measure, carries its numbers as text ("1.", "1, 2."), and ends at the `stop` (closed, with a down hook) or `discontinue` (open) measure.
  A bracket over several systems is drawn in parts, one per system, each with the numbers on the first part only.

## R10. Text and text boxes

**Decision**:
- Text items are measure numbers, ending numbers, tuplet numbers, string numerals (`I` to `IV`) and jump labels.
  Fingerings are glyphs (R5).
- Each text item has a frame: a rectangle the renderer reserved for it, plus its font size and horizontal alignment in the frame.
  The painter draws the text in the system font, vertically centred, and shrinks it until it fits the frame (FR-023a).
- **Width estimate**: 0.6 em per character for characters below U+0800 (Latin, Greek, Cyrillic, Hebrew, Arabic, digits), and 1.0 em for all others (CJK and other wide scripts), plus 0.2 em.
  The frame's height is 1.3 em.
  Characters are counted as Unicode scalar values, so no shaping is needed.
- Overlap checks (FR-008, FR-019) use frames, never text shapes.
- The SVG writer emits `<text>` at the item's size, centred in the frame, and can outline the frames for debugging.

**Rationale**: The renderer cannot measure the painter's font without loading fonts, which FR-003 forbids.
A generous estimate keeps shrinking rare and slight, while the frame makes the no-overlap guarantee hold for any real font.

**Alternatives considered**: As in the clarification: an estimate without a frame (real fonts can overlap), and text drawn as outlines (needs a text font covering every translation's script).

## R11. Note entries, reading order and hit areas

**Decision**:
- **Entries**: one per head with `continuation = false` (FR-014).
  Continuation heads produce no entry.
- **Reading order** (FR-015): heads are sorted by the key (measure index, offset, grace before main, voice order, position among the graces before that note, written pitch from low to high), then numbered from 0.
  Written pitch is compared as `12 × octave + semitone(step) + alter`, and then by staff position, so the order is total.
- **Notehead bounds**: the head glyph's bounding box at its drawn position (grace heads at their smaller size).
- **Hit areas** (FR-014a):
  - Horizontally, a head's hit area reaches from halfway to the previous column of the same system to halfway to the next one.
    The first column reaches to the system's left edge and the last to its right edge.
  - Vertically, it covers the system's full height.
    When several heads share a column (a chord, or two voices at the same offset), the column is split at the midpoints between their head centres, so each head's area contains its own head.
  - Hit areas therefore tile each system's note columns and never overlap.
- **Lookups**: `Layout::note(id)` uses an index from note id to entry, built once per layout.
  `Layout::note_at(point)` finds the system by y, then the entry by x and y, using binary search.

**Rationale**: Columns make hit areas follow the music's rhythm, as a player expects, and the split guarantees that every point maps to at most one note.

## R12. Mark placement

**Decision**:
- **Skylines**: for each system, the layout records two skylines over x, in bins of 0.1 staff space: the topmost and the bottommost point of any notation item in each bin.
  They are built from the same outlines that are drawn (glyph outlines flattened, beams and ties as polygons, text as frames), so placement and drawing agree.
  `draw_marks` reads them and never changes the layout (FR-020).
- **Sizes** (tier 4, in staff spaces): triangle 1.2 wide and 1.0 tall, chevron 1.0 wide and 1.2 tall, "+" 0.9 square, and a gap of 0.3 to anything else.
  Tiers 1 to 3 scale both dimensions by 0.4, 0.6 and 0.8 (FR-017).
  Tiers differ by at least 20% of the tier-4 size in each dimension, so neighbouring tiers can be told apart by size alone.
- **Above and below** (FR-018): a mark is centred on its head's x.
  It sits a gap beyond the skyline over its own x-range (above: the top skyline, which includes fingerings, string numerals, ledger lines, stems, beams and ties; below: the bottom skyline).
  Marks for the heads of a chord stack outward from the staff, the lower head's mark nearer the staff.
- **Rings**: an ellipse around the union of the head and its accidental, padded by 0.25 staff space.
  A dashed ring uses a dash of 0.4 staff space.
  A ring may touch only its own note's items (head, accidental, stem, ledger lines, dots, ties), which are joined by design.
- **"+" marks**: centred halfway between the note's column and the next column in the same system (the first note's column and the system start, for a "+" with no note).
  Several for the same note are spaced evenly in that gap, and shrink together, down to 0.5 of their size, if the gap is too narrow.
  Each sits at the top staff line if that space is free, or else just above the top skyline in the gap.
- **Jumps**: a horizontal arrow 3 staff spaces long with its label frame beside it, above the start measure, at the start's note or at the measure's start.
  It points left when the target comes earlier in the written order (or is the same place) and right when it comes later.
  Arrows go in lanes above the above-mark room, clear of ending brackets; a jump that would overlap an earlier one moves up a lane.
- **Reserved room** (FR-013) is computed from the notation alone:
  - above each note's column, room for as many stacked tier-4 triangles as the column has heads;
  - below it, the same for chevrons;
  - between two columns, room for one "+" at full size;
  - above each system, two jump lanes.
  So the space the notation takes never depends on which marks are drawn.
- **Several marks in one place for one note**: the last one given is drawn, and the others are counted as superseded (spec Edge Cases).
- **Overflow**: a mark that cannot be placed inside the reserved room is still drawn, at the nearest clear place outward, and counted as overflowing.
  With reserved room this only happens with a third jump lane over one stretch of a system, or a "+" group that needs to shrink below 0.5.
  Tests assert zero overflow on every fixture and mark set.
- **Without reserved room**: the same rules apply.
  Marks stay clear of their own system's notation and may reach into the gap towards a neighbouring system (spec Edge Cases).
- **Cost**: building the note-id index and skylines is part of `layout`.
  `draw_marks` does one lookup and a skyline query per mark, which is linear in the number of marks (SC-004).

**Rationale**: Skylines are the standard way to keep added symbols clear of the notation (LilyPond uses them).
Deriving the reserved room from the notation alone makes FR-020 a property of the design.
Counting superseded and overflowing marks keeps every compromise visible to tests.

**Alternatives considered**:
- **One fixed band above and below each system**: simpler, but marks float far from low notes and waste height in report views.
- **Bounding boxes instead of skylines**: a sloped beam's box covers its whole group, pushing marks needlessly far out.

## R13. Determinism

**Decision**: The same notation, request and marks give the same layout, marks and SVG bytes on every run and machine (FR-025, FR-026).
To get there:
- No iteration over hash maps or sets in anything that produces output.
  Hash maps are used for lookups only, and sorting uses total orders with explicit tie-breaks.
- No `libm` functions (`ln`, `log2`, `sin`, `cos`, `pow`), whose results differ between C libraries and platforms.
  `detmath::log2` is implemented with exactly rounded operations only, and circles and ellipses use the fixed Bézier constant 0.5523.
- No fused multiply-add is introduced by hand, and Rust does not contract floating-point expressions on its own.
- The SVG writer prints every number with exactly two decimals, normalises `-0.00` to `0.00`, and writes elements and attributes in a fixed order.
  It writes no timestamps, random ids or environment data.

**Rationale**: Goldens are compared byte for byte in CI (ubuntu, x86_64) and on developer machines (Fedora, possibly aarch64).
Exactly rounded IEEE operations give identical results everywhere.

**Alternatives considered**: Rounding output to a coarse grid (hides differences, but a value near a rounding boundary can still flip), and fixed-point arithmetic throughout (heavy).

## R14. SVG export

**Decision**:
- `svg()` writes one self-contained SVG 1.1 document: a `<defs>` block with one `<path>` per glyph used (in first-use order), `<use>` elements that place them, `<path>` and `<line>` elements for shapes, and `<text>` for text.
- Colour roles map to a fixed palette in the writer: ink black, sharp red-orange, flat blue, early purple, late teal, attention magenta.
  With `SvgOptions::greyscale` all roles map to shades of grey, for the greyscale review (SC-010).
- `SvgOptions::show_text_frames` outlines every text frame.
- The image is for tests and review only (FR-026): it is not part of the app's display path.

## R15. Testing

**Decision**:
- **Fixtures**:
  - every engine score fixture in `crates/hindsight-core/tests/fixtures/scores` that imports (with the parts chosen as the engine tests choose them);
  - focused fixtures in `crates/hindsight-notation/tests/fixtures/scores`, generated by a `uv` script (`gen_scores.py`), one per element of FR-004 and per spec edge case, as listed in [data-model.md](./data-model.md#fixtures).
- **Goldens** (FR-027): `tests/golden/<fixture>[-<variant>].svg` for each fixture at 360 px and at 1000 px with the default staff space, with and without reserved room.
  The mark goldens put every mark kind at every tier on the dense fixtures, also in greyscale.
  A test compares the output with the golden byte for byte.
  Setting `HINDSIGHT_BLESS=1` rewrites the goldens, and the diff is reviewed in the commit.
- **Property tests over all fixtures and both widths** (FR-028):
  - note entries: every engine note exactly once, at a non-continuation head, no unknown ids, strictly increasing order, hit areas contain their heads and never overlap (SC-002);
  - layout rules: no system wider than the width unless it holds one measure, clef and key at every system start, measure numbers on every system but the first, every measure in exactly one system and in order;
  - notation overlaps (FR-008) and mark overlaps (FR-019, SC-006) through the `test-hooks` check below;
  - marks: the notation is identical with and without marks (SC-007); unknown notes and measures are skipped and counted; zero overflow with reserved room;
  - robustness: invalid widths and staff spaces, inconsistent and empty measures never fail (SC-001).
- **Overlap check** (`test-hooks` feature): each item carries a private tag (what it is and which element owns it).
  The check rasterises every item into its own mask at 8 pixels per staff space with `tiny-skia`, and reports every pair of masks that share pixels, except pairs joined by design: a stem and its heads, a beam and its stems, a ledger line and its head, a flag and its stem, a ring and its own note's items.
  Rasterising is independent of the skyline code, so placement is not checked with itself.
- **Determinism**: export each fixture twice in one test, and compare with the goldens written by an earlier run (SC-008).
- **Performance** (SC-003, SC-004): `tests/perf.rs`, `#[ignore]`, run in release, as in `hindsight-core`.
  It builds a 3,000-note score by repeating a dense measure, imports it, and asserts layout under 50 ms and 3,000 marks under 5 ms (median of 20 runs).
- **Manual review**: `tests/manual/cellist-review.md` lists the goldens to review against the source scores (SC-009) and the greyscale mark goldens (SC-010), with a sign-off table.

**Rationale**: Goldens catch any drawing change (US5), properties catch rule violations that a reviewer could miss, and the raster check catches overlaps in curves and slanted shapes that boxes would over- or under-report.

**Alternatives considered**: PNG goldens (depend on the rasteriser version), and a reviewer-only overlap check (not repeatable).

## R16. Default staff space and the limits of a request

**Decision**:
- `DEFAULT_STAFF_SPACE` = 8 logical px, so a staff is 32 px tall (about 8.5 mm on a 96 dpi screen, close to printed music).
- A staff space is clamped to 4–32 px, and a width to at least 100 px.
  Zero, negative and non-finite values become the minimum (spec Edge Cases), and values above the maximum staff space become the maximum.
  The app chooses its zoom range inside these limits.
- **SC-005 check**: at 8 px, 360 px is 45 staff spaces.
  A system start with clef and a seven-sharp key takes about 10 staff spaces.
  Eight beamed eighths with an accidental each, at the reserved-room minimum of about 2.3 staff spaces per column plus accidentals, take about 30, and barlines and margins 2.
  That is 42 staff spaces, so the worst case fits with and without reserved room.

**Rationale**: SC-005 is stated for the default size, so the default has to satisfy it in the worst case of the notation set.

## R17. Performance approach

**Decision**: Layout is one pass per measure (columns, items, skylines) plus one pass to break and justify systems.
Every step is linear in the number of elements, apart from sorting the elements of one column, which is small.
Items are pushed into vectors sized from the element count.
Glyph outlines are `'static` data that items refer to, so no outline is copied.
The 3,000-note score lays out in well under the 50 ms budget on this design.
The engine's `notation` call (under 10 ms, its own requirement) is outside the budget.

**Rationale**: The budget allows about 16 µs per note.
A linear design with no per-note allocation beyond its items fits easily, and the perf test guards it.

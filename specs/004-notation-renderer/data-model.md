# Data Model: Notation Renderer

**Feature**: [spec.md](./spec.md) | **Plan**: [plan.md](./plan.md) | **Date**: 2026-12-14

The Rust signatures are normative in [contracts/hindsight-notation-api.md](./contracts/hindsight-notation-api.md).
This file describes the entities, their rules and how they relate.
The input, `hindsight_core::Notation`, is defined by the engine's 1.1.0 contract and is not repeated here ([research R2](./research.md#r2-where-the-notation-comes-from-and-ordering-with-the-engine-run)).

## Overview

```text
Notation (engine, read-only) ──┐
LayoutRequest ─────────────────┴─► layout() ─► Layout ──1:n── System ──1:n── Item
                                                 │               └──1:n── NoteEntry ──1:1── engine ScoreNote (by note_id)
                                                 └── (private) note index, skylines, reserved room
Layout + [Mark] ─► draw_marks() ─► MarkLayer ──1:n (one per System)── Item
Layout + MarkLayer? + SvgOptions ─► svg() ─► String
```

Nothing has state over time: every value is built by one call, is immutable, and is dropped by the caller.

## Input

### LayoutRequest

| Field | Type | Rules |
|---|---|---|
| `width` | logical px | Clamped to ≥ `MIN_WIDTH` (100). Zero, negative or non-finite → `MIN_WIDTH`. |
| `staff_space` | logical px per staff space (zoom) | Clamped to `MIN_STAFF_SPACE`–`MAX_STAFF_SPACE` (4–32). Zero, negative or non-finite → `MIN_STAFF_SPACE`. Default `DEFAULT_STAFF_SPACE` (8). |
| `reserve_mark_room` | bool | True for report views (FR-013). |

The clamped values are what the layout uses, and `Layout` reports them.

## Output of `layout`

### Layout

| Field | Rules |
|---|---|
| `systems` | In order. Every measure of the notation is in exactly one system, and the systems' measure ranges are consecutive and cover `0..measures.len()`. |
| `width` | The widest system's width. Equals the requested width when the score has more than one system, unless one system holds a single measure wider than the request (FR-011). |
| `height` | From the top of the first system to the bottom of the last. |
| `staff_space`, `reserve_mark_room` | The values used, after clamping. |
| *private* | Note-id index, per-system skylines and reserved-room bands, used by `note`, `note_at` and `draw_marks`. |

### System

| Field | Rules |
|---|---|
| `measures` | Range of measure indices. Never empty. |
| `bounds` | Rectangle of the system, including mark room when reserved. Systems do not overlap. |
| `staff_top` | y of the top staff line. The five lines are `staff_top + k × staff_space`, k = 0..4. |
| `items` | Notation items in drawing order (staff lines first, then barlines, then per measure left to right). Every item's role is `Ink`. |
| `notes` | Note entries of the system, in reading order. |

A system that is not the last is exactly `Layout.width` wide (justified, FR-009), unless it is a single over-wide measure.
Every system starts with clef and key signature; the first also with the time signature.
Every system except the first carries the measure number of its first measure as a text item.

### Item

One thing to draw, with a colour role (FR-002, FR-023).

| Kind | Fields | Used for |
|---|---|---|
| `Glyph` | `glyph`, `origin`, `staff_space` (scale), `role` | clefs, heads, flags, rests, accidentals, time digits, dots, fingerings, thumb sign |
| `Line` | `from`, `to`, `thickness`, `dash`, `role` | staff lines, ledger lines, stems, barlines, bracket and arrow shafts |
| `Fill` | `path`, `role` | beams, ties, mark triangles, chevrons and "+", arrow heads |
| `Stroke` | `path`, `thickness`, `dash`, `role` | rings, dashed rings, ending brackets, tuplet brackets |
| `Text` | `text`, `frame`, `size`, `align`, `role` | measure, ending and tuplet numbers, string numerals, jump labels |

Rules:
- Coordinates are logical px in layout space (origin top-left, y down).
- A `Text` item's `frame` is the box the painter must fit the text into, shrinking it if needed (FR-023a).
  Overlap rules treat the frame as the item's extent.
- `Glyph::outline()` gives path commands in staff spaces, y down, relative to the glyph origin; the painter scales them by `staff_space`.
- Each item also carries a private tag (kind and owning element), exposed only with the `test-hooks` feature, for the overlap check.

### NoteEntry

Where one engine note is drawn (FR-014, FR-014a).

| Field | Rules |
|---|---|
| `note_id` | The engine `ScoreNote.id` of a head with `continuation = false`. Exactly one entry per such head; none for continuation heads. |
| `order` | Reading order, from 0, strictly increasing across the whole layout (FR-015). |
| `head` | The notehead's bounds as drawn. |
| `hit` | Contains `head`. Spans the system's height, from halfway to the previous column to halfway to the next (the system edges for the first and last), split vertically between heads that share the column. No two hit areas overlap. |
| `measure_index` | Index of the measure holding the head. |
| `system_index` | Index of the system holding the head. |

**Reading-order key**, compared in this order:
1. measure index;
2. offset in the measure;
3. grace notes before the main note they precede;
4. voice, in order of first appearance in the measure;
5. among several grace notes before one note, document order;
6. written pitch, low to high (`12 × octave + semitone(step) + alter`, then staff position).

## Input of `draw_marks`

### Mark

A request to draw one sign for a note or between two places (FR-016).
It carries no measured value (FR-024).

| Kind | Fields | Placement (FR-018) |
|---|---|---|
| `Above` | `note_id`, `shape` (`TriangleUp`, `TriangleDown`), `tier`, `role` | Above the note's column, beyond the top skyline (fingerings, string marks, ledger lines, stems, beams, ties). |
| `Below` | `note_id`, `shape` (`ChevronLeft`, `ChevronRight`), `tier`, `role` | Below the note's column, beyond the bottom skyline (stems, beams, ledger lines). |
| `Head` | `note_id`, `shape` (`Ring`, `DashedRing`), `role` | Ellipse around the head and its accidental. |
| `After` | `note_id` (none = before the first note), `role` | "+" at the top staff line, halfway to the next column. |
| `Jump` | `from`, `to` (`JumpEnd`), `label`, `role` | Arrow above the start measure, pointing back or forward, label beside it. |

### JumpEnd

`Note(note_id)` or `Measure(index)`.
A measure end stands for the start of that measure.
Direction compares the two ends by (measure index, offset), where a measure end has offset 0.
An equal or earlier target points back (a restart); a later one points forward (a skip).

### Tier

1 to 4; the scale is 0.4, 0.6, 0.8 and 1.0 of the tier-4 size (FR-017).
Built only through `Tier::new`, which rejects other values.

### Role

`Ink`, `Sharp`, `Flat`, `Early`, `Late`, `Attention`.
Notation uses `Ink` only.
The renderer attaches no meaning to a role (FR-023).

## Output of `draw_marks`

### MarkLayer

| Field | Rules |
|---|---|
| `systems` | One item list per system of the layout, in the same order. Items are `Fill`, `Stroke`, `Line` and `Text` with the marks' roles. |
| `skipped` | Marks naming a note or measure the layout does not contain (FR-021). |
| `superseded` | Above, below or head marks replaced by a later mark in the same place for the same note (spec Edge Cases). |
| `overflowed` | Marks drawn outside the reserved room because they did not fit. Zero on every fixture with reserved room. |

**Invariants**:
- `draw_marks` takes `&Layout`: the layout's items and entries are unchanged (FR-020, SC-007).
- With `reserve_mark_room`, no mark item overlaps a notation item or another mark item, apart from a ring and its own note's items (FR-019, SC-006).
- The same layout and marks give an equal `MarkLayer` (FR-025).

## SvgOptions

| Field | Default | Effect |
|---|---|---|
| `greyscale` | false | All roles map to shades of grey (SC-010 review). |
| `show_text_frames` | false | Outlines every text frame (debugging). |

## Constants

| Name | Value | Source |
|---|---|---|
| `DEFAULT_STAFF_SPACE` | 8.0 px | [research R16](./research.md#r16-default-staff-space-and-the-limits-of-a-request) |
| `MIN_STAFF_SPACE`, `MAX_STAFF_SPACE` | 4.0, 32.0 px | R16 |
| `MIN_WIDTH` | 100.0 px | R16 |
| Tier-4 triangle, chevron, "+" | 1.2 × 1.0, 1.0 × 1.2, 0.9 × 0.9 staff spaces | [research R12](./research.md#r12-mark-placement) |
| Mark gap | 0.3 staff space | R12 |
| Jump lanes reserved per system | 2 | R12 |

## Internal structures

These are not public, but tasks and tests refer to them.

| Structure | Holds | Rules |
|---|---|---|
| **Context** | Clef, key, time in force; per-measure accidental memory (step + octave → alter) | Reset per measure for accidentals. Updated by `attributes` and `mid_attributes` in offset order. |
| **Column** | Offset, elements starting there (all voices), grace flag, minimum width, ideal space, final x | Ordered by offset, grace columns before their main column. |
| **MeasureBox** | Start part (barline, attribute changes), columns, end barline, natural width | Natural width = sum of parts; ≥ 4 staff spaces when empty. |
| **Skyline** | Per system, top and bottom y per 0.1-staff-space bin | Built from the outlines of every notation item. Queried by `draw_marks`. |
| **ReservedRoom** | Per column: above and below heights for stacked tier-4 marks; per gap: one "+"; per system: two jump lanes | Computed from notation only, so independent of marks. |

## Fixtures

Focused fixtures in `crates/hindsight-notation/tests/fixtures/scores`, generated by `gen_scores.py`.
The expected drawing of each is reviewed in its golden, and the properties of [research R15](./research.md#r15-testing) run over all of them.

| Fixture | Covers |
|---|---|
| `clefs.musicxml` | bass, tenor, treble, treble 8vb; changes at measure start and inside measures |
| `keys_times.musicxml` | key signatures with up to 7 sharps and flats, changes to fewer accidentals (cancelling naturals), time changes |
| `durations.musicxml` | breve to 128th notes and rests, single and double dots |
| `beams.musicxml` | eighth to 32nd beams, several levels, forward and backward hooks, steep groups (slope clamp), explicit stems |
| `tuplets.musicxml` | beamed and unbeamed triplets, with and without brackets |
| `ledger_lines.musicxml` | thumb-position notes high in treble clef, low C and below in bass clef |
| `accidentals.musicxml` | printed and derived accidentals, memory within a measure, tied continuations across a barline, `other` |
| `double_stops.musicxml` | double stops and three- and four-note chords, seconds, accidentals side by side |
| `grace.musicxml` | grace notes with and without slash, several before one note |
| `two_voices.musicxml` | two voices with explicit and default stems, rests moved apart, shared offsets |
| `ties.musicxml` | ties within a measure, across a barline, across a forced system break, an unfinished tie |
| `barlines_repeats.musicxml` | regular, double and final barlines; start and end repeats, including at a system break |
| `endings.musicxml` | first and second endings, open and closed, a bracket over a system break |
| `markings.musicxml` | string numerals I–IV and fingerings 0–4 and thumb, alone and together, on chords |
| `ignored.musicxml` | dynamics, slurs, articulations, ornaments, lyrics and text, which must not be drawn |
| `ignored_plain.musicxml` | `ignored` without those elements; both must give the same layout (FR-005) |
| `rests_empty.musicxml` | whole-measure rests in 3/4, 4/4 and 6/8, an empty measure, a rest-only passage |
| `inconsistent.musicxml` | under- and overfull measures |
| `wide_measure.musicxml` | a measure wider than 360 px |
| `narrow_eighths.musicxml` | measures of eight eighths with accidentals in a seven-sharp key (SC-005) |
| `dense_marks.musicxml` | dense passages with ledger lines, beams, fingerings and string marks, for the mark goldens |

The engine's own fixtures (`crates/hindsight-core/tests/fixtures/scores`) are laid out too, including `bad_measure` (inconsistent), `repeats_endings`, `double_stops`, `special_notes` (ties, grace, tuplet, transpose, ignored ornament) and `notation_elements` (from the engine run).

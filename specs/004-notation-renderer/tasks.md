---

description: "Task list for the notation renderer (hindsight-notation)"
---

# Tasks: Notation Renderer

**Input**: Design documents from `specs/004-notation-renderer/`

**Prerequisites**: [plan.md](./plan.md), [spec.md](./spec.md), [research.md](./research.md), [data-model.md](./data-model.md), [contracts/hindsight-notation-api.md](./contracts/hindsight-notation-api.md), [quickstart.md](./quickstart.md)

**Tests**: Required.
The spec asks for reference images and property tests (FR-027, FR-028), and the constitution asks for tests with known expectations.
Within each story, test tasks come first and fail until the implementation lands.
A golden fails until it is blessed (`HINDSIGHT_BLESS=1`) and its SVG has been reviewed.

**Organization**: Tasks are grouped by user story, so each story can be implemented and tested as an increment.

**Hard prerequisite**: the `003-engine-notation-api` run is merged into `main`, and this branch is rebased onto it, so `hindsight_core::Notation` and `Engine::notation` exist (API 1.1.0, [research R2](./research.md#r2-where-the-notation-comes-from-and-ordering-with-the-engine-run)).
Tasks T003 to T007 need no engine change and may start before that.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependency on an incomplete task)
- **[Story]**: The user story the task belongs to (US1 to US5)

## Path Conventions

- Crate root: `crates/hindsight-notation/`; every path below is spelled out from the repository root.
- Rust runs through `cargo` with the pinned toolchain; Python tooling runs through `uv`.
- On a Homebrew-based host, export `LIBRARY_PATH` to the Homebrew lib directory before `cargo` (FFmpeg link, research R1).

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: The crate, the glyph table, the fixtures and the test support.

- [ ] T001 Rebase `004-notation-renderer` onto `main` after the 003 engine run has merged, and confirm `hindsight_core::Notation` and `Engine::notation` exist with the shape listed in research R2 (stop and report if they differ).
- [ ] T002 Create `crates/hindsight-notation/Cargo.toml` (workspace `edition`, `version`, `license`, `publish`, `[lints] workspace = true`; dependency `hindsight-core = { path = "../hindsight-core" }`; optional dependency `tiny-skia`; feature `test-hooks = ["dep:tiny-skia"]`; dev-dependency on itself with `features = ["test-hooks"]`, as `crates/hindsight-core/Cargo.toml` does) and `crates/hindsight-notation/src/lib.rs` with the module declarations of the plan's source tree, so `cargo build -p hindsight-notation` succeeds.
- [ ] T003 [P] Add `crates/hindsight-notation/BRAVURA-OFL.txt` with the SIL Open Font License 1.1 text as shipped in the Bravura release that T004 pins.
- [ ] T004 [P] Write `crates/hindsight-notation/tools/extract_glyphs.py`, a `uv` script with PEP 723 inline dependencies (`fontTools`): it takes `--font` and `--metadata`, checks both files' SHA-256 against constants for a pinned Bravura release (named with its download URL in the script), and writes `crates/hindsight-notation/src/glyph/table.rs` with, for the glyph set of research R5: one `Glyph` variant per glyph, its SMuFL name, its outline as `PathCmd`s in staff spaces with y down (font units ÷ 250, y negated, quadratic segments raised to cubics), its `glyphBBoxes` box, its `stemUpSE` and `stemDownNW` anchors where present, and the `engravingDefaults` listed in R5. Output must be byte-stable: fixed glyph order, numbers with a fixed number of decimals, a header naming the Bravura version and the OFL licence, and no timestamp.
- [ ] T005 Download the pinned Bravura files, run `uv run crates/hindsight-notation/tools/extract_glyphs.py` to generate `crates/hindsight-notation/src/glyph/table.rs`, run it a second time and confirm no diff, and commit the table (depends on T004).
- [ ] T006 [P] Write `crates/hindsight-notation/tests/fixtures/scores/gen_scores.py` (run as `uv run --no-project python gen_scores.py` in that directory, in the style of `crates/hindsight-core/tests/fixtures/scores/gen_scores.py`) and generate the focused fixtures of `data-model.md` Fixtures: `clefs`, `keys_times`, `durations`, `beams`, `tuplets`, `ledger_lines`, `accidentals`, `double_stops`, `grace`, `two_voices`, `ties`, `barlines_repeats`, `endings`, `markings`, `ignored`, `rests_empty`, `inconsistent`, `wide_measure`, `narrow_eighths`, `dense_marks`. Add `ignored_plain.musicxml`, identical to `ignored.musicxml` without the dynamics, slurs, articulations, ornaments, lyrics and text, for the FR-005 equality test. Every fixture is a single cello part. `ties` must contain a tie that crosses a system break at 360 px, and `wide_measure` a measure wider than 360 px at the default staff space.
- [ ] T007 Write `crates/hindsight-notation/tests/fixtures/scores/README.md` with a table of every fixture and what it covers (as `crates/hindsight-core/tests/fixtures/scores/README.md` does), and run the generator twice to confirm the files do not change (depends on T006).
- [ ] T008 Write `crates/hindsight-notation/tests/support/mod.rs`: `test_engine()`; `notation_of(fixture)`, which imports a focused fixture (hand-authored, no sidecar) or an engine fixture from `crates/hindsight-core/tests/fixtures/scores` (with the part the engine tests use for multi-part files, skipping files the engine rejects) and returns its `Notation` and its score's note ids; `all_fixtures()`, listing both sets; `assert_golden(name, svg)`, which compares with `crates/hindsight-notation/tests/golden/<name>.svg` byte for byte and rewrites the file when `HINDSIGHT_BLESS=1` is set; and the standard requests (360 and 1000 px, `DEFAULT_STAFF_SPACE`, with and without reserved room) (depends on T001, T002).

**Checkpoint**: the crate builds, the glyph table and fixtures are generated, and tests can get notation from the engine.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Geometry, types, the context of clef, key and accidentals, text frames, skylines, the overlap check and a basic SVG writer, which every story needs.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

- [ ] T009 [P] Implement `crates/hindsight-notation/src/geom.rs`: `Point`, `Rect` (`contains`, `union`, `intersects`), `PathCmd`, path bounds, cubic flattening with a fixed number of segments, and an ellipse as four cubics with the constant 0.5523 (research R13). Unit tests in the module, with expected values written by hand.
- [ ] T010 [P] Implement `crates/hindsight-notation/src/detmath.rs`: `log2(f64)` using only addition, multiplication, division, square root and bit manipulation (research R13). Unit tests: exact results for powers of two, monotonicity, and agreement within 1e-9 with hand-written reference values for 1.5, 3 and 10.
- [ ] T011 [P] Implement `crates/hindsight-notation/src/glyph/mod.rs` over the generated table: `Glyph::outline`, `Glyph::bounds`, `Glyph::smufl_name`, anchors, and the engraving defaults as named constants in staff spaces (contract, research R5). Unit tests: every glyph has a non-empty outline whose bounds lie within its metadata box.
- [ ] T012 Define the public API in `crates/hindsight-notation/src/lib.rs` exactly as in `contracts/hindsight-notation-api.md`: the constants, `LayoutRequest` with `Default` and a private clamping function (`data-model.md` `LayoutRequest.width`, `LayoutRequest.staff_space`, `LayoutRequest.reserve_mark_room`), `Layout` (`data-model.md` `Layout.systems`, `Layout.width`, `Layout.height`, `Layout.staff_space`, `Layout.reserve_mark_room`), `System` (`data-model.md` `System.measures`, `System.bounds`, `System.staff_top`, `System.items`, `System.notes`), `NoteEntry`, `Item`, `Align`, `Role` (`data-model.md` `Role`), `Mark`, `JumpEnd`, the shape enums, `Tier` (`data-model.md` `Tier`: built only through `Tier::new`, 1 to 4), `MarkLayer` and `SvgOptions`. Under `#[cfg(feature = "test-hooks")]`, give `System` a private `tags: Vec<ItemTag>` parallel to `items` (`data-model.md` `Item`, private tag). `layout`, `draw_marks` and `svg` start as stubs that return empty results. Unit tests for clamping: 0, negative, NaN and infinite values become the minimum, values above `MAX_STAFF_SPACE` become the maximum (research R16).
- [ ] T013 [P] Implement `crates/hindsight-notation/src/layout/context.rs` (`data-model.md` Internal structures, `Context`): clef, key and time in force, applied from `attributes` at the measure start and from `mid_attributes` in offset order; the staff position of a written pitch for each clef (treble 8vb drawn as written); the per-measure accidental memory and the expected alteration of a step and octave; the accidental to draw for a head (printed when present, `other` drawn as the one matching `alter`, derived otherwise, never derived for a tied continuation) (research R8, FR-006). Unit tests on hand-built `NoteHead`s and attributes.
- [ ] T014 [P] Implement `crates/hindsight-notation/src/layout/text.rs`: the width estimate (0.6 em below U+0800, 1.0 em otherwise, plus 0.2 em; height 1.3 em) and a constructor for `Item::Text` frames with alignment (`data-model.md` `Item`, `Text.frame`; research R10). Unit tests for Latin, digits and CJK strings.
- [ ] T015 Implement `crates/hindsight-notation/src/layout/skyline.rs` (`data-model.md` Internal structures, `Skyline`): per-system top and bottom profiles in 0.1-staff-space bins, built from flattened item outlines (glyph outlines placed and scaled, lines with their thickness, fills and strokes as polygons, text as frames), and queries for the extreme value over an x-range (research R12). Unit tests with hand-placed items (depends on T009, T011, T012).
- [ ] T016 Implement `crates/hindsight-notation/src/check.rs`, compiled only with `test-hooks`: `ItemTag` (item kind and owning element and head), and `overlaps(&Layout, Option<&MarkLayer>) -> Vec<Overlap>`, which rasterises every item into its own mask at 8 px per staff space with `tiny-skia` and reports every pair of masks sharing a pixel, except the pairs joined by design in research R15 (stem and its heads, beam and its stems, ledger line and its head, flag and its stem, ring and its own note's items) (depends on T012). Unit tests with two overlapping and two separate synthetic items.
- [ ] T017 Implement a first `svg()` in `crates/hindsight-notation/src/svg.rs`: SVG 1.1 with a `<defs>` path per glyph in first-use order and `<use>` per glyph item, `<path>` for fills and strokes, `<line>` for lines (with `stroke-dasharray` for dashes), `<text>` centred in its frame, the fixed role palette of research R14, every number with exactly two decimals and `-0.00` written as `0.00`, elements and attributes in a fixed order (depends on T011, T012). Unit test on a hand-built `Layout` with one item of each kind, compared with an expected string written by hand.

**Checkpoint**: foundation ready; user story work can begin.

---

## Phase 3: User Story 1 - Show a score as readable cello notation (Priority: P1) 🎯 MVP

**Goal**: `layout()` draws every element of FR-004 on one staff, in systems that fill the width, for every fixture, without ever failing.

**Independent Test**: lay out every engine and focused fixture at 360 and 1000 px without reserved room, compare with reviewed goldens, and check the layout rules and the absence of notation overlaps.

### Tests for User Story 1

- [ ] T018 [P] [US1] Create `crates/hindsight-notation/tests/goldens.rs`: for every fixture from `all_fixtures()`, at 360 and 1000 px with `DEFAULT_STAFF_SPACE` and no reserved room, `assert_golden("<fixture>-<width>", svg(&layout, None, &SvgOptions::default()))`.
- [ ] T019 [P] [US1] Create `crates/hindsight-notation/tests/layout_rules.rs` with the US1 rules, each test named after its spec scenario or requirement:
  - every measure in exactly one system, in order, with consecutive ranges covering all measures (`data-model.md` `Layout.systems`, `System.measures`);
  - every system starts with clef and key, the first also with the time signature (FR-009, `data-model.md` System);
  - every system except the first carries its first measure's `number` as a text item, the first none (FR-004, clarification 2026-12-14);
  - a clef change inside a measure uses a `*ClefChange` glyph (or the scaled `gClef8vb`) at its offset, and later heads move to the new clef's positions (US1 scenario 2);
  - repeat barlines carry two `repeatDot`s, and each ending has a numbered bracket, open or closed as written (US1 scenario 3);
  - string numerals are text `I` to `IV`, and fingerings are `fingering0` to `fingering4` or `stringsThumbPosition`, above their heads (US1 scenario 4);
  - `ignored.musicxml` and `ignored_plain.musicxml` give equal `Layout`s (FR-005, US1 scenario 7);
  - every item's role is `Ink` (`data-model.md` `System.items`).
- [ ] T020 [P] [US1] Create `crates/hindsight-notation/tests/overlaps.rs` with the notation test: for every fixture at 360 and 1000 px, `check::overlaps(&layout, None)` is empty (FR-008).
- [ ] T021 [P] [US1] Create `crates/hindsight-notation/tests/robustness.rs`: every fixture lays out at both widths without panicking (SC-001); `inconsistent.musicxml` and the engine's `bad_measure.musicxml` lay out, and an overfull measure is wider than the same measure trimmed to the time signature (FR-012); widths and staff spaces of 0, −5, NaN and infinity give a layout whose `Layout.staff_space` and width are the clamped values (`data-model.md` `LayoutRequest.width`, `LayoutRequest.staff_space`); an empty measure has the minimum width, and a rest-only passage gives no note entries.

### Implementation for User Story 1

- [ ] T022 [P] [US1] Implement `crates/hindsight-notation/src/layout/staff.rs`: staff lines, clefs at full and change size, key signatures at the standard positions for each clef with cancelling naturals before a key change that removes accidentals, time signatures as `timeSig` digits, and ledger lines extending `legerLineExtension` beyond the head (research R8, FR-004).
- [ ] T023 [P] [US1] Implement `crates/hindsight-notation/src/layout/columns.rs` (`data-model.md` Internal structures, `Column`, `MeasureBox`): columns per distinct offset across voices, grace columns before their main column, clef-change columns, content minimum widths (stacked accidentals, heads including second-column heads, dots), ideal space `1.2 + 1.0 × detmath::log2(d / sixteenth)` clamped to 1.2 staff spaces and to content width plus 0.5, the whole-measure rest column of 4 staff spaces, the 4-staff-space minimum for an empty measure, spacing inconsistent measures by content (research R6, FR-010, FR-012). Leave a hook for the reserved-room minimum, filled by T038.
- [ ] T024 [US1] Implement `crates/hindsight-notation/src/layout/notes.rs`: heads by `note_type` (or derived from duration when absent), stems by the element's `stem` or the middle-line rule with voice directions for two voices and the 3.5-staff-space length extended to the middle line, flags, dots moved into spaces, chords on one stem with seconds on the other side, grace notes at 0.6 size with the slash, rests by type with voice displacement, whole-measure rests centred, and accidentals stacked in columns for chords (research R8, FR-004, FR-006, FR-007) (depends on T013, T022, T023).
- [ ] T025 [US1] Implement `crates/hindsight-notation/src/layout/beams.rs`: beam groups per level from `beams` (begin, continue, end, hooks), slope from the end notes clamped to one staff space, stems extended to the beam, thickness and level spacing from the engraving defaults, tuplet numbers as text on the stem side and brackets for groups that are not fully beamed (research R8, FR-007) (depends on T024).
- [ ] T026 [US1] Implement `crates/hindsight-notation/src/layout/ties.rs`: filled crescent ties curving away from the stem, ties across a barline, split into two halves across a system break, and a 2-staff-space curve for a tie with no stop (research R9, spec Edge Cases) (depends on T024).
- [ ] T027 [P] [US1] Implement `crates/hindsight-notation/src/layout/barlines.rs`: regular, double (`light-light`) and final (`light-heavy`) barlines, repeat barlines with `repeatDot`s, end and start repeats each drawn in full at a system break, and ending brackets with their numbers as text ("1.", "1, 2."), closed for `stop` and open for `discontinue`, split per system with the numbers on the first part (research R9).
- [ ] T028 [P] [US1] Implement `crates/hindsight-notation/src/layout/markings.rs`: fingering glyphs and string numerals (text `I` to `IV`) above their heads, stacked for chords and for a head with both, just above the staff or the head, below any mark room (FR-004).
- [ ] T029 [US1] Implement `crates/hindsight-notation/src/layout/systems.rs`: greedy filling up to the width, system starts (clef and key, and time on the first system; a change at a system's first measure drawn there and not repeated), measure numbers on every system but the first (`NotationMeasure.number`), justification of every system but the last in proportion to ideal space, an over-wide measure alone at its natural width with `Layout.width` set to the widest system, and vertical stacking from the skylines with a 2-staff-space gap (research R7, FR-009, FR-011; `data-model.md` `Layout.width`, `Layout.height`, `System.bounds`, `System.staff_top`) (depends on T015, T023).
- [ ] T030 [US1] Implement `layout()` in `crates/hindsight-notation/src/layout/mod.rs`: clamp the request, walk the measures with the `Context`, build columns and items through T022 to T028, break into systems through T029, convert staff spaces to pixels once per item, record `ItemTag`s under `test-hooks`, and return the `Layout` (depends on T022 to T029).
- [ ] T031 [US1] Run `HINDSIGHT_BLESS=1 cargo test -p hindsight-notation --test goldens`, open every new golden in `crates/hindsight-notation/tests/golden/` in a browser, fix what reads wrong, and commit the goldens once T018 to T021 pass (depends on T030).

**Checkpoint**: every fixture is drawn as readable notation; US1 is complete and reviewable on its own.

---

## Phase 4: User Story 2 - Find every note on the drawn score (Priority: P1)

**Goal**: every engine note has exactly one entry with notehead bounds, a hit area, its measure, its system and its place in reading order, and the app can look notes up.

**Independent Test**: for every fixture at both widths, check linking, reading order and hit areas against the engine's note list and against orders written by hand.

### Tests for User Story 2

- [ ] T032 [P] [US2] Create `crates/hindsight-notation/tests/entries.rs`:
  - for every fixture at 360 and 1000 px, the entries' `note_id`s equal the engine score's note ids exactly once each (`data-model.md` `NoteEntry.note_id`; US2 scenario 1, SC-002);
  - `order` is 0, 1, 2, … over `Layout::notes()` (`data-model.md` `NoteEntry.order`);
  - on `ties` and `special_notes`, a tied note's entry is at its first head, including across a system break at 360 px (US2 scenario 2);
  - on `double_stops`, heads of a chord are ordered low to high (US2 scenario 3);
  - on `grace` and `two_voices`, the order equals an order written by hand in the test (FR-015, `data-model.md` NoteEntry reading-order key);
  - every `hit` contains its `head`, and no two hit areas overlap (`data-model.md` `NoteEntry.head`, `NoteEntry.hit`; FR-014a);
  - `note_at` returns the note for the centre of each head and for a point between two heads inside one hit area, and `None` outside every system (US2 scenarios 5 and 6);
  - `note(id)` finds every entry; `measure_index` and `system_index` match the measure's system (`data-model.md` `NoteEntry.measure_index`, `NoteEntry.system_index`).

### Implementation for User Story 2

- [ ] T033 [US2] Implement `crates/hindsight-notation/src/layout/entries.rs`: one entry per head with `continuation = false`, the reading-order key of `data-model.md` NoteEntry, head bounds from the drawn head glyph, hit areas by column (halfway to the neighbouring columns, system edges for the first and last, full system height, split at midpoints between heads sharing a column), and `measure_index` and `system_index` (research R11; `data-model.md` `NoteEntry.note_id`, `NoteEntry.order`, `NoteEntry.head`, `NoteEntry.hit`, `NoteEntry.measure_index`, `NoteEntry.system_index`), called from `layout()` in `crates/hindsight-notation/src/layout/mod.rs` to fill `System.notes`.
- [ ] T034 [US2] Implement `Layout::notes`, `Layout::note` (private index from note id to entry position, built once in `layout()`) and `Layout::note_at` (binary search by system, then by hit area) in `crates/hindsight-notation/src/lib.rs` (contract, research R11) (depends on T033).

**Checkpoint**: US1 and US2 together let the app show a score and select notes on it.

---

## Phase 5: User Story 3 - Draw deviation marks without moving the notation (Priority: P1)

**Goal**: `draw_marks()` places every mark kind clear of the notation and of each other, with room reserved from the notation alone, and never changes the layout.

**Independent Test**: on dense fixtures with reserved room, draw every mark kind at every tier, check zero overlaps, zero overflow, unchanged notation, and the counts for unknown and superseded marks; review the mark goldens.

### Tests for User Story 3

- [ ] T035 [P] [US3] Create `crates/hindsight-notation/tests/marks.rs`, one test per US3 scenario and edge case:
  - an `Above` triangle sits above the note's fingering and string marks, pointing up or down by shape (scenario 1);
  - a `Below` chevron sits below the stem and beam, pointing left or right (scenario 2);
  - tier 1 to 4 bounds are 0.4, 0.6, 0.8 and 1.0 of the tier-4 bounds in both dimensions (scenario 3, FR-017, `data-model.md` `Tier`);
  - a ring's bounds contain the head and its accidental, and a dashed ring has a dash (scenario 4);
  - a "+" sits at the top staff line halfway to the next column, a "+" with no note before the first note, and several "+" for one note are evenly spaced (scenario 5, spec Edge Cases);
  - a jump points back for an earlier or equal target and forward for a later one, starts at the measure's start for a `JumpEnd::Measure`, and keeps clear of ending brackets on `endings` (scenario 6, `data-model.md` `JumpEnd`);
  - the `Layout` is equal before and after `draw_marks`, and equal between two layouts of the same request (scenario 7, FR-020, SC-007);
  - marks naming an unknown note or measure are skipped and counted in `skipped`, the rest drawn (scenario 8, FR-021, `data-model.md` `MarkLayer.skipped`);
  - several above, below or head marks for one note: the last is drawn, the others counted in `superseded` (`data-model.md` `MarkLayer.superseded`);
  - every mark item has the role it was given, and the shapes of opposite directions differ in geometry, not only in role (scenario 9, FR-022);
  - one item list per system (`data-model.md` `MarkLayer.systems`).
- [ ] T036 [P] [US3] Extend `crates/hindsight-notation/tests/overlaps.rs` with the mark test: on `dense_marks`, `double_stops`, `ledger_lines`, `markings` and `endings` with reserved room, at 360 and 1000 px, for each tier, an above, below and head mark on every note, "+" marks after every fourth note, and two jumps per system give `check::overlaps(&layout, Some(&marks))` empty and `overflowed == 0` (FR-019, SC-006, `data-model.md` `MarkLayer.overflowed`).
- [ ] T037 [P] [US3] Extend `crates/hindsight-notation/tests/goldens.rs`: every fixture at 360 and 1000 px with reserved room and no marks (`<fixture>-<width>-room`), and mark goldens on `dense_marks`, `double_stops` and `endings` with every mark kind at every tier (`<fixture>-<width>-marks-tier<n>`), plus one with jumps.

### Implementation for User Story 3

- [ ] T038 [US3] Add the reserved room to `crates/hindsight-notation/src/layout/skyline.rs` (`data-model.md` Internal structures, `ReservedRoom`): above and below each column, room for as many stacked tier-4 marks as the column has heads; between columns, the gap for one full-size "+"; above each system, two jump lanes, all from the notation alone (research R12, FR-013; `data-model.md` `LayoutRequest.reserve_mark_room`).
- [ ] T039 [US3] Use the reserved room in `crates/hindsight-notation/src/layout/columns.rs` (minimum column width of the widest tier-4 mark plus the "+" gap when `reserve_mark_room`) and in `crates/hindsight-notation/src/layout/systems.rs` (system bounds and spacing include the room), and keep the private skylines and room on `Layout` for `draw_marks` (depends on T038).
- [ ] T040 [US3] Implement the mark shapes in `crates/hindsight-notation/src/marks.rs`: triangle (1.2 × 1.0 staff spaces at tier 4, pointing up or down), chevron (1.0 × 1.2, pointing left or right), "+" (0.9 square), ring and dashed ring as padded ellipses (0.25 padding, 0.4 dash), and jump arrows (3 staff spaces, with a label frame from `text.rs`), scaled by `Tier::scale` (research R12, FR-017, `data-model.md` Constants).
- [ ] T041 [US3] Implement `draw_marks()` in `crates/hindsight-notation/src/marks.rs`: look up each mark's note or measure, place above and below marks beyond the skyline over their own x-range with the 0.3 gap and stack chord marks outward with the lower head nearer the staff, place rings, place "+" groups (shrinking to 0.5, else moved above the top skyline), place jumps in lanes clear of ending brackets, apply last-one-wins per place and note, and count `skipped`, `superseded` and `overflowed` (research R12; `data-model.md` `Mark` (each kind's fields and placement), `MarkLayer.systems`, `MarkLayer.skipped`, `MarkLayer.superseded`, `MarkLayer.overflowed`, `JumpEnd`) (depends on T034, T039, T040).
- [ ] T042 [US3] Bless and review the room and mark goldens as in T031, and commit them once T035 to T037 pass (depends on T041).

**Checkpoint**: report views can show every mark kind; all P1 stories are complete.

---

## Phase 6: User Story 4 - Keep up with window resizing and zoom (Priority: P2)

**Goal**: layout wraps correctly at any width and zoom, and meets the time budgets.

**Independent Test**: lay out at several widths and staff spaces and check wrapping, SC-005 and over-wide measures; run the release perf tests.

### Tests for User Story 4

- [ ] T043 [P] [US4] Extend `crates/hindsight-notation/tests/layout_rules.rs` with resizing rules, for widths 360, 600 and 1000 px and staff spaces 4, 8 and 16 px, with and without reserved room:
  - no system is wider than the request unless it holds one measure (FR-011, US4 scenario 4), and `Layout.width` then equals that system's width (`data-model.md` `Layout.width`);
  - every system but the last spans the full width (FR-009);
  - at 360 px and `DEFAULT_STAFF_SPACE`, every measure of `narrow_eighths` fits in one system without exceeding the width (US4 scenario 3, SC-005);
  - laying out the same notation at a new width re-wraps, with clef and key at every system start (US4 scenario 5).
- [ ] T044 [P] [US4] Create `crates/hindsight-notation/tests/perf.rs` with `#[ignore]` tests, run in release: write a 3,000-note score made by repeating a dense measure (beams, accidentals, a chord, fingerings) to a temporary file, import it, and assert the median of 20 `layout` runs at 1000 px with reserved room is under 50 ms (US4 scenario 1, SC-003), and the median of 20 `draw_marks` runs with 3,000 marks (one per note, mixed kinds) is under 5 ms (US4 scenario 2, SC-004).

### Implementation for User Story 4

- [ ] T045 [US4] Make T043 pass, adjusting `crates/hindsight-notation/src/layout/columns.rs` and `crates/hindsight-notation/src/layout/systems.rs` where a rule fails, then run `cargo test -p hindsight-notation --release -- --ignored perf`; if a budget is missed, profile and apply research R17 (pre-sized vectors, no per-note clones of glyph data, no repeated skyline rebuilds) until both pass. Re-bless and review any golden that changes.

**Checkpoint**: resizing and zooming are fast and correct.

---

## Phase 7: User Story 5 - Review a layout as an image (Priority: P2)

**Goal**: byte-identical SVG exports, with greyscale and text-frame options, that make every drawing change visible.

**Independent Test**: export every fixture twice, with and without marks, compare byte for byte, and compare with the goldens written by earlier runs.

### Tests for User Story 5

- [ ] T046 [P] [US5] Create `crates/hindsight-notation/tests/determinism.rs`:
  - every fixture, with and without marks, exported twice in one process gives identical strings (US5 scenario 1, SC-008); the goldens from earlier runs cover separate runs;
  - two layouts of the same request are equal `Layout`s, and two `draw_marks` calls give equal `MarkLayer`s (FR-025);
  - a source scan of `crates/hindsight-notation/src` finds no `.ln(`, `.log2(`, `.log10(`, `.exp(`, `.sin(`, `.cos(`, `.tan(`, `.powf(` or `.mul_add(` outside `detmath.rs`, and no iteration over a `HashMap` or `HashSet` (research R13).
- [ ] T047 [P] [US5] Extend `crates/hindsight-notation/tests/goldens.rs` with greyscale mark goldens (`SvgOptions.greyscale`) for every mark kind and tier on `dense_marks`, and one text-frame golden (`SvgOptions.show_text_frames`) on `endings` with a long jump label (`data-model.md` `SvgOptions.greyscale`, `SvgOptions.show_text_frames`).

### Implementation for User Story 5

- [ ] T048 [US5] Add `SvgOptions.greyscale` (all roles to shades of grey) and `SvgOptions.show_text_frames` (outline every text frame) to `crates/hindsight-notation/src/svg.rs`, render the `MarkLayer` items after each system's items, then bless and review the new goldens (research R14; `data-model.md` `SvgOptions.greyscale`, `SvgOptions.show_text_frames`) (depends on T041).

**Checkpoint**: all user stories are complete and reviewable as images.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [ ] T049 [P] Write `crates/hindsight-notation/tests/manual/cellist-review.md`: which goldens to open (every fixture at 1000 and 360 px, and the greyscale mark goldens), what to check against the source score for each FR-004 element (SC-009), how to name each mark's direction from shape and position alone (SC-010), and a sign-off table (reviewer, date, fixture, result, notes).
- [ ] T050 [P] Write `docs/adr/0011-native-notation-renderer.md` in the style of `docs/adr/0001-rust-as-implementation-language.md`: the decision for a native, GTK-free renderer crate with Bravura outlines and generic marks, the rejected OSMD in WebKitGTK, Verovio, LilyPond and runtime-font options (002 research R2 and R19), and this feature's refinements (research R1, R3, R12, R13).
- [ ] T051 Run the checks of `quickstart.md` sections 1, 2 and 6, plus `cargo fmt --all --check` and `cargo clippy --workspace -- -D warnings`, and fix what fails.
- [ ] T052 Carry out the cellist review of `crates/hindsight-notation/tests/manual/cellist-review.md`, fix any misreading (with re-blessed goldens), and record the sign-off (SC-009, SC-010) (depends on T049, T051).
- [ ] T053 Run the `docs-curator` agent over the new crate's rustdoc and comments, `crates/hindsight-notation/tests/fixtures/scores/README.md`, `crates/hindsight-notation/tests/manual/cellist-review.md` and `docs/adr/0011-native-notation-renderer.md`, as the last step of the change.

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: T001 waits for the 003 engine run to merge. T003 to T007 can start at once.
- **Foundational (Phase 2)**: depends on T002 (and T005 for T011). Blocks every user story.
- **US1 (Phase 3)**: depends on Phase 2.
- **US2 (Phase 4)**: depends on US1 (entries need drawn heads and systems).
- **US3 (Phase 5)**: depends on US1 and on T034 from US2 (mark lookup by note id).
- **US4 (Phase 6)**: depends on US1; its reserved-room cases depend on US3.
- **US5 (Phase 7)**: depends on US1; its mark goldens depend on US3.
- **Polish (Phase 8)**: depends on all stories.

### User Story Dependencies

```text
Setup ─► Foundational ─► US1 ─► US2 ─► US3 ─► US5
                          └──────────────┴──► US4
```

### Within Each User Story

- Tests are written first and fail.
- Context, columns and staff before notes; notes before beams and ties; everything before systems and `layout()`.
- Goldens are blessed only after the property tests pass, and only after the SVGs are reviewed.

### Parallel Opportunities

- Setup: T003, T004 and T006 in parallel.
- Foundational: T009, T010, T011, T013 and T014 in parallel; then T012 before T015, T016 and T017.
- US1: the four test tasks T018 to T021 in parallel; T022, T023, T027 and T028 in parallel.
- US3: T035, T036 and T037 in parallel.
- US4 and US5: their test tasks in parallel with each other once US3 is done.
- Polish: T049 and T050 in parallel.

---

## Parallel Example: User Story 1

```bash
# Tests first, together:
Task: "Create tests/goldens.rs (every fixture at 360 and 1000 px)"
Task: "Create tests/layout_rules.rs (US1 rules)"
Task: "Create tests/overlaps.rs (notation overlaps)"
Task: "Create tests/robustness.rs (SC-001, invalid requests)"

# Then independent layout modules, together:
Task: "Implement src/layout/staff.rs"
Task: "Implement src/layout/columns.rs"
Task: "Implement src/layout/barlines.rs"
Task: "Implement src/layout/markings.rs"
```

## Parallel Example: User Story 3

```bash
Task: "Create tests/marks.rs (US3 scenarios)"
Task: "Extend tests/overlaps.rs (marks, zero overflow)"
Task: "Extend tests/goldens.rs (room and mark goldens)"
```

---

## Implementation Strategy

### MVP First (User Story 1)

1. Phase 1 and Phase 2.
2. Phase 3: every fixture drawn and reviewed as goldens.
3. **Stop and validate**: run `cargo test -p hindsight-notation` and review the 1000 px goldens with a cellist early, before marks are built on top.

### Incremental Delivery

1. US1: the app can show scores (desktop FR-004).
2. US2: the app can select notes.
3. US3: the app can show take reports on the score (desktop FR-016). The desktop app's notation tasks can start here.
4. US4: resizing and zoom meet their budgets.
5. US5: review images and determinism guards complete.

---

## Notes

- [P] tasks touch different files and do not depend on incomplete tasks.
- Expected values in tests are written by hand or reviewed as goldens, never accepted unseen from the code under test.
- Commit after each task or logical group; goldens are committed with the change that produced them.
- Python is build tooling only (`uv`); no shipped code is Python.

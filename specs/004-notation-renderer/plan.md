# Implementation Plan: Notation Renderer

**Branch**: `004-notation-renderer` | **Date**: 2026-12-14 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/004-notation-renderer/spec.md`

## Summary

A GTK-free Rust library crate, `hindsight-notation`, that lays out the engine's written notation (`Engine::notation`, API 1.1.0) as one cello staff in systems that fill a given width.
Its output is plain data: per system, drawing items with colour roles, and per note, an entry with notehead bounds, a hit area and a reading order.
It also places deviation marks that the app passes in (triangles, chevrons, rings, "+" and jump arrows), clear of the notation, and writes a deterministic SVG for golden tests and review.

The layout uses logarithmic spacing over shared time columns, greedy system breaking with justification, and Bravura glyph outlines from a checked-in generated table.
Marks are placed against per-system skylines.
In report views the room for marks is reserved from the notation alone, so marks never move it.
Determinism across machines comes from avoiding `libm` and hash-map iteration, and from fixed-precision SVG output.

## Technical Context

**Language/Version**: Rust 1.100.1 (pinned in `rust-toolchain.toml`), edition 2024.

**Primary Dependencies**:
- `hindsight-core` (path dependency, API ≥ 1.1.0) for the `Notation` types; no other runtime dependency ([research R1](./research.md#r1-crate-and-dependencies)).
- Test-only: `tiny-skia` (optional, behind the `test-hooks` feature) for the raster overlap check.
- Build tooling, not shipped: `uv` with `fontTools` (glyph extraction), and `uv` with the standard library (fixture generation).

**Storage**: none.
The crate does no I/O.
Goldens and fixtures are test files.

**Testing**: `cargo test -p hindsight-notation`:
- golden SVGs, compared byte for byte, with `HINDSIGHT_BLESS=1` to rewrite them;
- property tests over all fixtures (entries, order, hit areas, layout rules, overlaps, marks, robustness);
- `#[ignore]` release perf tests;
- a manual cellist review with a sign-off table.

See [research R15](./research.md#r15-testing).

**Target Platform**: any platform the workspace builds on; tested on Linux x86_64 (CI) and developer machines.
Output is identical across them ([research R13](./research.md#r13-determinism)).

**Project Type**: library (one new crate in the existing Cargo workspace).

**Performance Goals**: layout of a 3,000-note score < 50 ms (SC-003), 3,000 marks < 5 ms (SC-004), in release on a typical laptop.

**Constraints**:
- No I/O, fonts, GUI or threads (FR-003).
- Output identical across runs and machines (FR-025, FR-026).
- Never fails or panics on engine notation or any request (SC-001).
- Report-agnostic (FR-024).

**Scale/Scope**: pieces up to about 3,000 notes; about 20 focused fixtures plus the engine's; 6 public functions and their types.

All points are settled in [research.md](./research.md).
None is left as NEEDS CLARIFICATION.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-checked after Phase 1 design (below).*

| Principle / Constraint | Status | How the design complies |
|---|---|---|
| **I. Silence While Playing** | ✅ | The renderer draws static notation. It has no clock, no playback position, no callback and no input that changes while the player plays, so it cannot follow, highlight or animate anything in time. Marks exist only when the app passes them, and the app derives them from a complete take's report behind the ear-training gate (desktop FR-021, FR-023). |
| **II. Offline, robust analysis** | ✅ n/a | No analysis. It draws repeats and endings as written. Unfolding stays in the engine. |
| **III. Context-aware reference** | ✅ n/a | No intonation judgement. The reference is named by the app's report views. |
| **IV. Actionable, aggregated reports** | ✅ n/a | Aggregation and n are the engine's and the app's. The renderer only draws the per-note marks the app chooses. |
| **V. Local-first, private, simple** | ✅ | No I/O, no network, no telemetry (checked in quickstart §6). One crate, one runtime dependency (the workspace engine, for types), no third-party runtime library. The test-only `tiny-skia` is justified below. |
| **VI. Provenance and review status** | ✅ | Inconsistent scores are drawn as written (FR-012), never silently "fixed". The consistency flag and the unreviewed notice stay with the app. |
| **Compiled codebase** | ✅ | All shipped code is Rust. The glyph extraction and fixture scripts are Python build tooling run with `uv`, and their output is checked in. |
| **Single full-stack process** | ✅ | A library linked into the app's process. No helper process. |
| **In-process communication** | ✅ | Direct function calls. |
| **User-provided scores; read-only** | ✅ | The renderer reads no files. It gets notation from the engine, which read the user's file read-only. |
| **Tests with ground truth** | ✅ | Fixture expectations are reviewed goldens and hand-stated properties, not output of the code under test accepted unseen. |
| **Workflow: Principle I check in plan** | ✅ | This table, and the post-design re-check below. |

**Dependency justification (Principle V)**:
- `hindsight-core`: the source of `Notation`.
  A second definition of the types would drift from the engine's (research R1).
- `tiny-skia` (test-only, optional feature): a rasteriser for the overlap check, independent of the skyline code it verifies.
  Without it the check would reuse the code under test (research R15).
- `fontTools` (build tooling via `uv`): reads Bravura's outlines once.
  Its output is a checked-in table, so neither the build nor the app needs it (research R5).

**Gate result (pre-research)**: PASS, with no violations.

## Project Structure

### Documentation (this feature)

```text
specs/004-notation-renderer/
├── plan.md              # This file
├── research.md          # Phase 0: decisions R1–R17
├── data-model.md        # Phase 1: entities, rules, fixtures
├── quickstart.md        # Phase 1: validation guide
├── contracts/
│   └── hindsight-notation-api.md   # normative Rust API and guarantees (replaces 002 contracts/notation-renderer.md)
├── checklists/requirements.md
└── tasks.md             # Phase 2 (/speckit-tasks, not created here)
```

### Source Code (repository root)

```text
crates/
├── hindsight-core/                    # engine; API 1.1.0 from the 003 engine run (unchanged here)
├── hindsight-cli/                     # unchanged
└── hindsight-notation/                # NEW: library
    ├── Cargo.toml                     # dep hindsight-core; feature test-hooks = ["dep:tiny-skia"]
    ├── BRAVURA-OFL.txt                # licence of the glyph outlines
    ├── src/
    │   ├── lib.rs                     # public API, constants, re-exports
    │   ├── geom.rs                    # Point, Rect, PathCmd, Bézier flattening and bounds
    │   ├── detmath.rs                 # deterministic log2 (R13)
    │   ├── glyph/
    │   │   ├── mod.rs                 # Glyph enum API, engraving defaults
    │   │   └── table.rs               # GENERATED by tools/extract_glyphs.py
    │   ├── layout/
    │   │   ├── mod.rs                 # layout(): request clamping, driver
    │   │   ├── context.rs             # clef, key, time and accidental state
    │   │   ├── columns.rs             # time columns, minimum widths, log spacing (R6)
    │   │   ├── systems.rs             # greedy breaking, justification, system starts, measure numbers (R7)
    │   │   ├── staff.rs               # staff positions, ledger lines, key signatures, clefs, time signatures
    │   │   ├── notes.rs               # heads, stems, flags, dots, chords, voices, grace, rests, accidentals (R8)
    │   │   ├── beams.rs               # beam groups, slope clamp, tuplets
    │   │   ├── ties.rs                # ties, split ties, unfinished ties (R9)
    │   │   ├── barlines.rs            # barlines, repeats, ending brackets (R9)
    │   │   ├── markings.rs            # fingerings and string numerals
    │   │   ├── entries.rs             # note entries, reading order, hit areas (R11)
    │   │   ├── skyline.rs             # skylines and reserved room (R12)
    │   │   └── text.rs                # text frames and width estimate (R10)
    │   ├── marks.rs                   # draw_marks() (R12)
    │   ├── svg.rs                     # svg() (R14)
    │   └── check.rs                   # test-hooks only: item tags, raster overlap check (R15)
    ├── tools/
    │   └── extract_glyphs.py          # uv script (fontTools), pinned Bravura release + SHA-256
    └── tests/
        ├── support/mod.rs             # engine import of fixtures, golden compare and bless
        ├── goldens.rs                 # US1, US5: every fixture × width × room, mark goldens, greyscale
        ├── entries.rs                 # US2: linking, order, hit areas
        ├── layout_rules.rs            # US1, US4: wrapping, system starts, widths, SC-005, notation set
        ├── overlaps.rs                # FR-008, FR-019, SC-006
        ├── marks.rs                   # US3: placement, skipped, superseded, overflow, unchanged notation
        ├── robustness.rs              # SC-001: invalid requests, inconsistent and empty scores
        ├── perf.rs                    # #[ignore] SC-003, SC-004
        ├── fixtures/scores/           # gen_scores.py, focused fixtures, README.md
        ├── golden/                    # *.svg
        └── manual/cellist-review.md   # SC-009, SC-010 sign-off
docs/adr/
└── 0011-native-notation-renderer.md   # named by the 002 plan; written here
```

**Structure Decision**: One new library crate joins the workspace (`members = ["crates/*"]`), as 002 R19 decided.
Layout is split into modules by musical concern, so each FR-004 element has one home.
Nothing in `hindsight-core`, `hindsight-cli` or the desktop app is changed.
The handed-over contract in `specs/002-desktop-app/contracts/notation-renderer.md` is marked as history, pointing to this feature's contract.

## Phases (for `/speckit-tasks`)

0. **Prerequisite**: the `003-engine-notation-api` run is merged (`Engine::notation`, API 1.1.0).
   Glyph extraction and fixture generation can start before it.
1. **Setup**: crate skeleton and workspace entry; glyph extraction script and generated table; `BRAVURA-OFL.txt`; fixture generator and focused fixtures; test support (engine import, golden compare and bless); the `test-hooks` overlap check.
2. **Foundations**: geometry and `detmath`; context (clef, key, accidentals); staff positions; text frames.
3. **US1 (P1)**: columns and spacing, notes, beams, ties, barlines, endings, markings, systems; goldens for every fixture.
4. **US2 (P1)**: note entries, reading order, hit areas, `note`, `note_at`, `notes`.
5. **US3 (P1)**: skylines, reserved room, `draw_marks` for every kind, mark goldens, overlap and unchanged-notation tests.
6. **US4 (P2)**: wrapping at narrow widths, over-wide measures, SC-005, perf tests and any optimisation they call for.
7. **US5 (P2)**: SVG options (greyscale, text frames), determinism tests across runs.
8. **Polish**: cellist review and sign-off, ADR 0011, and the `docs-curator` pass.

## Constitution Check (post-design re-check)

| Item | Result |
|---|---|
| I. Silence While Playing | ✅ Holds: the API has no time, no position and no callbacks; marks are passed in by the app only. |
| V. Simplicity | ✅ One crate, no third-party runtime dependency, no layers beyond modules. The generated glyph table avoids a font parser at runtime. |
| Single process / in-process / compiled | ✅ A Rust library called directly; Python only as build tooling. |
| VI. Provenance | ✅ Inconsistent scores are drawn as written; flagging stays with the app. |

**Gate result (post-design)**: PASS.

## Complexity Tracking

No constitution violations; nothing to justify.

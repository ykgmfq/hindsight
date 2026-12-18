# Implementation Plan: Desktop app, one loaded score and a glanceable take page

**Branch**: `002-desktop-app` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

**Input**: The 2026-12-18 revision of the living spec: one loaded score (FR-033), no Notes view, a take page of notation plus a collapsible side panel (FR-034), the inferred concert pitch (FR-035), onset deviation as a note fraction (FR-036).

## Summary

The delivered app (GTK 4 and libadwaita over the in-process engine) changes in four places, all in `hindsight-app`. This feature changes nothing in the engine: it reads the beats figures that engine API 2.1.0 already gives ([R8](research.md)).

1. **One loaded score.** The sidebar score list and its split view go. **An engine lives exactly as long as its score**: opening a score creates a new engine for it, and the session swaps it in when the player confirms (or nothing is at stake) and shuts the old one down. With no score loaded there is no engine at all. A failed or cancelled open never touches the loaded score, and the old takes, ratings and reports are really dropped ([research R1](research.md)).
2. **A take page that is one view.** The Notation/Summary/Notes view stack becomes the notation plus an `adw::OverlaySplitView` side panel on the start side. The panel holds three tiles (concert pitch, tempo, accuracy), a few small facts, an **About this analysis** dialog button and the selected note's details. It is hidden with F9 or a header button, and collapses over the notation in a narrow window ([R2](research.md)).
3. **Plain wording from the report.** A new pure module `present::glance` turns a `TakeReport` into the three tiles ([contract](contracts/glance-presentation.md)), including the concert pitch in whole Hz ([R3](research.md)).
4. **Timing against the written music.** A new pure module `present::onset` turns the engine's onset deviation in beats into a note fraction with direction, the mark tiers and the Overview's mean and spread; a Preferences switch adds the milliseconds as a byline ([contract](contracts/onset-presentation.md), [R8](research.md)).

## Technical Context

**Language/Version**: Rust 1.100.1 (pinned in `rust-toolchain.toml`), edition from the workspace

**Primary Dependencies**: `gtk4` 0.11 (`v4_16`), `libadwaita` 0.9 (`v1_6`: `OverlaySplitView`, `BreakpointBin`, `Dialog`), `glib`/`gio` 0.22, `gettext-rs`, the workspace crates `hindsight-core`, `hindsight-io`, `hindsight-notation`. No new dependency.

**Storage**: None. The session is the unit of use (FR-027); the engine holds everything in memory.

**Testing**: `cargo test` for `tests/present` (pure wording, new `glance.rs`), `tests/marks.rs`, `tests/gate.rs`; the `ui` test target (custom harness, private headless compositor, ADR 0024) for windows, dialogs and layout; manual checks in `tests/manual` (Orca, HIG).

**Target Platform**: GNOME 47 or later on Linux, x86_64 and aarch64, native executable, sandbox-clean.

**Project Type**: desktop-app (one process embedding the engine library).

**Performance Goals**: SC-004 (interactions under 100 ms while analysing) and SC-003 stay as they are. Opening a score creates one engine (a thread and a temp directory) and must feel immediate.

**Constraints**: Silence rule untouched; the ear-training gate must cover every new figure, including the header's concert pitch and the onset fractions and their millisecond byline. No engine or CLI change by this feature (it uses the 2.1.0 fields, `onset_deviation_beats` and `rhythm_beats`). All new text goes through `tr`/`ntr`.

**Scale/Scope**: One user, one score, pieces up to about 3,000 unfolded notes, a few dozen takes. About a dozen source files change, one is removed (`notes_table.rs`), one more ceases to be a widget (`score_list.rs`).

## Constitution Check

*Gate: passes before research and again after design.*

| Principle / constraint | Verdict | Why |
|---|---|---|
| I. Silence while playing | Pass | No capture, no live data. The new panel and header line read only a finished `TakeReport`, shown through `present::gate` like every other figure (FR-021, FR-023). |
| II. Offline, robust analysis | Pass (no change) | The engine is untouched. |
| III. Context-aware reference | Pass | The reference line stays on the page (FR-017). The concert pitch makes the take-relative measurement visible instead of implying A4 = 440 Hz. Onset deviation is shown against the written music, using the engine's local-tempo figure, so the tempo is still factored out. |
| IV. Actionable, aggregated reports | Pass | The Overview (FR-019) is unchanged and still gives n and findings. The take tiles are the "pattern" form of a single take, each with its n. |
| V. Local-first, simple | Pass | No new dependency and no new layer. The engine swap is chosen over an engine API change because it is the smaller change ([R1](research.md)). |
| VI. Provenance and review status | Pass | The unreviewed notice and review status stay on every take page and the Overview. A replaced score is imported with the same provenance dialog. |
| Compiled codebase, single process, in-process calls | Pass | One process, at most one live engine for the loaded score, plus a staged one for the length of an import. |
| Dev workflow | Pass | Principle I check recorded above; analysis and reference logic are not touched, so no new fixture takes are needed. |

Post-design re-check: the data model ([data-model.md](data-model.md)) adds only presentation values, a loaded-score slot that owns the engine, and a staged slot. No gate changes.

## Project Structure

### Documentation (this feature)

```text
specs/002-desktop-app/
├── spec.md
├── plan.md              # this file
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── glance-presentation.md
│   └── onset-presentation.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/hindsight-app/
├── src/
│   ├── session.rs            # loaded slot owns the engine; stage/commit/discard; generation guard; ear-training setting
│   ├── present/
│   │   ├── glance.rs         # NEW: tiles, concert pitch, left-out line (pure)
│   │   ├── onset.rs          # NEW: beats to note fraction, tiers, group mean and spread (pure)
│   │   ├── marks.rs          # onset tiers follow onset.rs; MS_TIER_CUTS removed
│   │   ├── format.rs         # millisecond helpers stay for the byline
│   │   ├── import.rs         # Duplicate outcome becomes AlreadyLoaded
│   │   ├── loss.rs           # loss text reused for the Replace Score? dialog
│   │   └── mod.rs
│   └── ui/
│       ├── window.rs         # no split view or sidebar; loaded score drives the page
│       ├── score_page.rs     # gains Open Score… and the main menu in its header
│       ├── score_list.rs     # REMOVED; the word helpers move to ui/score_words.rs
│       ├── take_page.rs      # view stack, summary sections removed; side panel added
│       ├── notes_table.rs    # REMOVED
│       ├── glance_panel.rs   # NEW: tile widgets, facts, details host, About dialog
│       ├── overview.rs       # group onset mean and spread as fractions, ms byline
│       ├── preferences.rs    # adds the milliseconds-byline switch
│       └── dialogs.rs        # Replace Score? dialog beside Quit?
├── tests/
│   ├── present/glance.rs     # NEW
│   ├── present/onset.rs      # NEW
│   ├── ui/                   # score-list and Notes-table tests removed or rewritten
│   └── manual/hig-review.md  # Orca note details check
po/hindsight-app.pot          # regenerated with tools/update-pot.sh
docs/adr/0027-…               # NEW: take page is one view; supersedes 0022
docs/adr/0028-…               # NEW: an engine lives exactly as long as its score
```

**Structure Decision**: keep the existing crate split. Wording stays in `present` (free of widgets, unit-testable); widgets stay in `ui`; session logic stays widget-free. `glance_panel.rs` is a new file only because `take_page.rs` is already 1,500 lines and loses its summary code.

## Complexity Tracking

No constitution violations. The one non-obvious design cost, a staged engine per import, is justified in [research R1](research.md).

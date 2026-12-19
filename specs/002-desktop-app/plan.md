# Implementation Plan: Desktop app, one loaded score, a glanceable take page, a full-screen score and scales in a stable note details pane

**Branch**: `002-desktop-app` | **Date**: 2026-12-19 | **Spec**: [spec.md](spec.md)

**Input**: The 2026-12-18 revision of the living spec (one loaded score FR-033, no Notes view, a take page of notation plus a collapsible side panel FR-034, the inferred concert pitch FR-035, onset deviation as a note fraction FR-036), all delivered, and the 2026-12-19 clarifications: a full-screen mode of the Score view, read page by page (FR-037). Items 1 to 4 below are delivered; item 5 is built (see tasks); item 6 is the new work: the 2026-12-19 clarifications on the note details (FR-038), now a scale with a target marker for the cents and the onset in place of direction symbols, and on the precision of every shown number (FR-039). Item 6's direction symbols were built first (tasks T069 to T085); the scale replaces them in a second pass (item 7). Item 8 is the newest work, the 2026-12-19 clarifications that follow: a details pane that stays visually stable while the player clicks from note to note, no text beside the scales, a logarithmic onset scale and the range options of the two scales in Preferences.

## Summary

The delivered app (GTK 4 and libadwaita over the in-process engine) changes in eight places, all in `hindsight-app`. This feature changes nothing in the engine: it reads the beats figures that engine API 2.1.0 already gives ([R8](research.md)), and the full-screen mode needs only the notation the app already holds.

1. **One loaded score.** The sidebar score list and its split view go. **An engine lives exactly as long as its score**: opening a score creates a new engine for it, and the session swaps it in when the player confirms (or nothing is at stake) and shuts the old one down. With no score loaded there is no engine at all. A failed or cancelled open never touches the loaded score, and the old takes, ratings and reports are really dropped ([research R1](research.md)).
2. **A take page that is one view.** The Notation/Summary/Notes view stack becomes the notation plus an `adw::OverlaySplitView` side panel on the start side. The panel holds three tiles (concert pitch, tempo, accuracy), a few small facts, an **About this analysis** dialog button and the selected note's details. It is hidden with F9 or a header button, and collapses over the notation in a narrow window ([R2](research.md)).
3. **Plain wording from the report.** A new pure module `present::glance` turns a `TakeReport` into the three tiles ([contract](contracts/glance-presentation.md)), including the concert pitch in whole Hz ([R3](research.md)).
4. **Timing against the written music.** A new pure module `present::onset` turns the engine's onset deviation in beats into a note fraction with direction, the mark tiers and the Overview's mean and spread; a Preferences switch adds the milliseconds as a byline ([contract](contracts/onset-presentation.md), [R8](research.md)).

5. **A full-screen score, read page by page.** The Score view's notation can fill the screen one page at a time with nothing else on it but a status line ([R9 to R12](research.md), [contract](contracts/fullscreen-score.md)).
   - A new pure module `present::pages` cuts the laid-out systems into pages that fit the screen height and keeps the player's place across a resize by the first measure of the page.
   - `ScoreCanvas` gains a **paged** mode: a second canvas shows one page and is inert (no selection, no keys). The Score view's own canvas is untouched, so leaving returns to it by a measure-to-scroll mapping.
   - A new `ui/fullscreen_score.rs` holds that canvas, the status line and the page-turn input. The window gets a third root-stack page for it, a `win.fullscreen-score` action (F11, header button), and switches every other action off while the mode is on.
   - While the mode is on the screen is kept from blanking, since the player reads while playing ([R12](research.md)).

6. **Symbols in the note details, and restrained numbers.** The selected note's details (side panel and one-line version) become readable at a glance, and every number shown is rounded to a useful step ([R14 to R17](research.md), [contract](contracts/detail-symbols.md)).
   - A new pure module `present::symbols` maps each value of a note's details to a symbol (first pass: ▲ ▼ ◀ ▶, a neutral dot, ✓ ○ ◌; item 7 replaces the direction symbols with a scale), a note value (quarter to thirty-second) and the plain words that become its tooltip and screen-reader text. `present::onset` gives the note value and drops "about"; `present::format` rounds to whole cents, 10 ms, whole qpm and whole percent.
   - A new `ui/symbol_icon.rs` draws the symbols itself, in the notation's palette hues, with the Bravura outlines the notation crate already holds for the note symbols, so no system font is needed ([R14](research.md)). The details rows and the one-line version are built from it; the direction words leave the visible text and become the tooltip.
   - Nothing changes in the engine, the notation crate or the Overview, take states and review status.

7. **A scale in place of the direction symbols.** The selected note's details show the cents and the onset each on a simple scale with ticks, a target marker in the middle and the note's value as a second marker; the direction symbols ▲ ▼ ◀ ▶ and the neutral dot go ([R18](research.md), [contract](contracts/detail-symbols.md)).
   - `present::symbols` loses the direction symbols (`Sharp`, `Flat`, `Early`, `Late`, `Neutral`) and gains `Scale { kind, position, beyond }` on `Cell`: cents ±50 with a tick every 10, onset ±1/4 note with ticks at the note-fraction steps, the marker at the shown figure, a value past an end sitting at the end.
   - A new `ui/scale_gauge.rs` paints the scale in two sizes: regular in the side panel, small in the one-line version under the notation, which wraps in a narrow window. `ui/symbol_icon.rs` keeps the status symbols and the note symbols. `figure_cell` places gauge, symbol and text together.
   - The notation's marks, the Overview, the words in the tooltip and the announced text do not change. Each playing of a note gets its own pair of scales.

8. **A stable details pane, a logarithmic onset scale, selectable ranges.** Clicking quickly through the notes must not move or resize anything in the details (FR-034, FR-038; [R19 to R21](research.md), [contract](contracts/detail-symbols.md)).
   - **Stable layout.** The details host is built once per take with a fixed number of playing slots, the most playings any note of the take has, capped at a named constant (`PLAYING_SLOTS_MAX`) beyond which the slots scroll. Selecting a note fills values into slots and fades the unused ones (kept in the layout, hidden from the accessibility tree) instead of adding or removing rows. The "Select a note…" text is drawn in the same host, over blanked slots, so it neither adds nor removes height. The one-line version under the notation reserves the same height and gives the status word one fixed width, so nothing in it shifts either. Missing values (string, position, a deviation) keep their place and show a dash.
   - **Break before the scale.** In a narrow panel or window a scale keeps its full drawn length (a fixed minimum width in `em`, never shrunk or clipped): the label and the status word share its line only while there is room and otherwise move to the next line first, in the panel's rows (label above the cell) and in the one-line version (the items wrap, a label never stays on a line that squeezes its scale). Where it breaks depends only on the width, never on the note, so the layout stays stable while clicking through ([R19](research.md)).
   - **No text beside the scales.** `Cell` loses `text` for the cents and the onset and loses the note symbol and the ">" mark; the exact amount is the tooltip and the announced text. The millisecond switch adds milliseconds to those (the Overview keeps its byline); `DetailRow.byline` goes. `symbol_icon.rs` keeps only the status symbols, so the Bravura note outlines it used are no longer needed there.
   - **Logarithmic onset scale.** The onset marker's place is `(grid step + 1) / steps` on the scale: the target is 1/64 note or less, then one equal step per doubling (1/32, 1/16, 1/8, 1/4). The cents scale stays linear.
   - **Ranges.** Two session settings, the cents range (narrow ±25, normal ±50, wide ±100) and the onset range (narrow ±1/8, normal ±1/4; no wide), set in Preferences, change only the outermost value, never the drawn length. `Scale` carries its tick count so the gauge draws any range.
   - The engine, the notation's marks, the Overview and all rounding are unchanged.
## Technical Context

**Language/Version**: Rust 1.100.1 (pinned in `rust-toolchain.toml`), edition from the workspace

**Primary Dependencies**: `gtk4` 0.11 (`v4_16`), `libadwaita` 0.9 (`v1_6`: `OverlaySplitView`, `BreakpointBin`, `Dialog`), `glib`/`gio` 0.22, `gettext-rs`, the workspace crates `hindsight-core`, `hindsight-io`, `hindsight-notation`. No new dependency.

**Storage**: None. The session is the unit of use (FR-027); the engine holds everything in memory.

**Testing**: `cargo test` for `tests/present` (pure wording, new `glance.rs` and `symbols.rs` (also the scale positions and ticks), updated `format.rs` and `onset.rs`), `tests/marks.rs`, `tests/gate.rs`; the `ui` test target (custom harness, private headless compositor, ADR 0024) for windows, dialogs and layout; manual checks in `tests/manual` (Orca, HIG, a real full-screen run on GNOME, the idle inhibit). New: `tests/present/pages.rs` (pagination, anchors) and `tests/ui/fullscreen.rs` (enter and leave, page turns, status line, disabled actions, place kept both ways), `tests/present/symbols.rs` (value to symbol, note value, words) and, in `tests/ui/report.rs`, the details cells (symbol, tooltip, announced text, one-line version, milliseconds byline). `tests/present/palette.rs` gains a contrast check of the symbol and marker hues, and of the scale's line, ticks and target, on the panel's card background ([R14](research.md), [R18](research.md)). `tests/ui/report.rs` also checks the gauge's position, its small size at 360 px and a pair of scales per playing. Item 8 adds: `tests/present/symbols.rs` cases for the three cents and two onset ranges, the logarithmic positions and the tooltips with milliseconds; `tests/ui/report.rs` cases that click through notes with one, two and three playings, a missing string and no selection, and assert that the details host, the one-line version and every widget in them keep their allocated size and position; and `tests/ui/preferences.rs` cases for the two range settings.

**Target Platform**: GNOME 47 or later on Linux, x86_64 and aarch64, native executable, sandbox-clean.

**Project Type**: desktop-app (one process embedding the engine library).

**Performance Goals**: SC-004 (interactions under 100 ms while analysing) and SC-003 stay as they are. Opening a score creates one engine (a thread and a temp directory) and must feel immediate.

**Constraints**: Silence rule untouched; the ear-training gate must cover every new figure, including the header's concert pitch and the onset fractions and their millisecond byline. No engine or CLI change by this feature (it uses the 2.1.0 fields, `onset_deviation_beats` and `rhythm_beats`). All new text goes through `tr`/`ntr`. The full-screen pages must never move by themselves (FR-003): a page changes only on a key, click or tap, a resize or a text-scale change (which re-cut the pages and keep the place, [R9](research.md)). They draw the written notation only: no marks, no selection, no report data. The symbols and tooltips of the details are built from the rows the ear-training gate already covers, so they show nothing the rows do not, and the announced text stays words and never depends on the tooltip (FR-030, FR-038).

**Scale/Scope** (before item 8): One user, one score, pieces up to about 3,000 unfolded notes, a few dozen takes. About a dozen source files changed for items 1 to 4, one removed (`notes_table.rs`), one more ceased to be a widget (`score_list.rs`). Item 5 adds three files (`present/pages.rs`, `ui/fullscreen_score.rs`, tests) and touches `score_canvas.rs`, `score_page.rs` and `window.rs`. Pagination runs over at most a few hundred systems, once per layout. Item 6 adds two files (`present/symbols.rs`, `ui/symbol_icon.rs`) plus tests, and item 7 adds one more (`ui/scale_gauge.rs`) and reworks `present/symbols.rs`, `ui/symbol_icon.rs` and the details cells of `ui/take_page.rs`, and touches `present/format.rs`, `present/compare.rs` (its "shown" figures follow the new steps), `present/onset.rs`, `ui/take_page.rs` (details rows and the one-line version), `ui/overview.rs` and `ui/glance_panel.rs` (rounded figures), and `ui/score_page.rs` (percent).

## Constitution Check

*Gate: passes before research and again after design.*

| Principle / constraint | Verdict | Why |
|---|---|---|
| I. Silence while playing | Pass | No capture, no live data. The new panel and header line read only a finished `TakeReport`, shown through `present::gate` like every other figure (FR-021, FR-023). The full-screen score shows static notation only: it reads no report, draws no marks, follows nothing, and a page turns only on the player's input (FR-003, FR-037). Screen blanking is held off by the player's own session, not by anything heard. |
| II. Offline, robust analysis | Pass (no change) | The engine is untouched. |
| III. Context-aware reference | Pass | The reference line stays on the page (FR-017). The concert pitch makes the take-relative measurement visible instead of implying A4 = 440 Hz. Onset deviation is shown against the written music, using the engine's local-tempo figure, so the tempo is still factored out. |
| IV. Actionable, aggregated reports | Pass | The Overview (FR-019) is unchanged and still gives n and findings. The take tiles are the "pattern" form of a single take, each with its n. |
| V. Local-first, simple | Pass | No new dependency and no new layer. The engine swap is chosen over an engine API change because it is the smaller change ([R1](research.md)). The full-screen mode reuses the canvas and the window's root stack; the idle hold is GTK's own `Application::inhibit` ([R12](research.md)). |
| VI. Provenance and review status | Pass | The unreviewed notice and review status stay on every take page and the Overview. A replaced score is imported with the same provenance dialog. The full-screen status line shows the review status in all three states (FR-005, FR-037). |
| Compiled codebase, single process, in-process calls | Pass | One process, at most one live engine for the loaded score, plus a staged one for the length of an import. |
| Dev workflow | Pass | Principle I check recorded above; analysis and reference logic are not touched, so no new fixture takes are needed. |

Post-design re-check: the data model ([data-model.md](data-model.md)) adds only presentation values, a loaded-score slot that owns the engine, a staged slot, and the window's full-screen state (UI only, nothing in the session or the engine). The symbols of item 6, the scales of item 7 and the stable pane, logarithmic onset scale and ranges of item 8 add presentation values, two widgets (`SymbolIcon`, `ScaleGauge`) and two session settings, and read only rows the gate already covers (the fixed slots show no value the rows do not: blank slots carry no figure and no tooltip). No gate changes.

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
│   ├── onset-presentation.md
│   ├── fullscreen-score.md
│   └── detail-symbols.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/hindsight-app/
├── src/
│   ├── session.rs            # loaded slot owns the engine; stage/commit/discard; generation guard; ear-training, milliseconds and scale-range settings
│   ├── present/
│   │   ├── glance.rs         # NEW: tiles, concert pitch, left-out line (pure)
│   │   ├── onset.rs          # NEW: beats to note fraction, tiers, group mean and spread (pure)
│   │   ├── pages.rs          # NEW (full screen): systems to pages, place by first measure (pure)
│   │   ├── symbols.rs        # NEW (details): value to scale (logarithmic onset, ranges), status symbol, tooltip words (pure)
│   │   ├── marks.rs          # onset tiers follow onset.rs; MS_TIER_CUTS removed
│   │   ├── format.rs         # whole cents, 10 ms, whole qpm and percent (FR-039); tenths helpers go
│   │   ├── import.rs         # Duplicate outcome becomes AlreadyLoaded
│   │   ├── loss.rs           # loss text reused for the Replace Score? dialog
│   │   └── mod.rs
│   └── ui/
│       ├── window.rs         # no split view or sidebar; loaded score drives the page; full-screen page, action, idle hold
│       ├── score_page.rs     # gains Open Score… and the main menu in its header; Full Screen button (Score view only)
│       ├── score_canvas.rs   # paged mode: one page, inert; first visible measure, scroll to measure
│       ├── fullscreen_score.rs # NEW: paged canvas, status line, page-turn keys and click zones
│       ├── symbol_icon.rs    # NEW (details): draws the status symbols and note values; the value cell widget
│       ├── scale_gauge.rs    # NEW (scales): draws a scale with its target and value markers, in two sizes, any tick count
│       ├── score_list.rs     # REMOVED; the word helpers move to ui/score_words.rs
│       ├── take_page.rs      # view stack, summary sections removed; side panel added
│       ├── notes_table.rs    # REMOVED
│       ├── glance_panel.rs   # NEW: tile widgets, facts, details host (fixed slots, item 8), About dialog
│       ├── overview.rs       # group onset mean and spread as fractions, ms byline
│       ├── preferences.rs    # adds the milliseconds-byline switch and the two scale-range rows
│       └── dialogs.rs        # Replace Score? dialog beside Quit?
├── tests/
│   ├── present/glance.rs     # NEW
│   ├── present/onset.rs      # NEW
│   ├── present/pages.rs      # NEW (full screen)
│   ├── present/symbols.rs    # NEW (details, scales); format.rs, onset.rs, palette.rs updated
│   ├── ui/fullscreen.rs      # NEW (full screen)
│   ├── ui/                   # score-list and Notes-table tests removed or rewritten
│   └── manual/hig-review.md  # Orca note details check
po/hindsight-app.pot          # regenerated with tools/update-pot.sh
docs/adr/0027-…               # NEW: take page is one view; supersedes 0022
docs/adr/0028-…               # NEW: an engine lives exactly as long as its score
```

**Structure Decision**: keep the existing crate split. Wording stays in `present` (free of widgets, unit-testable); widgets stay in `ui`; session logic stays widget-free. `glance_panel.rs` is a new file only because `take_page.rs` is already 1,500 lines and loses its summary code.

## Complexity Tracking

No constitution violations. The one non-obvious design cost, a staged engine per import, is justified in [research R1](research.md).
The second design cost is a paged mode inside `ScoreCanvas`, which is already about 1,100 lines: the alternative, a separate page widget, would copy the render-node cache and the item painting. The mode is a handful of fields and one branch in `paint`, `measure` and the input handlers, and it is justified in [research R10](research.md).
The third is a small widget that draws symbols, instead of writing them as text: the note symbols (sixteenth and thirty-second) are missing from most fonts, and the same drawing then gives every symbol the notation's own shape ([research R14](research.md)).
The fourth is a second small widget, the scale gauge, rather than the stock `LevelBar` or `Scale`, which have no fixed target ring and would announce a number the words already give ([research R18](research.md)).
The fifth is reserving blank space for playings a note may not have, instead of letting the details grow and shrink: it costs some panel height in a take with repeated notes, and it is the only way to keep every widget in place while the player clicks through the notes ([research R19](research.md)).

---

description: "Task list for the 2026-12-18 revision of the desktop app, the 2026-12-19 full-screen score and the scales and symbols in the note details"
---

# Tasks: Desktop app, one loaded score, a glanceable take page, a full-screen score and scales and symbols in the note details

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/glance-presentation.md](contracts/glance-presentation.md), [contracts/onset-presentation.md](contracts/onset-presentation.md), [contracts/fullscreen-score.md](contracts/fullscreen-score.md), [contracts/detail-symbols.md](contracts/detail-symbols.md), [quickstart.md](quickstart.md)

**Tests**: included. The project's existing suites reference the removed widgets, so they must be rewritten anyway, and the plan names new tests (`tests/present/glance.rs`, the replace flow, the panel).

**Organization**: grouped by the spec's user stories. All paths are relative to the repository root; `app/` below stands for `crates/hindsight-app/`. Build and test only in the devcontainer or Flatpak (`CLAUDE.md`).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1 open a score, US2 add a take, US3 read the report, US4 patterns across takes, US5 rate yourself first

## Phase 1: Setup

- [X] T001 Record the baseline in the devcontainer: run `cargo test --workspace` and `cargo test -p hindsight-app --test ui` as in [quickstart.md](quickstart.md) section 1, and note any failure that exists before the change
- [X] T002 Move `review_status_words`, `provenance_words` and `inconsistent_words` from `app/src/ui/score_list.rs` to a new `app/src/ui/score_words.rs`, declare it in `app/src/ui/mod.rs` and update the imports in `app/src/ui/score_page.rs`, `app/src/ui/dialogs.rs` and `app/src/ui/window.rs` (research R7)

---

## Phase 2: Foundational (blocks every user story)

**Purpose**: the engine lives and dies with its score, and the ear-training setting moves out of the engine. Behaviour stays the same until Phase 3.

- [X] T003 In `app/src/session.rs`, replace the `engine` field with the `loaded` and `staged` slots, `ear_training` and `generation` of [data-model.md](data-model.md) (`Session.loaded`, `Session.staged`, `Session.ear_training`, `Session.generation`). Add `engine() -> Result<Engine>` (error "no score loaded") and `loaded() -> Option<ScoreSummary>`. `Session::new` and `with_config` keep the config but create no engine. `import_with` creates a new `Engine` from the config and the session's ear-training value for each open and, while nothing is loaded, commits it as `loaded`. `shutdown` shuts down both slots' engines
- [X] T004 In `app/src/session.rs`, add `ear_training()` and `set_ear_training(bool)` (stores the value and writes it to the loaded engine, if any); make `take_report` (the `gate` call) and `refresh` (the ear-training check near the polling code) read the session's value instead of `engine.settings()`
- [X] T005 In `app/src/ui/preferences.rs`, build the dialog over the session (`ear_training()` and `set_ear_training`) instead of an `&Engine`, and update its call in `app/src/ui/window.rs` so Preferences works with no score loaded (research R1, consequences)
- [X] T006 [P] Adapt the remaining `.engine` users to `.engine()?` (or a `let` with a fallback) in `app/src/ui/take_page.rs`, `app/src/ui/score_page.rs` (including the `Settings` read for the take rows, now `session.ear_training()`) and `app/src/ui/window.rs` (the `loss_summary` call)
- [X] T007 [P] Adapt the tests to the new accessors in `app/tests/support/mod.rs`, `app/tests/support/reports.rs` and `app/tests/ui/{gate,report,keyboard,session,pseudo,import,adaptive,takes,walkthrough,canvas,widgets,overview}.rs` (`.engine` becomes `.engine()?` or `.engine().unwrap()`)

**Checkpoint**: `cargo build -p hindsight-app` and the existing suites pass, except tests that assert the first score being created in a pre-existing engine.

---

## Phase 3: User Story 1 - Open a score and trust it (Priority: P1)

**Goal**: one loaded score, no list; opening another replaces it only after a successful import and a confirmation when work is at stake (FR-009, FR-033).

**Independent Test**: [quickstart.md](quickstart.md) section 2, steps 1 to 6.

### Tests for User Story 1

- [X] T008 [P] [US1] In `app/tests/present/import.rs`, replace the `Duplicate` outcome and state cases with `AlreadyLoaded`, and drop the `DuplicateScore` mapping cases
- [X] T009 [P] [US1] In `app/tests/present/loss.rs`, add cases for the Replace Score? sentence (counts of takes, ratings, reports, a running analysis) sharing the Quit? wording
- [X] T010 [P] [US1] In `app/tests/ui/session.rs`, replace the duplicate and name-clash cases with: no score means `engine()` errors; a successful open creates the engine; opening another file stages it and leaves the loaded engine usable until commit; after `commit_staged` the old engine handle returns the shut-down error and the old take is not reachable; `discard_staged` shuts the staged engine down; a failed import and a cancelled Choose Part leave the loaded score untouched; the same file (equal `source.sha256`) gives `AlreadyLoaded`; a changed file with the same title replaces without a clash warning
- [X] T011 [P] [US1] In `app/tests/ui/import.rs`, `app/tests/ui/smoke.rs`, `app/tests/ui/walkthrough.rs` and `app/tests/ui/pseudo.rs`, remove the score-list selection steps and the name-clash banner check; add UI tests for the Replace Score? dialog (Cancel is the default; Replace swaps the page; no dialog when the loaded score has no takes; a running analysis is named; cancel and failure leave the page as it was)

### Implementation for User Story 1

- [X] T012 [US1] In `app/src/present/import.rs`, replace `ImportOutcome::Duplicate` and `ImportState::Duplicate` with `AlreadyLoaded` and drop the `DuplicateScore` mapping
- [X] T013 [US1] In `app/src/session.rs`, change `ImportReply` (remove `NameClash` and `Duplicate`; add `Staged(ScoreSummary)` and `AlreadyLoaded`), make `import_with` stage into a new engine when a score is loaded, compare the staged `source.sha256` with the loaded one, and add `commit_staged` (swap the `loaded` slot, shut the old engine down, clear the score and notation caches, `report_history`, `attach_queue`, `media_failures` and the polling source, increment `Session.generation`, notify) and `discard_staged` (data-model.md transitions)
- [X] T014 [P] [US1] In `app/src/present/loss.rs`, make `loss_summary` read the loaded engine (zero loss when none) and add the Replace Score? heading and button texts beside the existing sentence
- [X] T015 [P] [US1] In `app/src/ui/dialogs.rs`, add the *Replace Score?* dialog (Cancel default, destructive **Replace**) and update `shortcuts_window` so Ctrl+O reads "Open Score… (replaces the loaded score)"
- [X] T016 [US1] In `app/src/ui/score_page.rs`, give the page's header the **Open Score…** button and the main menu button (formerly in the sidebar header), remove its dependence on a selected score id
- [X] T017 [US1] In `app/src/ui/window.rs`, remove the `NavigationSplitView`, the sidebar and `ScoreList`; `refresh` shows the empty state or the score page for `session.loaded()`; `import_flow` handles `Staged` (ask first when `loss_summary` needs a dialog, then `commit_staged`, or `discard_staged` on Cancel), `AlreadyLoaded` (toast) and `Imported`; `open_take`, `choose_takes` and `add_takes_paths` use `session.loaded()`; update `menu_buttons`, names and `update_add_takes`
- [X] T018 [US1] Delete `app/src/ui/score_list.rs` and its declaration in `app/src/ui/mod.rs`; remove every remaining reference, then run the suites from T008 to T011 and fix failures

**Checkpoint**: the app opens, replaces and refuses scores per FR-033; Phase 3 tests pass.

---

## Phase 4: User Story 2 - Add a take from a file (Priority: P1)

**Goal**: takes belong to the loaded score; replacing a score never lets an old attach or analysis report into the new one.

**Independent Test**: [quickstart.md](quickstart.md) section 2 step 6, and add audio and video takes to the loaded fixture score.

- [X] T019 [P] [US2] In `app/tests/ui/takes.rs`, drop the score-selection steps; add a test that replacing the score while a take is attaching or analysing leaves no stale state, toast or failure in the new session
- [X] T020 [US2] In `app/src/session.rs`, capture `Session.generation` in `add_takes`, `retry_media`, the attach-queue pump, `analyse_again` and the polling `refresh`, and drop a task's result, failure record and notification when the generation has changed
- [X] T021 [US2] In `app/src/ui/score_page.rs` and `app/src/ui/window.rs`, make **Add Takes** and **Choose another file** act on the loaded score only, and disabled while the score is inconsistent or none is loaded (FR-007)

**Checkpoint**: US1 and US2 work together; the old take-list behaviour is unchanged.

---

## Phase 5: User Story 3 - Read the report on a take (Priority: P1)

**Goal**: the take page is one view: notation plus a collapsible side panel with three tiles and the selected note's details; the concert pitch comes first and is always visible (FR-016, FR-034, FR-035).

**Independent Test**: [quickstart.md](quickstart.md) section 3, steps 1 to 6 and 8.

### Tests for User Story 3

- [X] T022 [P] [US3] Create `app/tests/present/glance.rs` (register it in `app/tests/present/main.rs`): one case per row of [contracts/glance-presentation.md](contracts/glance-presentation.md): the pitch conversion examples (0 → 440, −14 → 436, +20 → 445), no pitch without an offset, low-confidence gives the pitch and status only, the tempo and accuracy rows and their "not enough notes" thresholds, the left-out line, and a `Hidden` gate gives an empty `Glance`; thresholds are referenced by their constants
- [X] T023 [P] [US3] Rewrite the take-page tests in `app/tests/ui/report.rs`, `app/tests/ui/widgets.rs`, `app/tests/ui/canvas.rs`, `app/tests/ui/keyboard.rs`, `app/tests/ui/adaptive.rs`, `app/tests/ui/pseudo.rs` and `app/tests/ui/walkthrough.rs`: no Notes view and no Summary page, Alt+1 to Alt+3 only on the score page, the panel sits on the start side beside the notation with the tiles above the details, F9 and the header toggle hide and show it, the header shows "A4 ≈ … Hz" while it is hidden and a one-line detail appears under the notation, at 360 px the panel starts hidden and opens over the notation, the announced note text is unchanged, About this analysis lists versions, the comparison and earlier reports

### Implementation for User Story 3

- [X] T024 [US3] Create `app/src/present/glance.rs` (add to `app/src/present/mod.rs`): `Glance`, `PitchTile` (`PitchTile.hz`, `headline`, `note`, `n`), `TempoTile` (`TempoTile.word`, `TempoTile.n`), `AccuracyTile` (`AccuracyTile.figure`, `AccuracyTile.n`), `StatusLine` and `Glance.left_out` per [data-model.md](data-model.md), the `glance(report, visibility)` function and the constants `STEADY_DRIFT_PERCENT` and `MIN_NOTES_FOR_TILE` of the contract; all texts through `tr`/`ntr`
- [X] T025 [P] [US3] Create `app/src/ui/glance_panel.rs` (declare in `app/src/ui/mod.rs`): the tile widgets (one large figure or word plus one phrase and the n in secondary text, concert pitch tile larger), the small print (status and reason, rating, reference line, review notice, left-out line), the **About this analysis** button, and the host for the note details; the pitch tile is not colour-dependent and the tiles are labelled for screen readers
- [X] T026 [US3] In `app/src/ui/glance_panel.rs`, add the *About this analysis* `adw::Dialog` with the versions row, the comparison with the previous report and the "Previous reports" list, moved from the `Comparison` and `History` sections of `app/src/ui/take_page.rs` (research R6), and a one-sentence comparison label under the tiles
- [X] T027 [US3] In `app/src/ui/take_page.rs`, remove the `ViewStack`, `ViewSwitcherBar`, the Summary page, `SummarySection`, `report_sections` and every `NotesTable` use; build `adw::BreakpointBin` (breakpoint `max-width: 720sp`) around an `adw::OverlaySplitView` with the panel on the start side, the notation, banners and occurrence switcher as content, a header `gtk::ToggleButton` bound to `show-sidebar`, a page-scoped F9 action, and the details line under the notation (research R2)
- [X] T028 [US3] In `app/src/ui/take_page.rs`, feed the panel from `present::glance` on every refresh, show "A4 ≈ … Hz" as the header's `adw::WindowTitle` subtitle while the panel is hidden, keep `show_details` and the screen-reader announcement, make the canvas's "Enter" request show the panel (when hidden) and focus the details, and handle the low-confidence and not-analysable states per FR-018
- [X] T029 [US3] Delete `app/src/ui/notes_table.rs` and its declaration in `app/src/ui/mod.rs`; in `app/src/ui/window.rs` make `show_view` (Alt+1 to Alt+3) act on the score page only, and add the F9 row to `shortcuts_window` in `app/src/ui/dialogs.rs`
- [X] T030 [US3] Run the suites from T022 and T023 and `app/tests/marks.rs`, and fix failures

**Checkpoint**: a take report reads at a glance; US1, US2 and US3 work together.

---

## Phase 6: User Story 4 - See patterns across takes (Priority: P2)

**Goal**: the Overview works unchanged for the loaded score (FR-019).

**Independent Test**: with three analysed takes on the loaded score, the Overview shows groups with n and findings.

- [X] T031 [P] [US4] In `app/tests/ui/overview.rs`, drop the score-selection steps and assert the Overview's content for the loaded score, including that a replaced score's takes never show
- [X] T032 [US4] In `app/src/ui/score_page.rs`, make the Overview refresh use `session.engine()` of the loaded score only and clear when the score is replaced

---

## Phase 7: User Story 5 - Rate yourself before the report (Priority: P2)

**Goal**: ear training gates every new figure, and the setting belongs to the player.

**Independent Test**: [quickstart.md](quickstart.md) section 3 step 7.

- [X] T033 [P] [US5] In `app/tests/ui/gate.rs`, assert that with ear training on neither the tiles nor the header's concert pitch show before the rating and both show after; assert the setting can be changed with no score loaded and survives a replacement
- [X] T034 [US5] In `app/src/ui/take_page.rs` and `app/src/ui/glance_panel.rs`, pass the gate's `Visibility` to `present::glance` and show the rating prompt instead of the tiles and the header line while the take is hidden; reach Preferences from the empty-state menu in `app/src/ui/window.rs`

---

## Phase 8: Onset as a note fraction (FR-036; serves US3 and US4)

**Goal**: a note's onset deviation reads as a fraction of a whole note against the written music, in the details, the announced text, the mark sizes and the Overview, with the milliseconds as an opt-in byline. The engine already gives the beats (`onset_deviation_beats`, `rhythm_beats`); no engine change.

**Independent Test**: [quickstart.md](quickstart.md) section 3a.

**Note**: these tasks were added after the others were done, so their IDs follow the Polish phase's; the order below is the execution order. `app/` stands for `crates/hindsight-app/`.

### Tests

- [X] T043 [P] [US3] Create `app/tests/present/onset.rs` (register it in `app/tests/present/main.rs`): one case per row of [contracts/onset-presentation.md](contracts/onset-presentation.md) for `note_fraction` and `spread_fraction`, both signs, each midpoint exactly on its boundary (rounds up), "on the beat" has no direction, `beats = ±0.25` reads "about 1/16 note", a spread of 0 reads "±1/64 note", values above 1/4 read "over 1/4 note" and "over ±1/4 note"; the cut-offs are referenced by their constants
- [X] T044 [P] [US3] In `app/tests/marks.rs`, replace the millisecond tier cases with cases built from `onset_deviation_beats` (tier 1 to 4 at the contract's boundaries, chevron direction from the sign, tier 1 chevron kept for "on the beat"); keep the cents cases
- [X] T045 [P] [US3] In `app/tests/ui/report.rs` (the "Onset (ms)" check near the details test) and `app/tests/ui/gate.rs` (the check that builds the figure text of a note), assert the onset row reads the fraction words, the milliseconds appear only while the setting is on, and that with ear training on and no rating neither the fraction nor the byline shows; add a Preferences case in `app/tests/ui/widgets.rs` (or the file that already covers the Preferences dialog): the switch is off by default, and changing it updates the shown details and the announced text at once, with no score loaded too

### Implementation

- [X] T046 [US3] Create `app/src/present/onset.rs` (add to `app/src/present/mod.rs`): `OnsetFigure` and `SpreadFigure` per [data-model.md](data-model.md), `note_fraction`, `spread_fraction`, `byline` (wraps `format::ms_text`), and the named constants `ON_THE_BEAT`, `GRID` and `OVER`; all texts through `tr`
- [X] T047 [US3] In `app/src/present/marks.rs`, take the onset mark's tier and direction from `note_fraction(note.onset_deviation_beats)` and remove `MS_TIER_CUTS`; a note with no beats figure gets no onset mark
- [X] T048 [US3] In `app/src/session.rs`, add `show_milliseconds` (data-model.md `Session.show_milliseconds`: default off, session-owned, not written to any engine) with a getter and a setter, and in `app/src/ui/preferences.rs` add a switch row for it beside ear training; a change refreshes every shown note, the Overview and the announced text through the same refresh path as the ear-training change
- [X] T049 [US3] In `app/src/ui/take_page.rs`, replace `ms_text` and the "Onset (ms)" detail row (`note_detail_rows`) with an "Onset" row that shows `note_fraction(...).words` from `note.onset_deviation_beats`, adds the `byline` of `note.onset_deviation_ms` under it only when `session.show_milliseconds()` is on, and shows the dash where the engine gives no figure; the announced text and the one-line detail under the notation use the same string; keep the gate's `Visibility` check around both
- [X] T050 [US4] In `app/src/ui/overview.rs`, change `group_subtitle`'s rhythm line to the mean as `note_fraction(rhythm_beats.mean)` and the spread as `spread_fraction(rhythm_beats.sd)` with the n of `rhythm_beats`, adding the `rhythm_ms` mean and spread as a byline only when the setting is on; update the expectation in `app/tests/ui/overview.rs` (the `stat_text` check near line 269) accordingly; leave `app/src/present/compare.rs` on milliseconds
- [X] T051 [US3] Run `app/tests/present`, `app/tests/marks.rs` and the `ui` target (T043 to T045), and fix failures

**Checkpoint**: onset reads as a note fraction everywhere it is shown; the milliseconds appear only on request.

---

## Phase 9: Full-screen score (FR-037; extends the Score view of US1)

**Goal**: the Score view's notation can fill the screen one page at a time, with only a status line besides it, turned by keys and clicks, left by Escape or F11, keeping the player's place both ways (FR-037, plan item 5). No engine change and no session change: the state is the window's alone.

**Independent Test**: [quickstart.md](quickstart.md) section 3b.

**Note**: FR-037 has no story of its own in the spec, so these tasks carry the label of the Score view's story, [US1]. They were added after the others were done, so their IDs follow the Polish phase's; the order below is the execution order. `app/` stands for `crates/hindsight-app/`. Rules, texts and constants are in [contracts/fullscreen-score.md](contracts/fullscreen-score.md) and [research.md](research.md) R9 to R13; this list does not repeat them.

### Tests for the full-screen score

- [X] T054 [P] [US1] Create `app/tests/present/pages.rs` (register it in `app/tests/present/main.rs`): one case per rule 1 to 6 of the contract's Pagination section for `paginate` and `page_of_measure`, a system taller than the height standing alone, an anchor before, inside and after the pages, equal inputs giving equal pages, and a smaller height never giving fewer pages
- [X] T055 [P] [US1] In `app/tests/ui/canvas.rs`, add cases for the paged canvas: the page count follows the height given; `painted_systems` lists exactly the current page's systems; a click selects nothing, the navigation keys do nothing and the canvas is not focusable; `turn` stops at both ends and returns whether the page changed; `page-changed` is emitted with the page and the count; after a width change the page holding the anchor measure is shown; `first_visible_measure` and `scroll_to_measure` agree on a scrolled Score canvas
- [X] T056 [P] [US1] Create `app/tests/ui/fullscreen.rs` (register it in `app/tests/ui/main.rs`, with `tests()` in `all_tests`): the contract's UI test list in its "Tests that pin this contract" section, with the window tests driven through the `win.fullscreen-score` action, key events and a click at a position in each zone; assert the window's `fullscreened` request, not the compositor's answer, which the headless compositor may not give

### Implementation for the full-screen score

- [X] T057 [US1] Create `app/src/present/pages.rs` (declare it in `app/src/present/mod.rs`): `SystemSpan`, `Pages` (constraints of `Pages.ranges` in [data-model.md](data-model.md): ranges non-empty, consecutive, covering every system once) and `Page`, with `paginate`, `page_of_measure` and the "Page {n} of {m}" text through `ntr`/`tr`; no GTK, no I/O
- [X] T058 [US1] In `app/src/ui/score_canvas.rs`, add the paged mode of [research.md](research.md) R10: `set_paged`, `turn` (with a `Turn` enum: next, previous, first, last), `set_anchor_measure`, `anchor_measure`, `page_count`, `current_page`, `first_visible_measure`, `scroll_to_measure` and the `page-changed` signal; build the spans from the layout and call `paginate` with the allocated height in `update_layout`; in paged mode `paint` draws only the current page translated to its top, `measure` reports no natural height, the key and click handlers do nothing, and the canvas is not focusable and never gets marks; an unpaged canvas behaves exactly as before
- [X] T059 [US1] Create `app/src/ui/fullscreen_score.rs` (declare it in `app/src/ui/mod.rs`) with the widget of research R10 and R11: the vertical box (paged canvas, then the status line of the contract), `PREVIOUS_ZONE_FRACTION`, the key controller (no handling of keys with Ctrl, Alt or Super), the click gesture with its two zones, `show(summary, notation, anchor_measure)` and `anchor_measure()` for leaving, the "Page n of m" announcement on each turn through `Accessible::announce`, the widget names in a `names` module, and accessors the tests read (status text, page text); the status line uses `score_words::review_status_words` and the dimmed caption style
- [X] T060 [US1] In `app/src/ui/score_page.rs`, add the **Full Screen** header button (icon `view-fullscreen-symbolic`, tooltip "Full Screen (F11)", `action-name` `win.fullscreen-score`), shown only while the Score view is the visible view of the view stack, with a getter for tests
- [X] T061 [US1] In `app/src/ui/window.rs`, add the `FULLSCREEN` page to `pages` and to `root_stack`, the `FULLSCREEN_SCORE` name to `actions`, the `win.fullscreen-score` action with the accelerator F11, and `enter_fullscreen`/`leave_fullscreen` as in the contract's "Entering and leaving" and "Place into and out of the mode" (state fields `active` and `was_fullscreen` of the data model's Full-screen state); the action's enabled state follows the contract's four conditions and is updated from `refresh`, the navigation view's visible page, the view stack's visible view and `imports_running`; Escape in the mode leaves it
- [X] T062 [US1] In `app/src/ui/window.rs`, finish the mode's edges: disable the actions of the contract's Inside-the-mode table on entering and restore them on leaving (`add-takes` through `update_add_takes`); make `refresh` leave the mode first when the loaded score changed and otherwise leave `root_stack` alone while it is active (it sets the visible page on every session change today, and analysis progress polling triggers it); end the mode when the window manager ends fullscreen, acting only after `seen_fullscreen` of the data model; start the idle hold on entering and release it on leaving and when the window is destroyed (`idle_cookie`, research R12)
- [X] T063 [P] [US1] In `app/src/ui/dialogs.rs`, add F11 and the full-screen page keys to `shortcuts_window` beside the Score notation group, in the wording of the spec's Keyboard table
- [X] T064 [US1] Run `app/tests/present`, the `canvas` and `fullscreen` tests of the `ui` target (T054 to T056) and the rest of the `ui` target, and fix failures; the existing canvas, keyboard and adaptive tests must pass unchanged

**Checkpoint**: the full-screen score works per FR-037; the quickstart's section 3b steps 1 to 7 pass in the real app.

---

## Phase 11: Symbols in the note details and restrained numbers (FR-038, FR-039; serves US3 and US4)

**Goal**: the selected note's details read at a glance (a direction symbol and a note symbol instead of "early"/"1/16", a symbol before the status word, the direction words in a tooltip), and every number the app shows is rounded to a useful step: whole cents, 10 ms, whole percent (plan item 6, [research](research.md) R14 to R17). No engine, session or notation-crate change.

**Independent Test**: [quickstart.md](quickstart.md) section 3c.

**Note**: these tasks were added after the others were done, so their IDs follow Phase 10's; the order below is the execution order, and Phase 11 sits before Polish only to keep the stories together. `app/` stands for `crates/hindsight-app/`. The cell fields are those of [data-model.md](data-model.md) "Details cells".

### Tests

- [X] T069 [P] [US3] In `app/tests/present/format.rs`, rewrite the cases for the steps of FR-039 and [research.md](research.md) R15: `cents` and `cents_text` in whole cents with the sign kept, ±0.4 reads "0" with no sign, ±0.5 rounds away from zero; `ms`, `ms_text` and `ms_unsigned` to the nearest 10 ms (4 reads "0", 5 reads "10", -15 reads "-20"); `percent` and `percent_signed` whole; `qpm` unchanged; non-finite values still read as the dash; the `cents_step` and `ms_step` helpers equal the shown text. The tenths and whole-millisecond helper cases go
- [X] T070 [P] [US3] In `app/tests/present/onset.rs`, drop "about" from every expected wording (for example "1/16 note late") and add the `note` field of the [onset contract](contracts/onset-presentation.md): `ThirtySecond`, `Sixteenth`, `Eighth`, `Quarter` for the four grid rows, none for "on the beat" and for "over 1/4 note"; the byline reads in 10 ms steps
- [X] T071 [P] [US3] Create `app/tests/present/symbols.rs` (register it in `app/tests/present/main.rs`): one case per row of [contracts/detail-symbols.md](contracts/detail-symbols.md) for `cents_cell`, `onset_cell`, `status_cell` and `missed_cell` (`Cell.symbol`, `Cell.note`, `Cell.over`, `Cell.text`, `Cell.words`, both signs, the neutral dot for a rounded zero, the six onset cases, the dash for a missing figure), and `Symbol::role` for every symbol
- [X] T072 [P] [US3] In `app/tests/present/compare.rs`, make the cases follow the shown figures: two notes whose cents differ by under half a cent, or whose milliseconds fall in one 10 ms step, count as equal; a difference that crosses a step counts as changed; a different result digest still gives `Changed` even when no shown figure differs, and equal digests still give `Same` ([research](research.md) R15)
- [X] T073 [P] [US3] In `app/tests/present/palette.rs`, add the check of [research.md](research.md) R14: each of `Sharp`, `Flat`, `Early`, `Late`, `Attention` and `Ink` reaches 3:1 against `card(style)` in every style (the function of T079). Expect it to fail for some dark or high-contrast hue until T079 adjusts the palette
- [X] T074 [P] [US3] In `app/tests/ui/report.rs` and `app/tests/ui/gate.rs`, update the details checks for [contracts/detail-symbols.md](contracts/detail-symbols.md): select a flat, early, wrong-pitch playing and assert each cell's symbol, visible text, tooltip and accessible description; `details_text` and the announced text hold the words (for example "17 cents flat", "1/16 note early", "Wrong pitch") and no symbol characters or "about"; the one-line version under the notation (panel hidden) shows the same cells; the milliseconds byline appears only with the preference on and in 10 ms steps; with ear training on and no rating, no cell, tooltip or announcement exists (FR-023)

### Implementation

- [X] T075 [US3] In `app/src/present/format.rs`, apply [research.md](research.md) R15: the named constants `CENTS_STEP`, `MS_STEP`, `PERCENT_STEP`; whole cents, 10 ms and whole percent in `cents`, `cents_unsigned`, `cents_text`, `ms`, `ms_unsigned`, `ms_text`, `percent` and `percent_signed`; zero never carries a sign; replace `cents_tenths`, `ms_whole` and `tenths_text` by `cents_step` and `ms_step` returning the rounded value in whole steps
- [X] T076 [US3] In `app/src/present/compare.rs`, make `shown` use `cents_step` and `ms_step` so "N of M notes differ" counts the notes whose shown figures differ (T072); the digest rule is unchanged
- [X] T077 [US3] Create `app/src/present/symbols.rs` (declare it in `app/src/present/mod.rs`): `Symbol` with `role()`, `NoteValue` and `Cell` as in data-model.md (`Symbol`, `NoteValue`, `Cell.symbol`, `Cell.note`, `Cell.over`, `Cell.text`, `Cell.words`), and `cents_cell`, `onset_cell`, `status_cell`, `missed_cell` per the contract; the symbol follows the rounded cents, `Cell.words` for an onset is `OnsetFigure.words`, and every string goes through `tr`
- [X] T078 [US3] In `app/src/present/onset.rs`, remove "about" from the wording (`tr("{fraction} note early")` and `late`), add `OnsetFigure.note: Option<NoteValue>` from the grid index (none for "on the beat" and "over"), keep `direction` and `tier` for the marks, and update the doc comments
- [X] T079 [US3] In `app/src/present/palette.rs`, add `card(style) -> Rgba`, the boxed-list row colour of each style (Adwaita `card_bg_color`: white in light and high contrast, `#3d3d3d` in dark), and nudge any hue that fails T073, keeping the canvas check (3:1) and the distinctness tests passing; note the changed hues in the doc comment
- [X] T080 [US3] Create `app/src/ui/symbol_icon.rs` (declare it in `app/src/ui/mod.rs`) per [research.md](research.md) R14 and the contract's widget section: `SymbolIcon` painting each `Symbol` (triangle, chevron, dot, check, ring, dashed ring) and each `NoteValue` (Bravura `NoteheadBlack`, stem, `Flag8thUp` to `Flag32ndUp` from `hindsight_notation::Glyph`, placed with `stem_up_se`) with a cairo path in the palette colour of the current style, sized in `em`, `accessible-role` presentation, repainting on `StyleManager` changes; and `figure_cell(&Cell) -> gtk::Widget` (icons, ">" for `Cell.over`, `Cell.text`, tooltip and accessible description set to `Cell.words`, `focusable`)
- [X] T081 [US3] In `app/src/ui/take_page.rs`, change `DetailRow` to carry a `Cell` (data-model.md `DetailRow.cell`, replacing `value`), build the cents, onset and status rows with the cells of T077 in `note_detail_rows` (the missed row with `missed_cell`), make `details_text` read `label` and `Cell.words` only, build the details list rows and the one-line version under the notation (`update_chrome`: `details_line` becomes a `gtk::Box` of the same cells) with `figure_cell`, and keep the milliseconds byline under the onset cell only with the preference on
- [X] T082 [US4] Update the remaining call sites and their tests for the steps of T075: `app/src/ui/overview.rs` (cents mean and spread, millisecond byline), `app/src/ui/glance_panel.rs` (tuning offset, the comparison sentence "Result changed: tuning offset {a} → {b} cents…"), `app/src/ui/score_page.rs` (progress percent), and the tests under `app/tests/ui/` that expect a decimal cents figure (`overview.rs`, `report.rs`, `takes.rs`, `walkthrough.rs`)
- [X] T083 Run `app/tests/present`, `app/tests/marks.rs` and the `ui` target (T069 to T074), and fix failures; the marks' tiers must not change, since they use the unrounded values

**Checkpoint**: the details show symbols and note symbols with the direction words in the tooltip, no figure carries a decimal, and the quickstart's section 3c steps 1 to 5 pass in the real app.

### Close-out

- [X] T084 [P] Regenerate `po/hindsight-app.pot` with `tools/update-pot.sh` for the changed and new strings (the "about" wording goes), and extend `app/tests/manual/hig-review.md` with the checks the headless compositor cannot show: the tooltip on hover and on Tab focus ([research](research.md) R16), Orca reading words and not symbol names, the symbols in dark and high-contrast styles, and the touch-only limitation noted for the usability test (SC-008)
- [ ] T085 Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` in the devcontainer, then walk through [quickstart.md](quickstart.md) section 3c in the real app, including a run without the Bravura font installed

---

## Phase 12: Scales in the note details (FR-038; serves US3)

**Goal**: in the selected note's details (side panel and one-line version), the cents and the onset are each drawn as a simple scale with ticks, a target marker in the middle and the note's value as a second marker, in place of the direction symbols ▲ ▼ ◀ ▶ and the neutral dot (plan item 7, [research](research.md) R18, [contract](contracts/detail-symbols.md)). The status symbols, the note symbols, the words in the tooltip and the announced text, the notation's marks and the Overview do not change. No engine, session or notation-crate change.

**Independent Test**: [quickstart.md](quickstart.md) section 3c.

**Note**: these tasks rework what Phase 11 built, so they run after it. `app/` stands for `crates/hindsight-app/`. The scale fields are those of [data-model.md](data-model.md) "Details cells" (`Scale.kind`, `Scale.position`, `Scale.beyond`, `Cell.scale`, `Symbol`).

### Tests

- [ ] T086 [P] [US3] In `app/tests/present/symbols.rs`, update the cases to the revised [contracts/detail-symbols.md](contracts/detail-symbols.md): drop the direction symbols and the neutral dot (`Symbol` has only `Correct`, `WrongPitch`, `Missed`); for `cents_cell` check `Cell.scale` (`Scale.kind` `Cents`, `Scale.position` at the whole-cent value over ±50, 0 for ±0.4, ±0.5 rounding away from zero, ±50 at ±1 without `Scale.beyond`, ±51 at ±1 with it); for `onset_cell` check the six rows (on the beat at 0 with no note symbol, the four grid values at ±0.125, ±0.25, ±0.5, ±1, over 1/4 at ±1 with `Scale.beyond` and `Cell.over`); the `Scale::ticks` tables of both kinds; `Scale::role` (`Sharp`, `Flat`, `Early`, `Late`, `Ink` on the target); no scale on a status cell or on a missing figure (the dash)
- [ ] T087 [P] [US3] In `app/tests/ui/report.rs` and `app/tests/ui/gate.rs`, update the details checks for the scales: select a flat, early, wrong-pitch playing and assert each cents and onset cell has a gauge whose marker is left of the target, plus its tooltip and accessible description; a note on the beat shows the marker on the target; `details_text` and the announced text hold the words and no symbol characters; the one-line version (panel hidden) shows both gauges in the small size and wraps onto a second row at 360 px without dropping one; a note played twice has two pairs of gauges; the milliseconds byline appears only with the preference on; with ear training on and no rating, no gauge, tooltip or announcement exists (FR-023). The palette check of T073 already covers the marker hues and `Ink` on the card colour, so it needs no new case

### Implementation

- [ ] T088 [US3] In `app/src/present/symbols.rs`, per [contracts/detail-symbols.md](contracts/detail-symbols.md) and [data-model.md](data-model.md) (`Symbol`, `ScaleKind`, `Scale.kind`, `Scale.position`, `Scale.beyond`, `Cell.scale`): remove `Sharp`, `Flat`, `Early`, `Late` and `Neutral` from `Symbol`; add `ScaleKind`, `Scale` with `ticks(kind)` and `role()` and the named span and tick constants (cents ±50 every 10, onset ±1/4 note at the note-fraction steps), and `Cell.scale`; make `cents_cell` and `onset_cell` fill the scale from the rounded figure (`format::cents_step`, the grid value of `onset::note_fraction`) and clamp it to ±1 with `Scale.beyond` set; the texts, the words and the note symbols are unchanged
- [ ] T089 [US3] Create `app/src/ui/scale_gauge.rs` (declare it in `app/src/ui/mod.rs`) per [research.md](research.md) R18 and the contract's widget section: `ScaleGauge::new(&Scale, GaugeSize)` with `GaugeSize::{Regular, Small}` painting, with GTK's snapshot in the palette colours of the current style, the line, the ticks, an end-stop at each end (heavier on the end a `Scale.beyond` value sits on), the hollow target ring at the middle and the filled value disc at `Scale.position`; fixed widths in `em` as named constants, `accessible-role` presentation, repainting on `StyleManager` changes
- [ ] T090 [US3] In `app/src/ui/symbol_icon.rs`, remove the direction shapes (triangle, chevron, dot) from the painted `Shape`s, keeping the check mark, the two rings and the note symbols, and change `figure_cell` to `figure_cell(&Cell, GaugeSize) -> gtk::Widget`: the `ScaleGauge` from T089 first when `Cell.scale` is set, then the status symbol, ">" for `Cell.over`, the note symbol and `Cell.text`, with the tooltip and accessible description still `Cell.words` and the cell `focusable`
- [ ] T091 [US3] In `app/src/ui/take_page.rs`, build the details list rows with `figure_cell(…, Regular)` and the one-line version under the notation (`update_chrome`) with `figure_cell(…, Small)` in a wrapping container (`gtk::FlowBox`; no new dependency) so the line wraps onto a second row where the window is too narrow (FR-038, SC-012); each playing's rows keep their own cells, so each playing has its own pair of scales. `details_text`, the announcement and the milliseconds byline are unchanged. Remove the now unused direction-symbol code and its imports
- [ ] T092 Run `app/tests/present`, `app/tests/marks.rs` and the `ui` target (T086, T087, T073) and fix failures; the marks' tiers must not change, since they use the unrounded values

**Checkpoint**: the details show a scale with a target marker in place of the direction symbols, in both layouts, and the quickstart's section 3c steps 1 to 5 pass in the real app.

### Close-out

- [ ] T093 [P] Regenerate `po/hindsight-app.pot` with `tools/update-pot.sh` (the direction-symbol strings go, if any changed), and extend `app/tests/manual/hig-review.md` with the checks the headless compositor cannot show: the scales and their target ring readable in dark and high-contrast styles and at a large text scale, the small size at 360 px, the end-stop on a value past an end, and Orca reading the words and not the scales
- [ ] T094 Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` in the devcontainer, then walk through [quickstart.md](quickstart.md) section 3c in the real app, including a run without the Bravura font installed. This is also the run that T085 asks for

---

## Phase 10: Polish & cross-cutting

- [X] T035 [P] Write `docs/adr/0027-take-page-is-one-view-with-a-side-panel.md` (decision of research R2 and R5; "Supersedes 0022")
- [X] T036 [P] Write `docs/adr/0028-an-engine-lives-exactly-as-long-as-its-score.md` (research R1; "Refines 0008")
- [X] T037 Set the status of `docs/adr/0022-notes-table-is-the-screen-reader-view-of-the-notation.md` to superseded by 0027
- [X] T038 [P] Extend `app/tests/manual/hig-review.md` with the Orca check of announced note details and the HIG review of the side panel (SC-011, quickstart section 4)
- [X] T039 [P] Regenerate `po/hindsight-app.pot` with `tools/update-pot.sh` and commit it with the changes
- [X] T040 Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` in the devcontainer; confirm the `hindsight-core` public-API snapshot is unchanged
- [ ] T041 Walk through [quickstart.md](quickstart.md) sections 2, 3 and 3a in the real app
- [ ] T042 Check whether the screenshots in `packaging/flatpak/screenshots/` still match the UI (the old window shows a score list) and replace them if not
- [X] T052 [P] Regenerate `po/hindsight-app.pot` with `tools/update-pot.sh` for the new onset strings, and extend the Orca check in `app/tests/manual/hig-review.md` to confirm the announced onset is the fraction (and the milliseconds with the switch on)
- [X] T053 Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` in the devcontainer once more after Phase 8
- [X] T065 [P] Extend `app/tests/manual/hig-review.md` with the full-screen checks the headless compositor cannot show: a real full-screen run on GNOME (quickstart 3b steps 2 to 8), Orca announcing "Page n of m", the idle hold (`gnome-session-inhibit --list`), and a foot pedal or page turner that sends keys
- [X] T066 [P] Regenerate `po/hindsight-app.pot` with `tools/update-pot.sh` for the new full-screen strings
- [ ] T067 Confirm in the sandbox check of [006-delivery](../006-delivery/spec.md) (the Flatpak manifest under `packaging/flatpak/`) that the idle hold works without a new permission; if it does not, add the smallest permission and say so in that spec
- [ ] T068 Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` in the devcontainer once more after Phase 9, then walk through [quickstart.md](quickstart.md) section 3b in the real app

---

## Dependencies & Execution Order

- **Phase 1** has no dependencies. **Phase 2** follows it and blocks everything below, except T022 and T024 (pure presentation, no session dependency), which may start at once.
- **US1 (Phase 3)** follows Phase 2 and owns `window.rs` and `session.rs` changes that the other stories build on, so it comes first.
- **US2** needs T013 (it edits the same session code). **US3** needs T017 (the page lives in the new window) except its pure parts T022 and T024. **US4** needs T017. **US5** needs T004, T005 and T028.
- **Phase 8 (onset)** needs T028 (details and announcement), T032 (Overview) and T034 (gate); T043 to T045 and T046 may start at once. T047 to T050 need T046; T049 and T050 need T048.
- **Phase 9 (full-screen score)** has no dependency on the open Polish tasks and needs only the finished window and canvas. T054 to T056 and T057 may start at once; T058 needs T057; T059 needs T058; T060 may run beside T059; T061 needs T059 and T060; T062 needs T061; T063 may run beside T061.
- **Phase 11 (symbols and precision)** needs Phases 8 and 9 done (it changes `onset.rs`, `take_page.rs` and the details they built). T069 to T074 and T075 may start at once; T076 needs T075; T077 needs T075 (it rounds cents); T078 needs T077 (`NoteValue`); T079 may run beside T077; T080 needs T077 and T079; T081 needs T077, T078 and T080; T082 needs T075; T083 follows T069 to T082; T084 and T085 follow T083.
- **Phase 12 (scales)** needs Phase 11 done (it reworks `symbols.rs`, `symbol_icon.rs` and the details cells of `take_page.rs`). T086 and T087 may start at once; T088 needs T086; T089 needs T088 (the `Scale` type); T090 needs T088 and T089; T091 needs T090 and T087; T092 follows T091; T093 may run beside T092; T094 follows T092 and T093.
- **Polish** follows the stories it documents; T035 to T039 may start once US3 is done; T052 and T053 follow Phase 8; T065 to T068 follow Phase 9.

### Within a story

Tests first and failing, then presentation (`present/`), then session, then widgets, then window wiring.

### Parallel opportunities

- Phase 2: T006 and T007 (different files) after T003 to T005.
- US1: T008, T009, T010 and T011 (tests), then T014 and T015 alongside T012 and T013.
- US3: T022, T023 and T024 start early; T025 runs beside T024 once the types exist.
- Phase 8: T043, T044 and T045 (tests, different files) beside T046; then T047, T048 and T050 touch different files and may run together once T046 exists.
- Phase 9: T054, T055 and T056 (tests, different files) beside T057; T060 beside T059; T063 beside T061.
- Phase 12: T086 and T087 (tests, different files) together; T093 beside T092.
- Phase 11: T069 to T074 (tests, different files) beside T075 and T079; then T076 and T082 (different files) beside T077; T084 runs once T083 passes, beside the first part of T085.
- Polish: T035, T036, T038, T039, T052, T065 and T066.

```text
Example, US3 in parallel:
  T022  tests/present/glance.rs          T024  present/glance.rs
  T023  tests/ui/* take-page rewrite     T025  ui/glance_panel.rs (tiles)
```

## Implementation Strategy

1. **MVP = Phases 1 to 3 (US1)**: one loaded score and the replace flow; the rest of the app works as before.
2. Add **US2** (guard against stale tasks) and **US3** (the take page): both are P1 and together deliver the revision's visible value. Validate with the quickstart after each.
3. **US4** and **US5** are small follow-ups; **Phase 8** adds the onset fractions on top of them; **Phase 9** adds the full-screen score (FR-037) on top of the Score view; **Phase 11** adds symbols in the note details and the rounding of every number (FR-038, FR-039); **Phase 12** replaces the direction symbols by scales with a target marker (FR-038); **Polish** closes with the ADRs, the catalogue and the manual checks.
4. When delivered, run `/speckit-wrapup-finish` so the living spec absorbs the revision and the plan, research and task files are removed.

## Notes

- `[P]` tasks touch different files; tasks in `session.rs`, `window.rs` and `take_page.rs` are sequential.
- Commit after each phase checkpoint. No engine or CLI code changes in this feature (Phases 8, 9 and 11 read fields and notation the app already has); if one appears necessary, stop and revisit [research R1](research.md).

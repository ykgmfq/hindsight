---

description: "Task list for the 2026-12-18 revision of the desktop app"
---

# Tasks: Desktop app, one loaded score and a glanceable take page

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/glance-presentation.md](contracts/glance-presentation.md), [quickstart.md](quickstart.md)

**Tests**: included. The project's existing suites reference the removed widgets, so they must be rewritten anyway, and the plan names new tests (`tests/present/glance.rs`, the replace flow, the panel).

**Organization**: grouped by the spec's user stories. All paths are relative to the repository root; `app/` below stands for `crates/hindsight-app/`. Build and test only in the devcontainer or Flatpak (`CLAUDE.md`).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1 open a score, US2 add a take, US3 read the report, US4 patterns across takes, US5 rate yourself first

## Phase 1: Setup

- [ ] T001 Record the baseline in the devcontainer: run `cargo test --workspace` and `cargo test -p hindsight-app --test ui` as in [quickstart.md](quickstart.md) section 1, and note any failure that exists before the change
- [ ] T002 Move `review_status_words`, `provenance_words` and `inconsistent_words` from `app/src/ui/score_list.rs` to a new `app/src/ui/score_words.rs`, declare it in `app/src/ui/mod.rs` and update the imports in `app/src/ui/score_page.rs`, `app/src/ui/dialogs.rs` and `app/src/ui/window.rs` (research R7)

---

## Phase 2: Foundational (blocks every user story)

**Purpose**: the engine lives and dies with its score, and the ear-training setting moves out of the engine. Behaviour stays the same until Phase 3.

- [ ] T003 In `app/src/session.rs`, replace the `engine` field with the `loaded` and `staged` slots, `ear_training` and `generation` of [data-model.md](data-model.md) (`Session.loaded`, `Session.staged`, `Session.ear_training`, `Session.generation`). Add `engine() -> Result<Engine>` (error "no score loaded") and `loaded() -> Option<ScoreSummary>`. `Session::new` and `with_config` keep the config but create no engine. `import_with` creates a new `Engine` from the config and the session's ear-training value for each open and, while nothing is loaded, commits it as `loaded`. `shutdown` shuts down both slots' engines
- [ ] T004 In `app/src/session.rs`, add `ear_training()` and `set_ear_training(bool)` (stores the value and writes it to the loaded engine, if any); make `take_report` (the `gate` call) and `refresh` (the ear-training check near the polling code) read the session's value instead of `engine.settings()`
- [ ] T005 In `app/src/ui/preferences.rs`, build the dialog over the session (`ear_training()` and `set_ear_training`) instead of an `&Engine`, and update its call in `app/src/ui/window.rs` so Preferences works with no score loaded (research R1, consequences)
- [ ] T006 [P] Adapt the remaining `.engine` users to `.engine()?` (or a `let` with a fallback) in `app/src/ui/take_page.rs`, `app/src/ui/score_page.rs` (including the `Settings` read for the take rows, now `session.ear_training()`) and `app/src/ui/window.rs` (the `loss_summary` call)
- [ ] T007 [P] Adapt the tests to the new accessors in `app/tests/support/mod.rs`, `app/tests/support/reports.rs` and `app/tests/ui/{gate,report,keyboard,session,pseudo,import,adaptive,takes,walkthrough,canvas,widgets,overview}.rs` (`.engine` becomes `.engine()?` or `.engine().unwrap()`)

**Checkpoint**: `cargo build -p hindsight-app` and the existing suites pass, except tests that assert the first score being created in a pre-existing engine.

---

## Phase 3: User Story 1 - Open a score and trust it (Priority: P1)

**Goal**: one loaded score, no list; opening another replaces it only after a successful import and a confirmation when work is at stake (FR-009, FR-033).

**Independent Test**: [quickstart.md](quickstart.md) section 2, steps 1 to 6.

### Tests for User Story 1

- [ ] T008 [P] [US1] In `app/tests/present/import.rs`, replace the `Duplicate` outcome and state cases with `AlreadyLoaded`, and drop the `DuplicateScore` mapping cases
- [ ] T009 [P] [US1] In `app/tests/present/loss.rs`, add cases for the Replace Score? sentence (counts of takes, ratings, reports, a running analysis) sharing the Quit? wording
- [ ] T010 [P] [US1] In `app/tests/ui/session.rs`, replace the duplicate and name-clash cases with: no score means `engine()` errors; a successful open creates the engine; opening another file stages it and leaves the loaded engine usable until commit; after `commit_staged` the old engine handle returns the shut-down error and the old take is not reachable; `discard_staged` shuts the staged engine down; a failed import and a cancelled Choose Part leave the loaded score untouched; the same file (equal `source.sha256`) gives `AlreadyLoaded`; a changed file with the same title replaces without a clash warning
- [ ] T011 [P] [US1] In `app/tests/ui/import.rs`, `app/tests/ui/smoke.rs`, `app/tests/ui/walkthrough.rs` and `app/tests/ui/pseudo.rs`, remove the score-list selection steps and the name-clash banner check; add UI tests for the Replace Score? dialog (Cancel is the default; Replace swaps the page; no dialog when the loaded score has no takes; a running analysis is named; cancel and failure leave the page as it was)

### Implementation for User Story 1

- [ ] T012 [US1] In `app/src/present/import.rs`, replace `ImportOutcome::Duplicate` and `ImportState::Duplicate` with `AlreadyLoaded` and drop the `DuplicateScore` mapping
- [ ] T013 [US1] In `app/src/session.rs`, change `ImportReply` (remove `NameClash` and `Duplicate`; add `Staged(ScoreSummary)` and `AlreadyLoaded`), make `import_with` stage into a new engine when a score is loaded, compare the staged `source.sha256` with the loaded one, and add `commit_staged` (swap the `loaded` slot, shut the old engine down, clear the score and notation caches, `report_history`, `attach_queue`, `media_failures` and the polling source, increment `Session.generation`, notify) and `discard_staged` (data-model.md transitions)
- [ ] T014 [P] [US1] In `app/src/present/loss.rs`, make `loss_summary` read the loaded engine (zero loss when none) and add the Replace Score? heading and button texts beside the existing sentence
- [ ] T015 [P] [US1] In `app/src/ui/dialogs.rs`, add the *Replace Score?* dialog (Cancel default, destructive **Replace**) and update `shortcuts_window` so Ctrl+O reads "Open Score… (replaces the loaded score)"
- [ ] T016 [US1] In `app/src/ui/score_page.rs`, give the page's header the **Open Score…** button and the main menu button (formerly in the sidebar header), remove its dependence on a selected score id
- [ ] T017 [US1] In `app/src/ui/window.rs`, remove the `NavigationSplitView`, the sidebar and `ScoreList`; `refresh` shows the empty state or the score page for `session.loaded()`; `import_flow` handles `Staged` (ask first when `loss_summary` needs a dialog, then `commit_staged`, or `discard_staged` on Cancel), `AlreadyLoaded` (toast) and `Imported`; `open_take`, `choose_takes` and `add_takes_paths` use `session.loaded()`; update `menu_buttons`, names and `update_add_takes`
- [ ] T018 [US1] Delete `app/src/ui/score_list.rs` and its declaration in `app/src/ui/mod.rs`; remove every remaining reference, then run the suites from T008 to T011 and fix failures

**Checkpoint**: the app opens, replaces and refuses scores per FR-033; Phase 3 tests pass.

---

## Phase 4: User Story 2 - Add a take from a file (Priority: P1)

**Goal**: takes belong to the loaded score; replacing a score never lets an old attach or analysis report into the new one.

**Independent Test**: [quickstart.md](quickstart.md) section 2 step 6, and add audio and video takes to the loaded fixture score.

- [ ] T019 [P] [US2] In `app/tests/ui/takes.rs`, drop the score-selection steps; add a test that replacing the score while a take is attaching or analysing leaves no stale state, toast or failure in the new session
- [ ] T020 [US2] In `app/src/session.rs`, capture `Session.generation` in `add_takes`, `retry_media`, the attach-queue pump, `analyse_again` and the polling `refresh`, and drop a task's result, failure record and notification when the generation has changed
- [ ] T021 [US2] In `app/src/ui/score_page.rs` and `app/src/ui/window.rs`, make **Add Takes** and **Choose another file** act on the loaded score only, and disabled while the score is inconsistent or none is loaded (FR-007)

**Checkpoint**: US1 and US2 work together; the old take-list behaviour is unchanged.

---

## Phase 5: User Story 3 - Read the report on a take (Priority: P1)

**Goal**: the take page is one view: notation plus a collapsible side panel with three tiles and the selected note's details; the concert pitch comes first and is always visible (FR-016, FR-034, FR-035).

**Independent Test**: [quickstart.md](quickstart.md) section 3, steps 1 to 6 and 8.

### Tests for User Story 3

- [ ] T022 [P] [US3] Create `app/tests/present/glance.rs` (register it in `app/tests/present/main.rs`): one case per row of [contracts/glance-presentation.md](contracts/glance-presentation.md): the pitch conversion examples (0 → 440, −14 → 436, +20 → 445), no pitch without an offset, low-confidence gives the pitch and status only, the tempo and accuracy rows and their "not enough notes" thresholds, the left-out line, and a `Hidden` gate gives an empty `Glance`; thresholds are referenced by their constants
- [ ] T023 [P] [US3] Rewrite the take-page tests in `app/tests/ui/report.rs`, `app/tests/ui/widgets.rs`, `app/tests/ui/canvas.rs`, `app/tests/ui/keyboard.rs`, `app/tests/ui/adaptive.rs`, `app/tests/ui/pseudo.rs` and `app/tests/ui/walkthrough.rs`: no Notes view and no Summary page, Alt+1 to Alt+3 only on the score page, the panel sits on the start side beside the notation with the tiles above the details, F9 and the header toggle hide and show it, the header shows "A4 ≈ … Hz" while it is hidden and a one-line detail appears under the notation, at 360 px the panel starts hidden and opens over the notation, the announced note text is unchanged, About this analysis lists versions, the comparison and earlier reports

### Implementation for User Story 3

- [ ] T024 [US3] Create `app/src/present/glance.rs` (add to `app/src/present/mod.rs`): `Glance`, `PitchTile` (`PitchTile.hz`, `headline`, `note`, `n`), `TempoTile` (`TempoTile.word`, `TempoTile.n`), `AccuracyTile` (`AccuracyTile.figure`, `AccuracyTile.n`), `StatusLine` and `Glance.left_out` per [data-model.md](data-model.md), the `glance(report, visibility)` function and the constants `STEADY_DRIFT_PERCENT` and `MIN_NOTES_FOR_TILE` of the contract; all texts through `tr`/`ntr`
- [ ] T025 [P] [US3] Create `app/src/ui/glance_panel.rs` (declare in `app/src/ui/mod.rs`): the tile widgets (one large figure or word plus one phrase and the n in secondary text, concert pitch tile larger), the small print (status and reason, rating, reference line, review notice, left-out line), the **About this analysis** button, and the host for the note details; the pitch tile is not colour-dependent and the tiles are labelled for screen readers
- [ ] T026 [US3] In `app/src/ui/glance_panel.rs`, add the *About this analysis* `adw::Dialog` with the versions row, the comparison with the previous report and the "Previous reports" list, moved from the `Comparison` and `History` sections of `app/src/ui/take_page.rs` (research R6), and a one-sentence comparison label under the tiles
- [ ] T027 [US3] In `app/src/ui/take_page.rs`, remove the `ViewStack`, `ViewSwitcherBar`, the Summary page, `SummarySection`, `report_sections` and every `NotesTable` use; build `adw::BreakpointBin` (breakpoint `max-width: 720sp`) around an `adw::OverlaySplitView` with the panel on the start side, the notation, banners and occurrence switcher as content, a header `gtk::ToggleButton` bound to `show-sidebar`, a page-scoped F9 action, and the details line under the notation (research R2)
- [ ] T028 [US3] In `app/src/ui/take_page.rs`, feed the panel from `present::glance` on every refresh, show "A4 ≈ … Hz" as the header's `adw::WindowTitle` subtitle while the panel is hidden, keep `show_details` and the screen-reader announcement, make the canvas's "Enter" request show the panel (when hidden) and focus the details, and handle the low-confidence and not-analysable states per FR-018
- [ ] T029 [US3] Delete `app/src/ui/notes_table.rs` and its declaration in `app/src/ui/mod.rs`; in `app/src/ui/window.rs` make `show_view` (Alt+1 to Alt+3) act on the score page only, and add the F9 row to `shortcuts_window` in `app/src/ui/dialogs.rs`
- [ ] T030 [US3] Run the suites from T022 and T023 and `app/tests/marks.rs`, and fix failures

**Checkpoint**: a take report reads at a glance; US1, US2 and US3 work together.

---

## Phase 6: User Story 4 - See patterns across takes (Priority: P2)

**Goal**: the Overview works unchanged for the loaded score (FR-019).

**Independent Test**: with three analysed takes on the loaded score, the Overview shows groups with n and findings.

- [ ] T031 [P] [US4] In `app/tests/ui/overview.rs`, drop the score-selection steps and assert the Overview's content for the loaded score, including that a replaced score's takes never show
- [ ] T032 [US4] In `app/src/ui/score_page.rs`, make the Overview refresh use `session.engine()` of the loaded score only and clear when the score is replaced

---

## Phase 7: User Story 5 - Rate yourself before the report (Priority: P2)

**Goal**: ear training gates every new figure, and the setting belongs to the player.

**Independent Test**: [quickstart.md](quickstart.md) section 3 step 7.

- [ ] T033 [P] [US5] In `app/tests/ui/gate.rs`, assert that with ear training on neither the tiles nor the header's concert pitch show before the rating and both show after; assert the setting can be changed with no score loaded and survives a replacement
- [ ] T034 [US5] In `app/src/ui/take_page.rs` and `app/src/ui/glance_panel.rs`, pass the gate's `Visibility` to `present::glance` and show the rating prompt instead of the tiles and the header line while the take is hidden; reach Preferences from the empty-state menu in `app/src/ui/window.rs`

---

## Phase 8: Polish & cross-cutting

- [ ] T035 [P] Write `docs/adr/0027-take-page-is-one-view-with-a-side-panel.md` (decision of research R2 and R5; "Supersedes 0022")
- [ ] T036 [P] Write `docs/adr/0028-an-engine-lives-exactly-as-long-as-its-score.md` (research R1; "Refines 0008")
- [ ] T037 Set the status of `docs/adr/0022-notes-table-is-the-screen-reader-view-of-the-notation.md` to superseded by 0027
- [ ] T038 [P] Extend `app/tests/manual/hig-review.md` with the Orca check of announced note details and the HIG review of the side panel (SC-011, quickstart section 4)
- [ ] T039 [P] Regenerate `po/hindsight-app.pot` with `tools/update-pot.sh` and commit it with the changes
- [ ] T040 Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` in the devcontainer; confirm the `hindsight-core` public-API snapshot is unchanged
- [ ] T041 Walk through [quickstart.md](quickstart.md) sections 2 and 3 in the real app
- [ ] T042 Check whether the screenshots in `packaging/flatpak/screenshots/` still match the UI (the old window shows a score list) and replace them if not

---

## Dependencies & Execution Order

- **Phase 1** has no dependencies. **Phase 2** follows it and blocks everything below, except T022 and T024 (pure presentation, no session dependency), which may start at once.
- **US1 (Phase 3)** follows Phase 2 and owns `window.rs` and `session.rs` changes that the other stories build on, so it comes first.
- **US2** needs T013 (it edits the same session code). **US3** needs T017 (the page lives in the new window) except its pure parts T022 and T024. **US4** needs T017. **US5** needs T004, T005 and T028.
- **Polish** follows the stories it documents; T035 to T039 may start once US3 is done.

### Within a story

Tests first and failing, then presentation (`present/`), then session, then widgets, then window wiring.

### Parallel opportunities

- Phase 2: T006 and T007 (different files) after T003 to T005.
- US1: T008, T009, T010 and T011 (tests), then T014 and T015 alongside T012 and T013.
- US3: T022, T023 and T024 start early; T025 runs beside T024 once the types exist.
- Polish: T035, T036, T038 and T039.

```text
Example, US3 in parallel:
  T022  tests/present/glance.rs          T024  present/glance.rs
  T023  tests/ui/* take-page rewrite     T025  ui/glance_panel.rs (tiles)
```

## Implementation Strategy

1. **MVP = Phases 1 to 3 (US1)**: one loaded score and the replace flow; the rest of the app works as before.
2. Add **US2** (guard against stale tasks) and **US3** (the take page): both are P1 and together deliver the revision's visible value. Validate with the quickstart after each.
3. **US4** and **US5** are small follow-ups; **Polish** closes with the ADRs, the catalogue and the manual checks.
4. When delivered, run `/speckit-wrapup-finish` so the living spec absorbs the revision and the plan, research and task files are removed.

## Notes

- `[P]` tasks touch different files; tasks in `session.rs`, `window.rs` and `take_page.rs` are sequential.
- Commit after each phase checkpoint. No engine or CLI code changes in this feature; if one appears necessary, stop and revisit [research R1](research.md).

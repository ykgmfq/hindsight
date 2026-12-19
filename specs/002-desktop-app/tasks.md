---

description: "Task list for the 2026-12-19 details pane work of the desktop app: a stable pane, scales without text, a logarithmic onset scale and the scale ranges in Preferences"
---

# Tasks: Desktop app, a stable note details pane, scales without text, a logarithmic onset scale and selectable scale ranges

**Input**: [spec.md](spec.md), [plan.md](plan.md) (item 8), [research.md](research.md) (R19 to R21), [data-model.md](data-model.md), [contracts/detail-symbols.md](contracts/detail-symbols.md), [contracts/onset-presentation.md](contracts/onset-presentation.md), [quickstart.md](quickstart.md) (sections 3c and 3d)

**Prerequisites**: items 1 to 7 of the plan (one loaded score, the take page with its side panel, the onset fractions, the full-screen score, the symbols and the first scale) are built and in the code. This list covers only what is new (plan item 8) and the checks that were still open on the earlier list. No engine or CLI change.

**Tests**: included. The plan names the new and changed tests, and the existing details tests assert the text beside the scales that this work removes.

**Organization**: one story is touched, US3 (read the report on a take: the selected note's details). All paths are relative to the repository root; `app/` stands for `crates/hindsight-app/`. Build and test only in the devcontainer or Flatpak (`CLAUDE.md`).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US3 read the report on a take

## Phase 1: Setup

- [X] T001 Record the baseline in the devcontainer: run `cargo test --workspace` and `cargo test -p hindsight-app --test ui` as in [quickstart.md](quickstart.md) section 1, and note any failure that exists before the change. Result: `cargo test --workspace` does not build in the container ("can't find crate for `hindsight_core`" in hindsight-io and hindsight-cli test targets), with or without this work; every package passes when run with `-p`

---

## Phase 2: Foundational (blocks the story)

**Purpose**: the range types and the two session settings, which the presentation, the widgets, Preferences and the tests all use. Behaviour stays the same until Phase 3.

- [X] T002 In `app/src/present/symbols.rs`, add the range types of [data-model.md](data-model.md) (`CentsRange` with `Narrow`, `Normal`, `Wide` at spans 25, 50 and 100 cents and `OnsetRange` with `Narrow` and `Normal` at outermost 1/8 and 1/4 note, each with a `Default` of `Normal`, and the named constants that hold the spans, the cents ticks per side (5) and the onset tick counts (3 and 4)) and the `steps: u8` field of `Scale` (`Scale.steps`). Keep the existing behaviour for now (the normal range with the old tick table) so the crate still builds; Phase 3 changes the positions
- [X] T003 In `app/src/session.rs`, add the `cents_range` and `onset_range` settings (`Session.cents_range`, `Session.onset_range`, both `Cell`s defaulting to `Normal`) with getters and setters that call `notify()` when the value changes, like `show_milliseconds`; they belong to the player and no engine knows them (data-model.md, session state)

**Checkpoint**: `cargo build -p hindsight-app` passes and the existing suites still pass.

---

## Phase 3: User Story 3 - Read the report on a take (Priority: P1), the details pane

**Goal**: clicking quickly through the notes moves nothing in the details (the panel and the one-line version keep their size and every widget its place); no text stands beside a scale and the exact amount is the tooltip and the announced text; the onset scale is logarithmic (one equal step per doubling); the cents and the onset scale each have a range option in Preferences; and in a narrow window the label and the status word break before a scale is shortened (FR-034, FR-038, plan item 8).

**Independent Test**: [quickstart.md](quickstart.md) sections 3c and 3d.

### Tests for the details pane (write first; they fail before the implementation)

- [X] T004 [P] [US3] In `app/tests/present/symbols.rs`, update the cases to [contracts/detail-symbols.md](contracts/detail-symbols.md): `cents_cell(value, range)` and `onset_cell(beats, range, milliseconds)` take the ranges; for each of the three cents ranges check `Scale.position` at the whole-cent value over the span (`Scale.steps` 5, ticks 0.2 to 1), 0 for ±0.4, ±0.5 rounding away from zero, ±span at ±1 without `Scale.beyond` and ±(span+1) at ±1 with it; for the onset ranges check the logarithmic positions (normal: 1/32, 1/16, 1/8, 1/4 at ±0.25, ±0.5, ±0.75, ±1; narrow: 1/32, 1/16, 1/8 at ±1/3, ±2/3, ±1 and 1/4 and over at ±1 with `Scale.beyond`), "on the beat" at 0 and over 1/4 at ±1 with `Scale.beyond`, and `Scale::ticks(kind, steps)` for each; `Cell.text` is empty for every scale cell and the dash for a missing figure, and `Cell` has no note symbol or "over" mark; every `Cell.words` string, with and without milliseconds ("1/16 note early, 20 ms", "on the beat, 10 ms"); and the status cells unchanged. Remove the cases for the cents text and the note symbol
- [X] T005 [P] [US3] In `app/tests/ui/report.rs`, add the stability and resize checks of [contracts/detail-symbols.md](contracts/detail-symbols.md) (Tests): click through notes with one, two and three playings, with a missing string and with a missed note, and with nothing selected, and assert after each step that the details host, every slot, the one-line version (panel hidden) and the status cell keep their allocated size and position, and that blank slots are not announced and take no focus; assert no label beside a gauge, the tooltip and accessible description of each cell, and that with the milliseconds preference on the onset words gain the milliseconds and nothing visible changes size; resize the window from wide to 360 px with a note selected and assert that each gauge's allocated width equals its drawn length at every step, that the label and the status word move to the next line before it does, and that the break comes at the same width for a note with one playing and one with three. Update the existing details checks that assert the cents text, the note symbol or the byline
- [X] T006 [P] [US3] Create `app/tests/ui/preferences.rs` (declare it in `app/tests/ui/main.rs`): the dialog has the two range rows with their options (cents narrow, normal, wide; onset narrow and normal, no wide), both default to normal, choosing an option sets `Session.cents_range` or `Session.onset_range`, and a shown take's scales redraw at once with the new tick spacing while the gauge's drawn length and the panel's size do not change
- [X] T007 [P] [US3] In `app/tests/ui/gate.rs`, check that with ear training on and a take unrated the details host holds no slot, no figure and no tooltip, and that after the rating the slots carry no value a row does not carry (blank slots have no scale, symbol, text or words), so the gate still covers every figure (FR-023)

### Implementation for the details pane

- [X] T008 [US3] In `app/src/present/symbols.rs`, per [contracts/detail-symbols.md](contracts/detail-symbols.md) and [data-model.md](data-model.md) (`CentsRange`, `OnsetRange`, `Scale.steps`, `Scale.position`, `Scale.beyond`, `Cell.scale`, `Cell.text`, `Cell.words`): remove `NoteValue` from `Cell` (`Cell.note` and `Cell.over` go; `NoteValue` stays in `app/src/present/onset.rs` for the marker's step); make `cents_cell(cents, range)` use the range's span and empty `Cell.text` (a missing figure keeps the dash); make `onset_cell(beats, range, milliseconds)` place the marker at `(grid index + 1) / steps`, 0 for "on the beat", ±1 with `Scale.beyond` past the range's outermost value, with empty `Cell.text`, and append ", {ms}" (`format::ms_text`) to `Cell.words` when `milliseconds` is `Some`; and make `Scale::ticks(kind, steps)` give the evenly spaced positions. The marker still follows the shown (rounded) figure, never the raw one
- [X] T009 [US3] In `app/src/ui/scale_gauge.rs`, per the contract's widget section and [research.md](research.md) R19 and R20: draw `Scale.steps` ticks on each side (any range), keep the drawn length the same for every range, and make the width a minimum that the gauge never gives up (`set_size_request` for `Regular` and `Small`, no `hexpand`, `halign` start, no clipping), so a narrow layout moves other things and never shortens a scale
- [X] T010 [US3] In `app/src/ui/symbol_icon.rs`, remove the note symbols, the stem constants and the Bravura note outlines from the painted `Shape`s (keep the check mark and the two rings), and change `figure_cell(&Cell, GaugeSize) -> gtk::Widget` to build the gauge alone for a scale cell and the status symbol with its word for a status cell, with the tooltip and accessible description still `Cell.words` and the cell `focusable`; add a blank variant of the same size (opacity 0, not hidden, `accessible hidden`, not focusable, no tooltip) for an unused slot. Drop the hindsight-notation glyph imports it no longer needs
- [X] T011 [US3] In `app/src/ui/take_page.rs`, in `DetailRow`, `note_detail_rows`, `details_text` and the helpers around them (`DetailRow.label`, `DetailRow.cell`): remove `DetailRow.byline`, `with_byline` and `onset_byline`'s use in the details (the milliseconds now reach `onset_cell`); pass the session's `cents_range`, `onset_range` and `show_milliseconds` into `note_detail_rows`; add `PLAYING_SLOTS_MAX` (named constant, 3) and `pub fn playing_slots(report: &TakeReport) -> usize` (the most playings, played plus missed, any one note has, at least 1, per [contracts/detail-symbols.md](contracts/detail-symbols.md)); `details_text` still reads only labels and words
- [X] T012 [US3] In `app/src/ui/glance_panel.rs`, replace the details host's content-swapping with a slot stack of [data-model.md](data-model.md) (`SlotStack`): `GlancePanel::details_host` gets a `SlotStack` built once per take for `min(playing_slots, PLAYING_SLOTS_MAX)` slots (each `[heading, cents, onset, status]` rows of fixed size), scrolling inside a fixed height past the cap; draw the placeholder over the blank slots (an overlay) instead of showing it in their place, and change its text to "Select a note to see how it was played" (the old `set_placeholder_visible` swap goes, so its height never changes); each row is a wrapping layout (a `gtk::FlowBox` with the label and the cell as children) so a narrow panel puts the label above the cell and the gauge keeps its full length (research R19, Resizing)
- [X] T013 [US3] In `app/src/ui/take_page.rs`, wire the slot stack: build it once per report shown (from `playing_slots`) and have `show_details` only fill the values of the selected note into the slots and blank the rest (replace the rebuild of rows with `figure_row` in `show_details`); build the one-line version under the notation (`update_chrome`, `fill_details_line`) from the same slot count with a `gtk::SizeGroup` over the three status words, each item a wrapping unit whose label moves above its scale before the scale is shortened, and reserve its height for the slot count so the wrap is the same for every note; the unreviewed, ear-training and announcement behaviour is unchanged
- [X] T014 [US3] In `app/src/ui/take_page.rs`, make a change of `Session.cents_range`, `Session.onset_range` or `Session.show_milliseconds` redraw the shown scales and refill the slots without rebuilding the host (the `RenderKey` comment and its `milliseconds` field cover the byline only; extend the key with the two ranges and drop the byline wording), and keep the notation's marks and tiers unchanged
- [X] T015 [US3] In `app/src/ui/preferences.rs`, add two `adw::ComboRow`s ("Cents scale range" with Narrow, Normal and Wide; "Onset scale range" with Narrow and Normal) beside the existing switches, bound to `Session.cents_range` and `Session.onset_range` (setters from T003), under stable `names::` entries for the tests; update the subtitle of the milliseconds switch to say that it adds the milliseconds to each onset's tooltip and to the Overview; all text through `tr`
- [X] T016 [US3] Run `app/tests/present`, `app/tests/marks.rs`, `app/tests/gate.rs` and the `ui` target (T004 to T007) and fix failures; the marks' tiers and the Overview must not change, since they use the unrounded values and `onset::byline`

**Checkpoint**: the details keep their size and every widget its place while clicking through notes, no text stands beside a scale, the onset ticks are evenly spaced, both ranges can be set in Preferences, and the label breaks before a scale in a narrow window; quickstart sections 3c and 3d pass in the real app.

---

## Phase 4: Polish & cross-cutting

- [X] T017 [P] Regenerate `po/hindsight-app.pot` with `tools/update-pot.sh` (the strings of the note symbols, the byline and the old placeholder go; the two range rows, their options and the new placeholder come) and confirm `git diff --exit-code po/hindsight-app.pot` afterwards
- [X] T018 [P] Extend `app/tests/manual/hig-review.md` with the checks the headless compositor cannot show: the pane does not move while clicking quickly through notes at a real frame rate (panel and one-line version), the label breaking before the scale while resizing by hand, the narrow, normal and wide cents ranges and the narrow and normal onset ranges readable at a large text scale and in dark and high-contrast styles, the tooltip on keyboard focus, and Orca reading the words and not the scales
- [X] T019 Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` in the devcontainer (workspace-wide `cargo test` hits the build error noted at T001, so the tests ran per package with `-p`); this also closes the earlier format, lint and test runs that the previous list still had open
- [ ] T020 Walk through [quickstart.md](quickstart.md) sections 2, 3, 3a, 3b, 3c and 3d in the real app, including the full-screen run on GNOME and a run on a machine without the Bravura font installed (the status symbols are drawn, so nothing should change); this closes the walkthroughs that were still open on the previous list
- [ ] T021 Confirm in the sandbox check of [006-delivery](../006-delivery/spec.md) (the Flatpak manifest under `packaging/flatpak/`) that the full-screen idle hold works without a new permission; if it does not, add the smallest permission and say so in that spec (open on the previous list)
- [X] T022 Check whether the screenshots in `packaging/flatpak/screenshots/` still match the UI (a score list, the old details with symbols and figures) and replace them if not (open on the previous list)

---

## Dependencies & Execution Order

- **Phase 2** follows Phase 1. T003 needs T002.
- **Phase 3 tests** (T004 to T007) need Phase 2 and may all start at once (different files); they fail until the implementation exists.
- **T008** (presentation) comes first and needs T004. **T009** and **T010** (widgets, different files) need T008 and may run together. **T011** needs T008; **T012** needs T009, T010 and T011; **T013** needs T012; **T014** needs T013; **T015** needs T003 and may run beside T009 to T014 (it only touches `preferences.rs`); **T016** needs T008 to T015.
- **Polish**: T017 and T018 need T016 and may run together; T019 needs T016 to T018; T020 needs T019; T021 and T022 are independent of the code work and may run any time after T016.

### Within the story

Tests first and failing, then presentation (`present/`), then the widgets, then the page wiring (`take_page.rs`, `glance_panel.rs`), then Preferences.

### Parallel opportunities

- Phase 3 tests: T004, T005, T006 and T007 together.
- Widgets: T009 and T010 together after T008.
- Polish: T017 and T018 together; T021 and T022 beside the rest.

```text
Example, the tests in parallel:
  T004  tests/present/symbols.rs        T006  tests/ui/preferences.rs
  T005  tests/ui/report.rs              T007  tests/ui/gate.rs
```

## Implementation Strategy

1. **Phases 1 and 2** first: the baseline, the range types and the session settings change no behaviour.
2. **Phase 3** is one increment: write the four test tasks, then the presentation (T008), the two widgets, the details host and its wiring, and Preferences. Check the quickstart sections 3c and 3d after T016.
3. **Phase 4** closes out: the strings, the manual checklist, the full test run and the walkthroughs, then `/speckit-wrapup-finish` so the living spec absorbs the revision and the plan, research and task files are removed.

## Notes

- `[P]` tasks touch different files; tasks in `take_page.rs` and `glance_panel.rs` (T011 to T014) are sequential.
- Commit after each phase checkpoint. No engine or CLI code changes in this feature; if one appears necessary, stop and revisit [research R1](research.md).
- The Overview keeps its millisecond byline and its written fractions; only the details change the way the milliseconds are shown.
- Constrained fields: the range spans, tick counts and positions are cited to `data-model.md` (`CentsRange`, `OnsetRange`, `Scale.steps`, `Scale.position`, `Scale.beyond`) in T002, T004, T008 and T009; the slot count and cap to `SlotStack` in T011 and T012; the two settings to `Session.cents_range` and `Session.onset_range` in T003 and T015.

---

description: "Task list for Headless Backend, API 1.1.0 (written notation and report itemisation)"
---

# Tasks: Headless Backend (API 1.1.0: written notation and report itemisation)

**Input**: Design documents from `specs/001-headless-backend/`

**Prerequisites**: [plan.md](./plan.md), [spec.md](./spec.md), [research.md](./research.md), [data-model.md](./data-model.md), [contracts/](./contracts/), [quickstart.md](./quickstart.md)

**Scope**: only the delta from API 1.0.0 to 1.1.0 (FR-027, FR-028, US1.7, US4.7 and `hindsight score --notation`).
Everything else in the spec is delivered (#1) and is not touched.
US2 and US3 have no new requirement, so they have no phase here.
Their tests (`analysis_determinism`, `silence_rule`) must keep passing and are re-run in Polish.

**Tests**: Included. The plan names the test files, and the contract (already at 1.1.0) makes `api_snapshot` and the contract tests fail until the code catches up, which is the red step.
Constitution: fixtures with known ground truth, expectations written by hand rather than produced by the code under test.

**Organization**: grouped by user story. US1 (notation) and US4 (report itemisation) touch different files and can be built in parallel after Phase 2.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1, US4 or US5
- Field constraints are in [data-model.md](./data-model.md) and cited as `data-model.md` `Entity.field`. They are not repeated here.
- Python tooling (fixture generator) runs through `uv`.

## Path Conventions

Rust workspace, paths from the repository root: `crates/hindsight-core/{src,tests}`, `crates/hindsight-cli/{src,tests}`.
Fixtures: `crates/hindsight-core/tests/fixtures/scores/`.

---

## Phase 1: Setup

**Purpose**: establish the red baseline and the version.

- [X] T001 Run `cargo test --workspace` and confirm the only failures are the expected ones (`api_snapshot`, and contract tests that compare against the 1.1.0 schema). If anything else fails, stop and report. No file changes.
- [X] T002 Set `API_VERSION` to `"1.1.0"` in `crates/hindsight-core/src/lib.rs`, and update any other literal `1.0.0` API-version reference in `crates/` (search with `grep -rn '1\.0\.0' crates`). Leave `analysis_version` and the reference version unchanged (research R11).

---

## Phase 2: Foundational (blocking prerequisites)

**Purpose**: shared plumbing both stories use.

**CRITICAL**: no story work starts before this phase is done.

- [X] T003 [P] In `crates/hindsight-core/tests/support/` (and `schema_support.rs` if it pins a def list), make sure `assert_serialises_valid` / `assert_valid` can validate any `$defs` name of the 1.1.0 schema, including `Notation`, `ScoreWithNotation`, `TimeSignature` (now its own def, research R2) and `TakeReport` with the new fields. Extend only if a new def name is not already reachable.
- [X] T004 [P] In `crates/hindsight-core/src/score/model.rs`, make `Barline`, `TimeSignature`, `Fingering` and the exact-time `Rational` type reachable from the new `score::notation` module (visibility, `Clone`, `PartialEq`, `Serialize` derives as needed) without changing their JSON form. Notation reuses them so structure and notation agree by construction (research R2).

**Checkpoint**: foundation ready. US1 and US4 can now proceed in parallel.

---

## Phase 3: User Story 1 - Written notation of an imported score (Priority: P1) MVP

**Goal**: `Engine::notation(&ScoreId)` returns the cello part as written, built in the same parse as the structure. Every `ScoreNote` is linked by exactly one non-continuation head, and `hindsight score --notation` prints it.

**Independent Test**: import `scale_g_major.musicxml` and `notation_elements.musicxml`, call `notation`, and check the element list against hand-written expectations and the linking invariant. Then run `hindsight score PATH --notation` (quickstart sections 2 and 3).

### Tests for User Story 1 (write first, they must fail)

- [X] T005 [P] [US1] Add the `notation_elements.musicxml` generator to `crates/hindsight-core/tests/fixtures/scores/gen_scores.py`, run it with `uv run python gen_scores.py` from that directory to create `crates/hindsight-core/tests/fixtures/scores/notation_elements.musicxml`, and describe the file in `crates/hindsight-core/tests/fixtures/scores/README.md`. It must contain one of each: beams (several levels and a hook), stems, dots, a tuplet, a printed accidental next to an unprinted one, a whole-measure rest, a clef change inside a measure, a key change, a time change, and slurs, dynamics and text directions that must be ignored (research R10).
- [X] T006 [US1] Create `crates/hindsight-core/tests/score_notation.rs` with element-coverage tests: expected `Notation` for `notation_elements.musicxml` written out by hand (clef, key and time at index 0 and on change, mid-measure attributes, rest, whole-measure rest, chord, note types, dots, stems, beams, tuplets, grace, printed accidentals only). Cite `data-model.md` `NotationMeasure.attributes`, `NotationMeasure.mid_attributes`, `NotationElement.whole_measure`, `NotationElement.heads`, `NotationElement.offset`, `NoteHead.accidental`, `Clef.sign`, `Clef.line`, `Clef.octave_change`, `Beam.level`, `Beam.kind` in test names or comments so each constraint has a test.
- [X] T007 [US1] In `crates/hindsight-core/tests/score_notation.rs`, add the linking-invariant test over every fixture in `fixtures/scores` that imports: each `score(id).notes[].id` has exactly one head with `continuation = false`, every other head with that id is `continuation = true` in a later element, and no head's `note_id` is outside `notes` (`data-model.md` `NoteHead.note_id`, `NoteHead.continuation`). Add tie and chord cases on `special_notes` and `double_stops`, and the written-vs-transposed pitch check on `special_notes` (`data-model.md` `WrittenPitch.step`, `WrittenPitch.alter`, `WrittenPitch.octave`; research R6).
- [X] T008 [US1] In `crates/hindsight-core/tests/score_notation.rs`, add: `measures` equals `Score.measures` in length, order, `index` and `number` (`data-model.md` `Notation.measures`); barlines, repeats and volta numbers equal the structure's on `repeats_endings` (`data-model.md` `NotationMeasure.barline_left`, `NotationMeasure.barline_right`); notation exists for the inconsistent `bad_measure` score; identical bytes give equal notation; `string` and `fingering` on heads equal the linked note's markings on `etude_marked` (`data-model.md` `NoteHead.string`, `NoteHead.fingering`); unknown id gives `NotFound`.
- [X] T009 [P] [US1] In `crates/hindsight-core/tests/api_snapshot.rs`, add the `notation(&self, id: &ScoreId) -> Notation` row so the snapshot matches the method table of `contracts/engine-api.md`, and confirm the public-surface scan still finds no streaming input, callback or observer (Principle I).
- [X] T010 [P] [US1] In `crates/hindsight-core/tests/contract_types.rs`, validate `Notation` for several fixtures and `ScoreWithNotation` against `contracts/hindsight-types.schema.json`.
- [X] T011 [P] [US1] In `crates/hindsight-core/tests/perf.rs`, add an `#[ignore]` release test: generate a 3,000-note score by repeating measures in the test, import it (still under 5 s, SC-002), and assert `Engine::notation` returns in under 10 ms.
- [X] T012 [P] [US1] In `crates/hindsight-cli/tests/cli_run.rs`, add: `score PATH --notation` prints `{score, notation}` with `score` equal to the bare `score PATH` output, which stays unchanged; `bad_measure --notation` still prints notation; both validate against `$defs/ScoreWithNotation` and `$defs/Score`.

### Implementation for User Story 1

- [X] T013 [US1] Create `crates/hindsight-core/src/score/notation.rs` with the serde types of `contracts/hindsight-types.schema.json` `$defs`: `Notation`, `NotationMeasure`, `Attributes`, `Clef`, `KeySignature`, `MidAttributes`, `NotationElement` (flat `kind` rest/chord plus `whole_measure`, research R2), `NoteHead`, `WrittenPitch`, `Tuplet`, `Beam`, `Grace`. Field names and optionality exactly as the schema. Derive `Clone`, `Debug`, `PartialEq`, `Serialize`. Cite `data-model.md` `NotationElement.kind`, `NotationElement.heads` and `NoteHead.written` on the types. Register `pub mod notation;` in `crates/hindsight-core/src/score/mod.rs` and re-export the types from `crates/hindsight-core/src/lib.rs` as `score::model` is.
- [X] T014 [US1] In `crates/hindsight-core/src/score/musicxml.rs`, extend `PartParser` to build attributes: clef, key and time at the measure start and as mid-measure changes with offsets, into `NotationMeasure.attributes` and `mid_attributes`. Index 0 always has attributes (`data-model.md` `NotationMeasure.attributes`). Add `notation: Vec<NotationMeasure>` to `Parsed`.
- [X] T015 [US1] In `crates/hindsight-core/src/score/musicxml.rs`, build `NotationElement` values in the pass that builds notes: rests (including whole-measure), chords as one element with several heads in document order, note type, dots, stem, beams, tuplets, grace (duration 0, offset of the note it precedes), and written accidentals only when printed. Skip slurs, dynamics, articulations, ornaments, lyrics, directions and text without error. Skip cue and unpitched notes, which also stay out of `notes` (research R4). Cite `data-model.md` `NotationElement.duration`, `NotationElement.stem`, `NotationElement.beams`, `NotationElement.tuplet`, `NotationElement.grace`.
- [X] T016 [US1] In `crates/hindsight-core/src/score/musicxml.rs`, link heads to notes: when a `ScoreNote` is created, record its id on the head. For `<tie type="stop">`, use the existing open-tie table to set the head's `note_id` to the note it continues with `continuation = true`; a head with both `tie_start` and `tie_stop` is a continuation too. Copy the marked `string` and `fingering` onto the head (research R5; `data-model.md` `NoteHead.note_id`, `NoteHead.continuation`, `NoteHead.tie_start`, `NoteHead.tie_stop`, `NoteHead.string`, `NoteHead.fingering`).
- [X] T017 [US1] In `crates/hindsight-core/src/score/musicxml.rs`, copy each measure's left and right `Barline` (repeats, voltas, styles) onto its `NotationMeasure` from the same value the `Measure` gets (`data-model.md` `NotationMeasure.barline_left`, `NotationMeasure.barline_right`), and sort elements by offset, then voice in order of first appearance, then document order (`data-model.md` `NotationElement.offset`; research R3).
- [X] T018 [US1] In `crates/hindsight-core/src/score/mod.rs`, carry the parsed measures into `Imported` and assemble the `Notation` (`api_version`, `score_id`, `part_id`, `measures`; `data-model.md` `Notation.measures`) at import, for consistent and inconsistent scores alike. In `crates/hindsight-core/src/store.rs`, keep it as one more field of the score record. `set_review_status` must not touch it.
- [X] T019 [US1] In `crates/hindsight-core/src/lib.rs`, add `Engine::notation(&self, id: &ScoreId) -> Result<Notation>` (non-blocking, `NotFound` for an unknown id, returns a clone of the stored value, no file access). In `crates/hindsight-core/src/types.rs`, add `ScoreWithNotation { score, notation }` for the CLI. Add rustdoc that agrees with `contracts/engine-api.md` (the snapshot test compares them).
- [X] T020 [US1] In `crates/hindsight-cli/src/main.rs`, add `--notation` to `hindsight score`: without it print the bare `Score` as before, with it print `ScoreWithNotation` (research R9). Update the usage line of `score` in `README.md` and add one example next to the existing `score` line.

**Checkpoint**: US1 complete. T006 to T012 pass, and quickstart sections 2 and 3 run clean.

---

## Phase 4: User Story 4 - Report itemisation (Priority: P2)

**Goal**: a take report lists missed notes, extra notes and jumps, and every `ReportNote` carries `attempt`, all derived from the stored analysis at report time. No analysis result, digest or `analysis_version` changes.

**Independent Test**: build the report for the `scale_g_major_restart` take and check the lists, counts and attempts (quickstart section 4).

### Tests for User Story 4 (write first, they must fail)

- [X] T021 [P] [US4] In `crates/hindsight-core/tests/report_take.rs`, add itemisation tests on `scale_g_major_restart`: `missed.len() == counts.missed` and `extra.len() == counts.extra`; a `restart` jump with `from_measure_number` and `to_measure_number`; `attempt` 2 for the notes replayed after the restart; every extra has a time, a sharps-only pitch name and `after_note_id` (null only before the first match). Cite `data-model.md` `ReportMissed.note_id`, `ReportExtra.pitch`, `ReportExtra.after_note_id`, `ReportJump.from_note_id`, `ReportJump.to_note_id`, `ReportNote.attempt`.
- [X] T022 [P] [US4] In `crates/hindsight-core/src/report/take.rs` unit tests (`mod tests`, next to the existing `an_analysed_take_report` and `building_twice_gives_the_same_figures_and_new_ids`), add pure-function cases written first: attempt numbering with two restarts (1, 2, 3 for the same event), extra pitch naming after removing a +140 cent and a -35 cent tuning offset, `after_note_id` with the latest earlier match and with none, and `missed` taking the first note of a chord event. Extend `building_twice...` to compare the three lists. Also assert the lists and `attempt` are empty for the `low_confidence` and `not_analysable` tests there.
- [X] T023 [P] [US4] In `crates/hindsight-core/tests/contract_types.rs`, validate a take report with non-empty `missed`, `extra`, `jumps` and `attempt` values against `$defs/TakeReport`, and confirm an old-shape report without them no longer validates.
- [X] T024 [P] [US4] In `crates/hindsight-cli/tests/cli_run.rs`, add: `run` output on the restart take has `jumps`, `missed` and `extra` in `takes[0].report`, and the whole `RunOutput` validates against `$defs/RunOutput`.

### Implementation for User Story 4

- [X] T025 [US4] In `crates/hindsight-core/src/types.rs`, add `ReportMissed`, `ReportExtra` and `ReportJump`, add `attempt` to `ReportNote`, and add `missed`, `extra` and `jumps` to `TakeReport`, with serde names and optionality as the schema's `$defs`. Cite `data-model.md` `ReportMissed.note_id`, `ReportMissed.beat`, `ReportMissed.pass`, `ReportExtra.onset_seconds`, `ReportExtra.pitch`, `ReportExtra.after_note_id`, `ReportJump.kind`, `ReportJump.at_seconds`, `ReportJump.from_measure_number`, `ReportJump.to_measure_number`, `ReportNote.attempt`. Re-export from `lib.rs`. Fix all existing struct literals that now fail to compile (compiler-led).
- [X] T026 [US4] In `crates/hindsight-core/src/report/take.rs`, compute `attempt` in `report_notes`: matches taken in onset order, 1 plus the number of earlier matches with the same `event_index` (`data-model.md` `ReportNote.attempt`; research R7).
- [X] T027 [US4] In `crates/hindsight-core/src/report/take.rs`, add `report_missed`: one entry per `missed_event_indices` entry, `note_id` the first of the event's note ids, measure, beat, section and pass from the event as `report_notes` does (`data-model.md` `ReportMissed.note_id`, `ReportMissed.measure_number`, `ReportMissed.section_id`).
- [X] T028 [US4] In `crates/hindsight-core/src/report/take.rs`, add `report_extra`: nearest semitone to `measured_cents - tuning_offset_cents`, spelled with sharps; `after_note_id` the matched note with the latest onset before the extra note, else `None` (`data-model.md` `ReportExtra.pitch`, `ReportExtra.after_note_id`).
- [X] T029 [US4] In `crates/hindsight-core/src/report/take.rs`, add `report_jumps` from `AlignmentInfo.jumps` and the unfolded events, in analysis order: `from_note_id` and `to_note_id` the first note ids of `from_event` and `to_event`, measure numbers from those events (`data-model.md` `ReportJump.from_note_id`, `ReportJump.to_note_id`, `ReportJump.from_measure_number`, `ReportJump.to_measure_number`).
- [X] T030 [US4] In `build` in `crates/hindsight-core/src/report/take.rs`, fill the three lists for analysed takes, and empty vectors in the `low_confidence` and `not_analysable` branches, as `notes` already is (research R8). Do not change `AnalysisResult`, its digest or `analysis_version`.
- [X] T031 [US4] Update `crates/hindsight-core/examples/score_to_report.rs` only if it fails to compile or fails the quickstart run after T025, and update the take-report description in `README.md` if it lists report contents.

**Checkpoint**: US4 complete. T021 to T024 pass, and `analysis_determinism` is unchanged.

---

## Phase 5: User Story 5 - Ear-training gate covers the new lists (Priority: P3)

**Goal**: with ear training on and no rating, none of the new lists is reachable. After the rating, they are present.

**Independent Test**: `cargo test -p hindsight-core --test ear_training_engine`.

- [X] T032 [US5] In `crates/hindsight-core/tests/ear_training_engine.rs`, extend the existing flow: before a rating, `take_report` fails with `rating_required` and its error detail carries none of `missed`, `extra`, `jumps`; after a valid rating, the report has the lists and counts equal; the rating is locked after (FR-018, FR-028). No source change is expected, because the lists are `TakeReport` fields (research R8). If the test fails, fix the gate in `crates/hindsight-core/src/lib.rs`.
- [X] T033 [P] [US5] In `crates/hindsight-core/tests/ear_training_engine.rs`, add the aggregate case: with ear training on, an unrated take stays out of the aggregate and is counted, and the aggregate report has no itemised lists (`aggregate` types are unchanged).

**Checkpoint**: US5 gate verified.

---

## Phase 6: Polish and cross-cutting

- [X] T034 Run `cargo fmt --all --check` and `cargo clippy --workspace -- -D warnings`, then fix findings in the files this feature touched.
- [X] T035 Run `cargo test --workspace` and confirm green, including `api_snapshot` and all contract tests.
- [X] T036 [P] Run `cargo test -p hindsight-core --test analysis_determinism --test silence_rule` and confirm results and digests are unchanged (SC-006, SC-007).
- [X] T037 [P] Run `cargo test -p hindsight-core --release -- --ignored perf` and confirm notation under 10 ms on 3,000 notes and import under 5 s (SC-002).
- [X] T038 Walk through `specs/001-headless-backend/quickstart.md` sections 2 to 4 with the release CLI and fix any command or expectation that no longer matches (for example `jq` paths).
- [X] T039 Run the `docs-curator` agent over the changed rustdoc, `README.md` and fixture README, as the last step of the change.

---

## Dependencies and execution order

### Phase dependencies

- **Phase 1** first. T001 before T002.
- **Phase 2** after Phase 1. T003 and T004 are independent.
- **US1 (Phase 3)** and **US4 (Phase 4)** both depend only on Phase 2 and touch different files except `lib.rs` and `types.rs` (T019 and T025, so do those two in sequence if worked in parallel).
- **US5 (Phase 5)** depends on US4 (T030), since it checks the new lists.
- **Polish** after all stories.

### Within US1

- Tests T005 to T012 before implementation. T005 before T006 to T008. T006 to T008 share one file, so they are sequential.
- T013 before T014 to T017. T014 to T017 share `musicxml.rs`, so they are sequential (T014, T015, T016, T017).
- T018 after T017. T019 after T018. T020 after T019.

### Within US4

- Tests T021 to T024 before implementation.
- T025 before T026 to T030. T026 to T029 share `take.rs` (sequential), T030 after them.

### User story dependencies

- US1: none beyond Phase 2.
- US4: none beyond Phase 2, independent of US1.
- US5: US4.

## Parallel examples

```text
# After Phase 2, two developers:
Dev A: T005 -> T006 -> T007 -> T008, then T013 -> T014 -> ... -> T020   (US1)
Dev B: T021, T022, T023, T024 in parallel, then T025 -> T026 -> ... -> T030   (US4)

# Test tasks of US1 that touch different files:
T009 (api_snapshot.rs)  T010 (contract_types.rs)  T011 (perf.rs)  T012 (cli_run.rs)
```

## Implementation strategy

### MVP first (US1 only)

1. Phase 1 and Phase 2.
2. Phase 3 (US1). Stop and validate with quickstart sections 2 and 3.
3. This already gives the desktop app what it needs to draw the score.

### Incremental delivery

1. US1: notation and `--notation`.
2. US4: report itemisation. The desktop app can then show a take on the score.
3. US5: gate verification.
4. Polish and release checks.

The API is additive, so each step can be released as 1.1.0-compatible on its own, but the contract says 1.1.0 for both. Publish the version once both US1 and US4 are in.

## Notes

- `[P]` means different files and no dependency on an unfinished task.
- Expected notation in tests is written by hand, never produced by running the parser.
- Commit after each task or logical group. No co-authored-by lines (CLAUDE.md).

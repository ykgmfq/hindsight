# Tasks: Onset deviation in beats (amends 001-headless-backend)

**Input**: [spec.md](./spec.md) (FR-029), [plan.md](./plan.md), [research.md](./research.md), [data-model.md](./data-model.md), [quickstart.md](./quickstart.md)

**Tests**: included. The constitution requires tests with known ground truth for changes to analysis logic, and FR-029 changes what an analysis result holds.

**Build**: run every `cargo` command in the devcontainer or flatpak (project rule).
Paths are from the repository root.

**Organization**: the change has no user story of its own, so phases follow the stories it serves: [US3] the analysis result (User Story 3) and [US4] the reports (User Story 4).
The contract files are edited in the same change so the schema and API-snapshot tests keep checking them.

## Phase 1: Setup

- [X] T001 Confirm a green baseline before changing anything: `cargo test -p hindsight-core -p hindsight-io` and `cargo clippy --workspace --all-targets`; note any test already failing so it is not blamed on this change

## Phase 2: Foundational (blocks both stories)

**Purpose**: the new public fields, so everything compiles and serialises.

- [X] T002 Add `onset_deviation_beats: Option<f64>` to `Match` and to `ReportNote`, serialised with a new `beats` rounder (0.001) beside the existing `ms` rounder, in `crates/hindsight-core/src/types.rs`; field definition, sign and null rule are in `data-model.md` (`Match.onset_deviation_beats`, `ReportNote.onset_deviation_beats`)
- [X] T003 Add `rhythm_beats: Stat` to `GroupStat` in `crates/hindsight-core/src/types.rs`, reusing `Stat` unchanged (`data-model.md`, `GroupStat.rhythm_beats`)
- [X] T004 Fix the struct literals the new fields break, with `None` or an empty `Stat` as the neutral value: `Match` in `crates/hindsight-core/src/report/intonation.rs` (`build`) and `crates/hindsight-core/src/report/rhythm.rs` (test helper), `ReportNote` in `crates/hindsight-core/src/report/groups.rs` and `take.rs` (test helpers), the sample values in the `types.rs` unit tests, and `ReportNote` in `crates/hindsight-app/tests/support/reports.rs`

**Checkpoint**: `cargo build --workspace --all-targets` compiles; no behaviour has changed yet.

## Phase 3: [US3] The analysis result carries the beats figure

**Goal**: every fitted note in an analysis has `onset_deviation_beats`, agreeing with its milliseconds, and the digest and version cover it.

**Independent test**: analyse a fixture take; each match has beats where it has milliseconds, and `ms / 1000 = beats x local seconds per beat` within rounding.

- [X] T005 [US3] Write unit tests in `crates/hindsight-core/src/report/rhythm.rs`, failing first: (a) a fitted note's beats figure equals its residual seconds divided by the curve's slope at the note, early negative and late positive; (b) in a run that speeds up, the same millisecond residual gives a larger beats figure in the faster part than in the slower part; (c) groups under 3 notes and a group with no usable mean tempo give `None` for beats exactly where milliseconds are `None`; (d) where the quadratic's slope at a note is not above 1e-6 s per beat, the group's mean seconds per beat is used
- [X] T006 [US3] Compute the figure in `fit_group` in `crates/hindsight-core/src/report/rhythm.rs`: next to the line that sets `onset_deviation_ms`, set `onset_deviation_beats = residual_seconds / local_spb` with `local_spb` from the same guarded slope that `end_spb` uses (`research.md`, Local tempo); set it to `None` wherever `onset_deviation_ms` is set to `None` (unfitted groups, no usable tempo)
- [X] T007 [US3] Clear the figure wherever deviations are withheld: `withhold_deviations` in `crates/hindsight-core/src/report/intonation.rs` sets `onset_deviation_beats = None` with the milliseconds, and extend its unit test; confirm in `crates/hindsight-core/tests/analysis_confidence.rs` that a low-confidence take has no beats figure
- [X] T008 [P] [US3] Add a digest test in `crates/hindsight-core/src/analysis/digest.rs` showing that changing only a match's `onset_deviation_beats` changes the result digest, and that the same result still gives the same digest
- [X] T009 [US3] Bump `ANALYSIS_VERSION` from 1.1.0 to 1.2.0 in `crates/hindsight-core/src/analysis/pipeline.rs`, and update any test that names the old version (`crates/hindsight-core/src/report/aggregate.rs` tests use their own literals and stay)
- [X] T010 [P] [US3] Extend `crates/hindsight-core/tests/analysis_determinism.rs` so two analyses of one take with beats present still give identical digests, and extend `crates/hindsight-core/tests/analysis_accuracy.rs` so the beats figure of fixture notes with known timing error matches the ground truth divided by the known local tempo

**Checkpoint**: analyses carry beats; `cargo test -p hindsight-core --lib --test analysis_determinism --test analysis_accuracy --test analysis_confidence` passes.

## Phase 4: [US4] Reports carry the beats figures

**Goal**: take reports list the figure per note, and every group, in take and aggregate reports, has `rhythm_beats`.

**Independent test**: build a take report and an aggregate; per-note and group beats are present, with n equal to the milliseconds' n.

- [X] T011 [US4] Copy the figure into the report's per-note entry in `crates/hindsight-core/src/report/take.rs` (the `ReportNote` built from each match), and make the per-note list's low-confidence and not-analysable emptiness (FR-028) cover it, which holds by construction
- [X] T012 [US4] Write unit tests in `crates/hindsight-core/src/report/groups.rs`, failing first: `rhythm_beats` has the same n as `rhythm_ms`, its mean, median, sd and se are computed over the per-note beats values and not converted from the milliseconds, and a note with no beats figure adds to neither
- [X] T013 [US4] Accumulate the per-note beats values per group beside `rhythm` in `compute` in `crates/hindsight-core/src/report/groups.rs` and fill `GroupStat.rhythm_beats` with the existing `stat` helper (`data-model.md`, `GroupStat.rhythm_beats`); findings keep reading the milliseconds, so `findings.rs` does not change
- [X] T014 [P] [US4] Extend `crates/hindsight-core/tests/report_take.rs` and `crates/hindsight-core/tests/report_aggregate.rs`: each report note has beats where it has milliseconds; groups carry `rhythm_beats` with n equal to `rhythm_ms.n`; a low-confidence take's report has none; an aggregate's groups combine the takes' beats values
- [X] T015 [P] [US4] Extend `crates/hindsight-core/tests/ear_training.rs` so that, with ear training on and no rating, neither the report nor the aggregate exposes any beats figure, and that an analysis record still shows it (FR-018)
- [X] T016 [P] [US4] Extend `crates/hindsight-core/tests/report_rhythm.rs` so the take report for a steady take and for a sped-up take shows beats figures consistent with the drift scenarios already there (the figure is the drift-free residual, so drift does not inflate it)

**Checkpoint**: `cargo test -p hindsight-core` passes except the contract tests that wait for Phase 5.

## Phase 5: Contract, versions and golden

**Purpose**: the contract files and the pinned outcome follow the code.

- [X] T017 Add `onset_deviation_beats` (number or null, required) to the analysis match and the report note definitions, and `rhythm_beats` (`Stat`, required) to `GroupStat`, in `specs/001-headless-backend/contracts/hindsight-types.schema.json`, as listed in `data-model.md`, with a description that gives the unit (quarter notes), the sign and the local-tempo rule; bump the schema version in step with the API
- [X] T018 Set `API_VERSION` to 2.1.0 in `crates/hindsight-core/src/lib.rs` and the version line in `specs/001-headless-backend/contracts/engine-api.md`, and add a short note there that results gain the beats fields in 2.1.0 and that `analysis_version` is 1.2.0
- [X] T019 Run `cargo test -p hindsight-core --test contract_types --test api_snapshot` and fix drift between the schema, the types and `engine-api.md` until both pass; add a `contract_types` case that validates a report with and without beats figures against the schema
- [X] T020 Build `cargo build --release -p hindsight-cli`, re-record `crates/hindsight-io/tests/fixtures/golden/pre_split.json` with `uv run python tools/record_split_baseline.py`, and check that `git diff` of the golden contains only the new beats fields, the `analysis_version` and the result digests; if anything else changed, stop and find out why before keeping it
- [X] T021 Run `cargo test -p hindsight-io --test golden_split` and then `cargo test --workspace`; the app crate must still build and pass with the new fields present and unused

**Checkpoint**: everything green, as in `quickstart.md` sections 1 and 2.

## Phase 6: Polish and cross-cutting

- [X] T022 [P] Add acceptance scenario 8 to User Story 4 and SC-012 to the success criteria in `specs/001-headless-backend/spec.md`: a take's per-note beats figure agrees with its milliseconds at the note's local tempo within rounding, and each group's `rhythm_beats` has the same n as `rhythm_ms`; keep every existing number
- [X] T023 [P] Write ADR 0027 in `docs/adr/0027-onset-beats-use-the-fitted-local-tempo.md` recording the decision (local tempo from the run's fit, group statistics over per-note values, analysis version bump, 0.001 and 0.01 rounding and why), and list it under Related decisions in `specs/001-headless-backend/spec.md`; add a one-line pointer to it from ADR 0009's consequences
- [X] T024 Run the manual check in `quickstart.md` section 3 with `hindsight run` on a fixture score and take, and confirm `hindsight info` shows analysis 1.2.0 and API 2.1.0
- [X] T025 Run `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings` and fix findings

## Dependencies and order

- Phase 1, then Phase 2 (blocks everything), then Phase 3 and Phase 4 (Phase 4 needs T006 for real figures, but T011 to T013 can be written against T002 and T003 in parallel with Phase 3), then Phase 5, then Phase 6.
- Within Phase 3: T005 before T006; T006 and T007 before T009; T008 and T010 can run in parallel with T005 to T007.
- Within Phase 4: T012 before T013; T011 and T012 touch different files.
- T020 needs T009, T018 and T019 done, because the golden holds the version and digests.

## Parallel opportunities

- T008 and T010 with the rest of Phase 3.
- T014, T015 and T016 together once T011 and T013 are in.
- T022 and T023 together in Phase 6.

## Implementation strategy

1. Phases 1 and 2 to a compiling workspace.
2. Phase 3 alone is the useful core: analyses carry the figure, and it is testable on its own.
3. Phase 4 adds the report views the app reads.
4. Phase 5 before merging: contracts and golden are part of the change, not follow-ups.
5. The app (002) starts reading `onset_deviation_beats` and `rhythm_beats` in its own feature.

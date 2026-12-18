# Implementation Plan: Onset deviation in beats (amends 001-headless-backend)

**Branch**: `007-onset-beats` | **Date**: 2026-12-18 | **Spec**: [spec.md](./spec.md) (FR-029)

**Input**: FR-029 and the Clarifications of Session 2026-12-18 in the living spec. It is the engine change that [002-desktop-app](../002-desktop-app/spec.md) FR-036 waits for.

## Summary

Every measured note gets `onset_deviation_beats` next to `onset_deviation_ms`: the note's tempo-fit residual divided by the local tempo, the slope of the same fitted curve at that note, in quarter notes (early negative, late positive).
Every group gets a `rhythm_beats` statistic over the per-note beats values, next to `rhythm_ms`.
The figures are part of the analysis result: `analysis_version` goes 1.1.0 to 1.2.0 and the result digest covers them.
The change is additive, so `API_VERSION` goes 2.0.0 to 2.1.0 and the types schema gains the new properties.
Findings, thresholds and the milliseconds do not change.

## Technical Context

**Language/Version**: Rust (pinned in `rust-toolchain.toml`), as the rest of the engine

**Primary Dependencies**: none added (serde, serde_json and the existing test and schema-validation crates)

**Storage**: N/A (state is in memory for the engine's lifetime)

**Testing**: `cargo test` in `hindsight-core` (unit tests in `report/rhythm.rs` and `report/groups.rs`, `report_rhythm.rs`, `report_take.rs`, `report_aggregate.rs`, `analysis_determinism.rs`, `contract_types.rs`, `api_snapshot.rs`) and the golden test in `hindsight-io`

**Target Platform**: Linux and macOS, x86_64 and aarch64, as the engine

**Project Type**: library with a thin CLI (`hindsight-core`, `hindsight-cli`)

**Performance Goals**: no measurable change: one division per fitted note and one more value list per group

**Constraints**: determinism (SC-006), additive-only within the major version, contract, schema and code change together

**Scale/Scope**: about 3,000 notes per score, as the engine

## Constitution Check

*GATE: passed before Phase 0 and again after Phase 1.*

| Principle | Result |
|---|---|
| I. Silence While Playing | Pass. The figure is computed in the analysis of a completed take. No capture, streaming or live value is added, and `take_not_complete` still guards everything (FR-010). |
| II. Offline analysis, deterministic | Pass. The figure is a pure function of the same fit; version bump and digest keep results attributable (ADR 0007). |
| III. Context-aware reference | Pass. Rhythm stays relative to the player's own tempo, now also expressed in the written music's beat. The intonation reference is untouched. |
| IV. Actionable, aggregated reports | Pass. Group figures carry n like the others. Ear training is untouched: beats are in analysis records and reports and follow the same gating as the milliseconds (FR-018). |
| V. Local-first, simple | Pass. No new dependency, layer or I/O. |
| VI. Provenance and review status | Pass. Nothing changes. |
| Technical constraints | Pass. Compiled code, in-process API, no IPC. |

No violations, so there is no Complexity Tracking.

## Project Structure

### Documentation (this feature)

```text
specs/001-headless-backend/
├── spec.md              # living spec, FR-029 added
├── plan.md              # this file
├── research.md          # decisions
├── data-model.md        # field and schema deltas
├── quickstart.md        # validation
└── contracts/           # edited in place at implementation time (see data-model.md)
```

### Source code

```text
crates/hindsight-core/
├── src/
│   ├── types.rs                 # Match, ReportNote, GroupStat, API_VERSION users, rounding
│   ├── lib.rs                   # API_VERSION
│   ├── analysis/pipeline.rs     # ANALYSIS_VERSION
│   └── report/
│       ├── rhythm.rs            # compute and null the beats figure beside the milliseconds
│       ├── intonation.rs        # withhold_deviations and build set it to None
│       ├── groups.rs            # per-group beats statistic
│       └── take.rs              # copy into the report's per-note entry
└── tests/                       # see Testing
crates/hindsight-io/tests/       # golden_split.rs and fixtures/golden/pre_split.json
specs/001-headless-backend/contracts/
├── engine-api.md                # version line, field notes
└── hindsight-types.schema.json  # new properties
docs/adr/                        # one ADR at wrap-up (local tempo for beats)
```

**Structure Decision**: all work stays inside the existing engine crate and its contract files.
The app (002) and the CLI need no code change: the CLI prints serialised types and the app starts using the fields in its own feature.

## Complexity Tracking

None.

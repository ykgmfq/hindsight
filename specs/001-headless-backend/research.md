# Research: onset deviation in beats

No unknowns were left in the Technical Context.
The decisions below follow from the spec's Clarifications (Session 2026-12-18) and from reading the code.

## Where the figure is computed

- **Decision**: in `report/rhythm.rs`, in `fit_group`, in the same loop that sets each note's `onset_deviation_ms`.
- **Rationale**: the rhythm fit runs inside the analysis pipeline (`analysis/pipeline.rs` calls `rhythm::fit`), and `Match.onset_deviation_ms` is part of the digested analysis result.
  The quadratic's slope is already computed there (`slope(u)`, seconds per quarter note), so the beats figure is `residual_seconds / local_seconds_per_beat` with no new model.
- **Alternatives**: deriving it at report time (as ADR 0012 does for itemisation) would need the fit coefficients stored per run, which the analysis does not keep.

## Local tempo

- **Decision**: the slope of the run's fitted curve at the note, with the guard `fit_group` already applies at the ends of a run: where the slope is not above 1e-6 s per beat (a quadratic can turn over), use the group's mean seconds per beat.
  Where the group's mean seconds per beat is not above 1e-6, no tempo exists and the note has no beats figure, as it has no milliseconds.
- **Rationale**: the milliseconds are the distance from this curve, so dividing by the curve's own tempo keeps the two figures consistent (`beats x local seconds per beat = ms / 1000`).
  Reusing the existing guard keeps one definition of "meaningful local tempo".
- **Alternatives**: section-pass mean tempo and overall tempo were rejected in the clarification: they mix a fast passage's error with a slow passage's tempo.

## When there is no figure

- **Decision**: `None` exactly when `onset_deviation_ms` is `None`: groups under 3 notes (`rhythm_unfitted`), no usable tempo, and every note of a low-confidence take (`withhold_deviations`).
- **Rationale**: one rule for both figures; the spec's FR-029 says the same.

## Group statistics

- **Decision**: a second `Stat` per group, `rhythm_beats`, over the per-note beats values with the same grouping, exclusion and n rules as `rhythm_ms`.
  Findings keep reading the milliseconds and their thresholds (ADR 0009), so no accumulator for findings is needed for beats: a plain value list is enough.
- **Rationale**: spec Clarification 2; a group agrees with the notes in it even when tempo drifts across them.
- **Alternatives**: converting the group's milliseconds with its mean tempo was rejected in the clarification.

## Units and rounding

- **Decision**: quarter-note beats, the engine's tempo unit (ADR 0009), so the app divides by 4 for a whole-note fraction.
  Per-note values are serialised to 0.001 beats (a new rounder `beats`).
  The group `Stat` is reused and keeps its 0.01 rounding.
- **Rationale**: the app's finest cut-off is 1/64 whole note, 0.0625 beats, so 0.01 for group means is adequate, and reusing `Stat` avoids a second near-identical type in an additive-only API.
  Per-note values get the finer rounding because they feed the chevron tiers directly.
- **Alternatives**: a separate `BeatStat` with 0.001 rounding costs a public type for no practical gain.

## Versions

- **Decision**: `ANALYSIS_VERSION` 1.1.0 to 1.2.0; `API_VERSION` 2.0.0 to 2.1.0; the types schema's `$id` follows its own numbering in step with the API.
- **Rationale**: Clarification 3 and ADR 0007 (any change to what a result contains bumps `analysis_version`); additive fields are a minor API change.
  Old reports stay attributable to 1.1.0.
- **Consequence**: the result digest of every fixture take changes, once.
  Identical input at 1.2.0 still gives identical digests (SC-006).

## Risks

- `crates/hindsight-io/tests/fixtures/golden/pre_split.json` pins the full outcome, including digests, `analysis_version` and the per-note fields.
  It was recorded before the decoder split and says to be re-recorded, never edited.
  This change legitimately alters it, so it is re-recorded with `tools/record_split_baseline.py` and the diff is checked to contain only the new fields, the version and the digests.
  The script's normalisation and the test's must stay in step (the test says so).
- `api_snapshot.rs` and `contract_types.rs` fail until the contract files carry the new fields: that is the intended safety net, and the contract edits are part of the same change.
- Notes whose group has fewer than 3 notes keep `rhythm_unfitted`; nothing about their count changes.

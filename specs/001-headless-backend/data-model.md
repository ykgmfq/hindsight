# Data model: onset deviation in beats

Additive changes to the public types.
The normative forms stay in [contracts/hindsight-types.schema.json](./contracts/hindsight-types.schema.json) and [contracts/engine-api.md](./contracts/engine-api.md), which are edited with the code.

## Match (analysis result)

| Field | Type | Notes |
|---|---|---|
| `onset_deviation_beats` | number or null, required | Quarter notes; negative early, positive late. `residual_seconds / local_seconds_per_beat` (research.md). Null exactly when `onset_deviation_ms` is null. Rounded to 0.001 when serialised. In the result digest. |

## ReportNote (take report, per-note entry)

Same field, copied from the match: `onset_deviation_beats`, number or null, required.
It follows the ear-training gate of the per-note list like `onset_deviation_ms` (FR-018, FR-028).

## GroupStat (take and aggregate reports)

| Field | Type | Notes |
|---|---|---|
| `rhythm_beats` | `Stat`, required | n, mean, median, sd and se over the per-note beats values of the group's samples; same samples as `rhythm_ms`, same exclusions. |

`Stat` is reused unchanged.

## Not changed

- `onset_deviation_ms`, `rhythm_ms`, `Tempo`, `SectionPassTempo`, finding thresholds and wording, `ExcludedCounts`.
- `Methods.finding_thresholds` (findings still use milliseconds).

## Versions

| Item | From | To |
|---|---|---|
| `ANALYSIS_VERSION` (`analysis/pipeline.rs`) | 1.1.0 | 1.2.0 |
| `API_VERSION` (`lib.rs`) and the line in `engine-api.md` | 2.0.0 | 2.1.0 |
| types schema | current | new properties above, version in step with the API |

## Validation rules

- Beats figure present implies milliseconds present, and `ms / 1000 = beats x local seconds per beat` within rounding.
- A low-confidence or not-analysable take has no per-note beats figures (FR-011a, FR-028).
- `rhythm_beats.n` equals the number of samples with a beats figure in the group, and equals `rhythm_ms.n`.

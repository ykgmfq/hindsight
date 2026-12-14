# 0012. Report itemisation is derived at report time and never stored in the analysis

- Status: Accepted
- Date: 2026-12-14
- Feature: 001-headless-backend

## Context
A client that shows a take on the score needs the missed notes, the extra notes, the jumps and an attempt number per matched note, without reading an analysis's internal result.
Every input for these is already in the stored analysis result and the score structure.
Analysis results carry a digest and a version (ADR 0007), so changing the result is costly.

## Decision
`missed`, `extra`, `jumps` and `attempt` are computed when a take report is built, from the stored analysis result and the score.
The analysis result, its digest, `analysis_version` and the reference version do not change.

- A missed note, and each end of a jump, is identified by the first note of the score event concerned.
- An extra note's pitch is spelled with sharps only, because a played note has no written spelling.
- A match's attempt is 1 plus the number of earlier matches (in onset order) of the same score event.

The lists are fields of `TakeReport`, so the ear-training gate withholds them with the rest of the report, and the low-confidence and not-analysable outcomes build the report with empty lists.
No separate gate exists.

## Alternatives considered
- **Store the lists in the analysis result**: would change digests and force an `analysis_version` bump for no new measurement.
- **Compute attempts from jump positions**: breaks with several restarts.

## Consequences
- Reports get the lists without any analysis being re-run, and determinism tests are unaffected.
- The one report builder is the single place that has to get the low-confidence and ear-training behaviour right.
- A change to how these lists are derived changes reports, not analyses, so it needs no analysis version bump.

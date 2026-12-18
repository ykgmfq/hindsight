# 0027. Onset deviation in beats uses the fitted local tempo

- Status: Accepted
- Date: 2026-12-18
- Feature: 007-onset-beats (amends 001-headless-backend)

## Context
A client that shows timing against the written music needs the onset deviation in beats, not only in milliseconds.
The same 20 ms is a different slice of a beat in a fast passage than in a slow one, and a run's tempo can drift (ADR 0009).

## Decision
- **Local tempo**: a note's figure is its fit residual in seconds divided by the slope of the run's fitted curve at that note, in quarter notes (early negative, late positive).
  Where the quadratic's slope is not above 1e-6 s per beat, the group's mean seconds per beat is used, as the fit already does at the ends of a run.
  The milliseconds and the beats of a note always agree at the tempo of the curve they were measured from.
- **No figure** exactly where there are no milliseconds: groups under 3 notes, a run with no usable tempo, and every note of a low-confidence take.
- **Group statistics over per-note values**: each group has `rhythm_beats`, computed over its notes' beats values, so a group agrees with the notes in it even when tempo drifts across them.
  Findings still read the milliseconds and their thresholds.
- **Part of the result**: `analysis_version` goes from 1.1.0 to 1.2.0 and the digest covers the new figures, so identical input at one version still gives one digest (ADR 0007).
  `API_VERSION` goes from 2.0.0 to 2.1.0 because the fields are additive.
- **Rounding**: per-note beats are serialised to 0.001, because they feed the app's cut-offs directly (the finest is 1/64 of a whole note, 0.0625 beats).
  The group statistic reuses `Stat` with its 0.01 rounding, which is enough for means and avoids a second near-identical public type.

## Alternatives considered
- **The section pass's mean tempo, or the overall tempo**: mixes a fast passage's error with a slow passage's tempo.
- **Converting a group's milliseconds with its mean tempo**: the group would no longer agree with the notes in it.
- **Deriving the figure at report time**: the analysis keeps no fit coefficients, and ADR 0012's approach does not apply.
- **A separate `BeatStat` with finer rounding**: a public type for no practical gain.

## Consequences
- Every result digest changes once, with the version, and the golden outcome of `hindsight-io` was re-recorded for it.
- Reports and analyses made at 1.1.0 stay attributable to that version and have no beats figures.
- Clients divide by 4 for a fraction of a whole note.

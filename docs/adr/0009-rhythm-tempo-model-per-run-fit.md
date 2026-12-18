# 0009. Rhythm: per-run quadratic tempo fit, sections from score markings

- Status: Accepted
- Date: 2026-12-13
- Feature: 001-headless-backend

## Context
Rhythm deviation must be measured after factoring out the player's overall tempo (constitution Principle III), and gradual tempo drift must be reported by section but not counted as note-by-note error.
Takes contain restarts and skips, so a single fit across the whole take would be wrong.

## Decision
- Tempo unit is quarter notes per minute, unambiguous in every metre.
- Matched notes, correct or wrong pitch, are split into runs (contiguous alignment between jumps) and intersected with section passes.
- Per run, fit onset seconds = a + b*beat + c*beat^2 by least squares (linear with exactly 3 notes).
  With fewer notes, they count as `rhythm_unfitted`.
  A note's rhythm deviation is the residual in milliseconds, so smooth drift is absorbed by the fit and short-scale rushing and dragging remains visible.
- Overall tempo is a pooled linear fit with a separate intercept per run.
  Drift per section pass comes from the fit's derivative: start and end tempo, `drift_percent` = (end / start - 1) x 100, and the pass's mean tempo relative to the overall tempo.
- Sections come only from the score's own markings: a rehearsal mark, a measure after a double or final barline, or a bold `<words>` direction at offset 0 that is not a known tempo or expression term.
  A score with none is one section, "Whole piece".
  Repeat barlines are not section boundaries.
- Findings use fixed templates and thresholds: n at least 8, |mean| at least 8 cents (15 ms for rhythm), and |mean| over twice the standard error.
  Aggregates need samples from at least 2 takes.
  Below these no finding is made and `low_sample` is set.
  "Mostly on the A string" and "after a shift" qualifiers need at least 60 % of samples.

## Alternatives considered
No alternative tempo models were evaluated in depth.
This is the simplest model that removes overall tempo and smooth drift while keeping actionable short-scale deviations.

## Consequences
- Restarts never stretch a fit across a jump.
- The bold-words rule for section titles is a convention, not a MusicXML guarantee.
  Scores that mark sections some other way get one section.
- Thresholds are tuning constants covered by `analysis_version` (ADR 0007).
- The onset deviation is also given in beats, over the same fit: see [0027](0027-onset-beats-use-the-fitted-local-tempo.md).

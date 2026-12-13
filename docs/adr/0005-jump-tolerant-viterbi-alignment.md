# 0005. Alignment by jump-tolerant Viterbi, with a run-based confidence

- Status: Accepted
- Date: 2026-12-13
- Feature: 001-headless-backend

## Context
Real practice includes restarts, skipped passages, repeats taken or not taken, and wrong notes. Alignment must
survive all of these without discarding the take, must not depend on repeats having been recognised correctly by
optical music recognition, and must be deterministic. It must also detect when the player is playing a different
piece.

## Decision
Align by dynamic programming (Viterbi) over pairs (performed note, unfolded score event).

- Transitions from event i: advance to i+1; stay at i (an extra performed note); skip forward up to 3 events with a
  per-note penalty; or jump to the start of any measure in the unfolded sequence, backward or forward, at a fixed
  penalty. Jumps use a running minimum, so the cost is O(N x M).
- Emission cost: a robust (Cauchy) cost on the distance in cents between measured pitch, after the candidate tuning
  offset, and the reference pitch. Simultaneous events and grace notes are wildcards, so double stops do not break
  alignment.
- A second pass compares performed and scored inter-onset intervals, scaled by the global tempo from the first pass.
  This separates repetitive figures such as scales and arpeggios.
- Ties break to the lowest index, for determinism.
- A matched pair more than 50 cents from its reference, so nearer a different semitone, is `wrong_pitch`: kept for
  rhythm, excluded from intonation. Performed notes with no score event are `extra`. Passed-over score events are
  `missed`.
- Tuning offset: a coarse offset is the voiced-probability-weighted circular mean of (frame cents mod 100). A
  first-pass alignment runs for each candidate coarse + 100k (k from -2 to +2) and the highest-confidence one wins.
  The final offset is the median of (measured - reference) cents over correctly matched notes. This handles takes up
  to 250 cents off pitch.
- Alignment confidence is the share of voiced performed duration covered by anchored matches. An anchored match is a
  correct-pitch match inside a run of at least 6 consecutive score-order correct matches, allowing one wrong note
  inside the run. The fixed threshold is 0.60. Below it the outcome is `low_confidence`.

The run length and wrong-note allowance come from calibration on the fixtures. With runs of 4, a take of a different
piece that climbs the same steps in order scored 0.47 to 0.49, too close to the threshold. With runs of 6 and one
allowed wrong note, every different-piece pair scored at most 0.31 and every right-piece take (restarts, skips, wrong
notes, out of tune) at least 0.92.

## Alternatives considered
- **Plain DTW**: monotonic, so it cannot follow a restart.
- **Chroma-based JumpDTW at frame level**: coarser timing and no note separation.
- **An HMM score follower**: designed for real time, which is not needed, and its causal form is less accurate.

## Consequences
- A missing or invented repeat from OMR costs one jump, not a failed alignment.
- The 0.60 threshold, the run length and all penalties are tuning constants. Changing any of them requires an
  `analysis_version` bump and re-checking the different-piece fixtures (ADR 0007).

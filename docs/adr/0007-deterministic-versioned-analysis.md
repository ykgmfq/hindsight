# 0007. Analysis is a deterministic, versioned pure function with result digests

- Status: Accepted
- Date: 2026-12-13
- Feature: 001-headless-backend

## Context
The constitution requires analysis to be deterministic for identical inputs and re-runnable on stored takes when
algorithms improve. Tests and users need a cheap way to know whether two results are the same and which algorithm
made them.

## Decision
Analysis is a pure function of the media bytes, the score model, `analysis_version`, the intonation reference
version, and the FFmpeg library version.

- Analysis runs single-threaded with fixed FFT sizes, f64 arithmetic, no randomness and no parallel reductions.
- `analysis_version` is semver and covers every constant and threshold that can change a result: pitch tracker
  settings, segmentation, alignment penalties, the confidence rule and its 0.60 threshold, and the finding
  thresholds. Changing any of them bumps it. The current value is 1.1.0.
- Floats are rounded when serialised: cents to 0.01, milliseconds to 0.1, seconds to 0.0001.
- Each result carries `result_digest`, the SHA-256 of its canonical JSON.
- Every run creates a new Analysis record. Results are never overwritten. Identical inputs must give identical
  digests.
- Reports and aggregates record the analysis versions they used.

## Alternatives considered
None of weight: determinism is a constitutional requirement. Parallel analysis was rejected because parallel
reductions would make float results order-dependent.

## Consequences
- Determinism is tested by comparing digests (SC-006).
- A decoder or FFmpeg change on another machine can change digests, which is why the decoder version is recorded.
- Any tuning change needs a version bump, so old reports remain attributable to the algorithm that produced them.

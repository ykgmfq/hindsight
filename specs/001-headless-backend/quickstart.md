# Quickstart: validating onset deviation in beats

Build and test with the devcontainer or flatpak (project rule), with the FFmpeg library path set as for any engine build.

## 1. Unit and contract tests

```sh
cargo test -p hindsight-core
```

Expected: all pass, including new tests that cover
- a fitted note carries a beats figure that agrees with its milliseconds (`ms / 1000 = beats x local seconds per beat`, within rounding), with the sign convention early negative and late positive;
- a run drifting in tempo: the same millisecond error gives a larger beats figure in the faster passage than in the slower one;
- no figure for notes in groups under 3 notes, for a run with no usable tempo, and for every note of a low-confidence take;
- `rhythm_beats` has the same n as `rhythm_ms` and is computed over the per-note values;
- `contract_types` validates results and reports against the schema with the new properties, and `api_snapshot` matches `engine-api.md` at 2.1.0;
- two analyses of one take still give identical digests, and `info` reports analysis version 1.2.0.

## 2. Golden outcome

```sh
cargo test -p hindsight-io --test golden_split
```

Expected before re-recording: fails on the new fields, the version and the digests only.
Re-record with `tools/record_split_baseline.py`, check that `git diff` of `pre_split.json` contains nothing else, and run it again: passes.

## 3. By hand with the CLI

```sh
hindsight run <score.musicxml> <take.flac> --pretty
```

Expected: each match and each report note has `onset_deviation_beats` beside `onset_deviation_ms` (null where the milliseconds are null), and each group has `rhythm_beats` beside `rhythm_ms`.
`hindsight info` shows analysis version 1.2.0 and API 2.1.0.

# Quickstart: checking API 1.1.0

How to prove the delta works end to end once it is implemented.
Setup and prerequisites (Rust, FFmpeg, clang) are in the [README](../../README.md#build-and-test).
Types are in [data-model.md](./data-model.md) and signatures in [contracts/engine-api.md](./contracts/engine-api.md).

Until the code is written, `api_snapshot` and the contract tests fail, because the contract already says 1.1.0.
That is the expected starting state.

## 1. Build and run the whole suite

```sh
cargo build --workspace --release
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: everything passes, including `api_snapshot` (the method table has `notation`, and `API_VERSION` is `1.1.0`) and the contract tests (every produced value validates against the 1.1.0 schema).

## 2. Written notation through the CLI (US1.7, FR-027)

```sh
B=target/release/hindsight
F=crates/hindsight-core/tests/fixtures

$B score $F/scores/scale_g_major.musicxml --notation --pretty > notation.json
$B score $F/scores/scale_g_major.musicxml --pretty > score.json     # unchanged: a bare Score
```

Expected:

- `notation.json` has `score` and `notation` at the top level, and `score` equals `score.json` apart from `id`, `imported_at` and `status_history[].changed_at`, which are new on every import.
- `notation.measures` has as many entries as `score.measures`, with equal `index` and `number`.
- Measure 0 has `attributes.clef` (bass: `F`, line 4), a key and a time signature.
- Every `score.notes[].id` appears exactly once as a head `note_id` with `continuation: false`:

```sh
jq -r '[.score.notes[].id] | length' notation.json
jq -r '[.notation.measures[].elements[].heads[] | select(.continuation|not)] | length' notation.json   # same number
```

- A score that fails the time-signature check still prints its notation:

```sh
$B score $F/scores/bad_measure.musicxml --notation | jq '.score.consistency.consistent, (.notation.measures | length)'
```

## 3. Notation through the library (SC-001)

```sh
cargo run -p hindsight-core --example score_to_report
cargo test -p hindsight-core --test score_notation
```

Expected: the example still runs, and `score_notation` covers the element list below, each against a hand-written expectation on `notation_elements.musicxml`:

| Element | Where it is checked |
|---|---|
| clef, key and time changes (also inside a measure) | `notation_elements` |
| whole-measure rest | `notation_elements` |
| beams, stems, dots, tuplets | `notation_elements`, `special_notes` |
| written accidentals (only when printed) | `notation_elements` |
| ties and continuation heads | `special_notes` |
| chords, grace notes | `double_stops`, `special_notes` |
| repeat barlines and volta numbers | `repeats_endings` |
| slurs, dynamics and text are ignored without error | `notation_elements` |
| identical bytes give identical notation | every fixture |

## 4. Report itemisation (US4.7, FR-028)

```sh
$B run --score $F/scores/scale_g_major.musicxml --provenance hand_authored \
       --take $F/media/scale_g_major_restart.webm --pretty > run.json
jq '.takes[0].report | {counts, jumps, missed: (.missed|length), extra: (.extra|length), attempts: [.notes[].attempt] | unique}' run.json
```

Expected:

- `jumps` has the restart, with `from_measure_number` and `to_measure_number`.
- `attempts` includes 2 for the notes replayed after the restart.
- `missed` and `extra` lengths equal `counts.missed` and `counts.extra`.
- Each `extra` entry has a time, a pitch name such as `F#3`, and `after_note_id` (null only before the first matched note).

```sh
cargo test -p hindsight-core --test report_take --test ear_training_engine
```

Expected: the count-consistency, low-confidence (all lists empty) and ear-training (`rating_required` before a rating, lists present after) checks pass.

## 5. Nothing else moved

```sh
cargo test -p hindsight-core --test analysis_determinism --test silence_rule
```

Expected: unchanged results and digests (SC-006) and no performance data before a take is complete (SC-007).

## 6. Timing (release only)

```sh
cargo test -p hindsight-core --release -- --ignored perf
```

Expected: `notation` on a generated 3,000-note score takes under 10 ms, and import still takes under 5 s (SC-002).

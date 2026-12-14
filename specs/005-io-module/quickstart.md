# Quickstart: validating the IO module

How to show that the feature works end to end.
Contracts: [audio-source-api.md](./contracts/audio-source-api.md), [capture-interface.md](./contracts/capture-interface.md), [engine-api-2.0.md](./contracts/engine-api-2.0.md).

## Prerequisites

- The pinned Rust toolchain (`rust-toolchain.toml`), and `uv` for the helper scripts.
- For everything that touches `hindsight-io` or `hindsight-cli`: the FFmpeg shared libraries, libclang and pkg-config (README prerequisites).
  On this host, before every cargo call:
  `export LIBRARY_PATH=/home/linuxbrew/.linuxbrew/lib LD_LIBRARY_PATH=/home/linuxbrew/.linuxbrew/lib`
- Nothing at all beyond the toolchain for scenarios 2 and 4.

## 0. Before the split (once, on the unchanged code)

```sh
uv run python tools/record_split_baseline.py   # writes the golden and the perf baseline
```

Writes `crates/hindsight-io/tests/fixtures/golden/pre_split.json` (take records, rejection reasons, `MediaInfo`, analysis digests and `Versions` for every media fixture) and `specs/005-io-module/perf-baseline.md` (research R6, R14).
Commit both before any code moves.

## 1. The player-visible behaviour is unchanged (US1, SC-001, SC-007, SC-008)

```sh
cargo test -p hindsight-io          # moved media tests, golden comparison, stored-copy checks
cargo test -p hindsight-cli         # hindsight run over the scale fixtures, same output
```

Expected:
- `golden_split` passes: every accepted fixture gives the same digest, `MediaInfo` and decoder version, and every refused one the same error kind and message.
- `stored_copy`: deleting or editing the stored copy makes the next analysis end `failed` with `stored_copy_changed`, and the take and its earlier analyses are byte-identical afterwards.
- By hand: `cargo run -p hindsight-cli -- run --score crates/hindsight-core/tests/fixtures/scores/scale_g_major.musicxml --take crates/hindsight-io/tests/fixtures/media/scale_g_major.m4a` prints the same document as before, apart from ids and timestamps.

## 2. The engine builds and tests with no multimedia library (US2, SC-002, SC-003)

```sh
cargo tree -p hindsight-core -e normal,build,dev | grep -ci -E 'ffmpeg|hound'   # prints 0
cargo test -p hindsight-audio -p hindsight-core -p hindsight-notation
```

Expected:
- The grep prints `0`, and `deps_audit` passes.
- `seam_tone` adds a `MemorySource::tone(220.0, 3.0)` take, analyses it, and finds the tone's pitch and timing.
- A source with `then_fail_at` or `then_end_at` gives a `not_analysable` verdict with code `source_failed` and no result.
- CI proves the same on a runner with no FFmpeg installed (the new job in `ci.yml`).

## 3. Capture can be added later without touching the engine (US3, SC-004, SC-005)

```sh
cargo test -p hindsight-io --test capture_standin
```

Expected:
- The stand-in tone backend goes through `attach_source` and analysis like a file, with no engine change.
- During `Capturing`, `prepare` and `open` fail with `StillCapturing`, and `attach_source` with `source_not_finished`.
- `CaptureSource::native()` reports `Unavailable`, and nothing opens a device.

## 4. Dependencies and silence (FR-002, FR-017, Principle I)

```sh
cargo test -p hindsight-core --test deps_audit
```

Expected: the engine's dependency closure has no multimedia crate; `hindsight-cli` reaches FFmpeg only through `hindsight-io`; `hindsight-io` has no audio-device crate and does not link libavdevice.

## 5. Performance (SC-006)

```sh
cargo test -p hindsight-io --release --test perf -- --nocapture   # compare with specs/005-io-module/perf-baseline.md
```

Expected: attach and analysis time within +10% of the baseline, and peak memory not above it.

## 6. Whole workspace

```sh
cargo fmt --all --check && cargo clippy --workspace -- -D warnings && cargo test --workspace
```

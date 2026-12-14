# Implementation Plan: IO Module

**Branch**: `005-io-module` | **Date**: 2026-12-14 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/005-io-module/spec.md`

## Summary

Move every way audio enters Hindsight out of `hindsight-core` and behind one audio source API.
The engine then sees only a pull stream of mono, 22 050 Hz, `f32` samples (the seam) and no multimedia library.

Two new workspace crates carry the split:
1. **`hindsight-audio`** is the audio source API.
   It holds the seam format, the `AudioSource` and `AudioStream` traits, the source description, the source error type, a conformance check and an in-memory source.
   It has no multimedia dependency, and it is all the engine depends on.
2. **`hindsight-io`** is the IO module.
   It holds the FFmpeg-backed `FileSource` (the code of `core/src/media/`, moved), the capture interface with a platform backend selector, and `decoder_versions()`.
   It is the only crate that depends on a multimedia library.

The engine's `attach_media(take, path)` becomes `attach_source(take, source)`.
The engine keeps the source handle for the life of the take, so analysis and re-analysis call `source.open()` and never touch a path.
The command-line tool (and later the GUI) creates the `FileSource` and passes it in.
Capture ships as an interface and a test-only stand-in; no backend is delivered, and FFmpeg's device library is not even linked.

Because the engine API changes shape, this is **API 2.0.0**.
The contract documents change first ([contracts/engine-api-2.0.md](./contracts/engine-api-2.0.md)), and the result must stay byte-identical for every existing fixture (golden captured before the split, R6).

## Technical Context

**Language/Version**: Rust 1.100.1 (pinned in `rust-toolchain.toml`), edition 2024.

**Primary Dependencies**:
- `hindsight-audio`: `serde`, `serde_json` (error detail), `thiserror`.
  No multimedia crate.
- `hindsight-io`: `hindsight-audio` (path), `ffmpeg-next` 9.1 with `default-features = false, features = ["codec", "format", "software-resampling"]` (no `device`, `filter` or `software-scaling`, R11), `sha2`, `serde`, `serde_json`, `thiserror`.
  The copy, probe and decode code and its dependencies move here from `hindsight-core`.
- `hindsight-core`: loses `ffmpeg-next`, and gains `hindsight-audio`.
  `sha2` and `tempfile` stay (work directory, score hashing).
- `hindsight-cli`: gains `hindsight-io`.
- Test-only: `hound` moves from `hindsight-core` to `hindsight-io` dev-dependencies (WAV writing for decode tests).

**Storage**: none new.
The engine keeps the session in memory (ADR 0008) and still copies file media into its private work directory; the file source writes the copy there.

**Testing**:
- `cargo test --workspace` (needs FFmpeg for `hindsight-io` and `hindsight-cli` only).
- `cargo test -p hindsight-audio -p hindsight-core -p hindsight-notation` runs on a machine with no FFmpeg (CI job, SC-002).
- Pre-split golden file of take records, rejection reasons, analysis digests and reports for every media fixture, compared after the split (SC-001, SC-007, SC-008).
- Dependency audit test over `cargo metadata` (FR-002, SC-002, SC-005).
- Stand-in capture backend test (SC-004) and conformance tests for foreign sources (FR-004, FR-010).

**Target Platform**: Linux, as now.
Capture backend selection is per `target_os`, and every target returns "no backend" in this feature.

**Project Type**: Rust library crates plus the existing CLI, in the existing workspace.

**Performance Goals**: SC-006.
Adding a take from a file takes no more than 10% longer, and peak memory does not grow, on the existing `perf.rs` fixtures.
Baseline numbers are taken from the pre-split code first (R14).

**Constraints**:
- One process, direct calls, no new thread besides the engine worker (constitution).
- Samples are read once into the single `Vec<f32>` that analysis already needs (edge case "very long recording").
- No audio input device is opened (FR-017).

**Scale/Scope**: about 1 000 lines move out of the engine (`media/`, 880 lines with tests), about 400 new lines in `hindsight-audio`, about 600 in the capture interface and its tests.
Roughly 60 call sites of `attach_media` in tests, the CLI and one example change.

All points are settled in [research.md](./research.md).
None is left as NEEDS CLARIFICATION.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-checked after Phase 1 design (below).*

| Principle / Constraint | Status | How the design complies |
|---|---|---|
| **I. Silence While Playing** | ✅ | No capture or feedback is added. The seam makes silence structural for later capture: `CaptureSource` has no read access until `end()`, `prepare` and `open` fail with `StillCapturing` meanwhile, and the engine only calls `open` from the analysis worker of a `complete` take (R10, [capture-interface.md](./contracts/capture-interface.md)). |
| **II. Offline, deterministic analysis** | ✅ | The file source makes the same FFmpeg and swresample calls in the same order as today, so samples are bit-identical (R6). The decoder version travels on the stream and is recorded per analysis (R7). Re-analysis re-reads the verified stored copy (R3, R9). |
| **III. Context-aware reference** | ✅ n/a | Untouched. |
| **IV. Actionable, aggregated reports** | ✅ n/a | Reports and the ear-training gate are untouched. |
| **V. Local-first, private, simple** | ✅ with justification | Local files only, and the file source still opens only the `file` protocol (FR-014). Two new crates are justified below. No network, no device access. |
| **VI. Provenance and review status** | ✅ n/a | Scores are untouched. |
| **Compiled codebase** | ✅ | All new code is Rust. |
| **Single full-stack process** | ✅ | All three crates are libraries linked into one executable. |
| **In-process communication** | ✅ | Direct calls through trait objects. No channel, socket or helper process. |
| **Workflow: Principle I check in plan** | ✅ | This table, and the post-design re-check below. |

**Dependency and layer justification (Principle V)**:
- `hindsight-audio`: a separate crate so that the engine can name the audio source traits without linking or building any multimedia library.
  A Cargo feature on one IO crate does not give that guarantee, because features unify across the workspace (R1).
- `hindsight-io`: the single place that links FFmpeg and, later, OS capture libraries.
  It exists so that the engine, the CLI and a future GUI never name a multimedia library (FR-002).
- No new third-party dependency is added.
  FFmpeg gets *fewer* features than before (R11).

**Gate result (pre-research)**: PASS, with the two crates justified above.

## Project Structure

### Documentation (this feature)

```text
specs/005-io-module/
├── plan.md              # This file
├── research.md          # Phase 0: decisions R1–R14
├── data-model.md        # Phase 1: entities, states, error mapping
├── quickstart.md        # Phase 1: validation guide
├── contracts/
│   ├── audio-source-api.md    # the `hindsight-audio` public surface
│   ├── capture-interface.md   # the capture traits and CaptureSource in `hindsight-io`
│   └── engine-api-2.0.md      # delta to specs/001-headless-backend/contracts/engine-api.md
├── checklists/requirements.md
└── tasks.md             # Phase 2 (/speckit-tasks, not created here)
```

### Source Code (repository root)

```text
crates/
├── hindsight-audio/                 # NEW: the audio source API, no multimedia dependency
│   ├── Cargo.toml
│   ├── src/
│   │   ├── lib.rs                   # re-exports
│   │   ├── format.rs                # SeamFormat, SEAM, SAMPLE_RATE, verify_chunk, verify_stream
│   │   ├── source.rs                # AudioSource, AudioStream, StreamInfo
│   │   ├── description.rs           # SourceDescription, SourceKind, AudioTrack, SelectionReason, Limits, SourceContext
│   │   ├── error.rs                 # SourceError, SourceErrorKind
│   │   └── memory.rs                # MemorySource (tone, buffer, injected failure)
│   └── tests/ seam.rs  conformance.rs
├── hindsight-io/                    # NEW: the IO module, the only multimedia dependency
│   ├── Cargo.toml                   # feature test-hooks (throttled copy)
│   ├── src/
│   │   ├── lib.rs                   # re-exports hindsight-audio; decoder_versions()
│   │   ├── file/
│   │   │   ├── mod.rs               # FileSource: AudioSource over a finished file
│   │   │   ├── guard.rs             # open_regular_file (moved copy of core's guard)
│   │   │   ├── copy.rs              # moved from core/src/media/copy.rs
│   │   │   ├── probe.rs             # moved from core/src/media/probe.rs
│   │   │   ├── decode.rs            # moved from media/decode.rs, now a pull stream
│   │   │   └── ffmpeg.rs            # init, version strings
│   │   └── capture/
│   │       ├── mod.rs               # CaptureBackend, CaptureSession, CaptureSource
│   │       └── platform.rs          # native_backend(): None on every target in this feature
│   └── tests/
│       ├── fixtures/media/          # moved from core/tests/fixtures/media
│       ├── take_media.rs            # moved from core/tests, now through FileSource
│       ├── file_source.rs  seam_conversion.rs  stored_copy.rs
│       ├── perf.rs                  # moved from core/tests, SC-006
│       ├── capture_standin.rs       # test-only backend, SC-004/SC-005
│       └── golden_split.rs  # compares with tests/fixtures/golden/pre_split.json
├── hindsight-core/                  # engine: media/ removed, ffmpeg-next removed
│   ├── src/
│   │   ├── sources.rs               # NEW: per-take source handles, stream intake and guards
│   │   ├── media/                   # DELETED
│   │   ├── analysis/pipeline.rs     # Inputs carries the source, reads the stream
│   │   └── lib.rs  types.rs  error.rs   # attach_source, MediaInfo options, new kinds, API 2.0.0
│   └── tests/
│       ├── deps_audit.rs            # NEW: FR-002, SC-002, SC-005
│       ├── seam_tone.rs             # NEW: US2, memory source end to end
│       └── (analysis_*, report_*, …) # TempWav replaced by MemorySource
└── hindsight-cli/                   # creates FileSource; info adds decoder_versions()
.github/workflows/ci.yml             # new job: core, audio and notation tests with no FFmpeg
docs/adr/0015-audio-source-seam-and-io-crate.md   # NEW; ADR 0003 gets a "now lives in hindsight-io" note
```

**Structure Decision**: Two new library crates in the existing workspace (`members = ["crates/*"]`).
`hindsight-audio` is the dependency of the engine, `hindsight-io` the dependency of the executables.
The engine never depends on `hindsight-io`, and `hindsight-io` depends on `hindsight-core` only as a dev-dependency (the moved media tests drive a real engine).

## Phases (for `/speckit-tasks`)

0. **Contract first, and baselines (before any code moves)**:
   update `specs/001-headless-backend/contracts/engine-api.md` and `hindsight-types.schema.json` from [engine-api-2.0.md](./contracts/engine-api-2.0.md).
   On the *unchanged* code, record the golden file (R6) and the perf baseline (R14).
1. **`hindsight-audio`** (FR-003 to FR-010): format, traits, description, errors, `MemorySource`, conformance check, tests.
2. **`hindsight-io` file source (US1)**: move copy, probe and decode, turn decode into a pull stream, implement `AudioSource`, move the media fixtures and `take_media.rs`, and add the stored-copy checks (FR-023, FR-024).
3. **Engine switch (US1, US2)**: `attach_source`, the source registry, stream intake with limits and the length check, `MediaInfo` options, `Versions.decoder` from the stream, new error kinds and reason codes, removal of `media/` and `ffmpeg-next`, the API snapshot and schema tests.
4. **Test migration (US2)**: replace `TempWav` with `MemorySource` in the analysis and report tests, add `seam_tone.rs` and `deps_audit.rs`, and keep `hound` out of the engine.
5. **CLI**: create `FileSource` in `run_take`, merge `decoder_versions()` into the `info` and `run` output, repoint the CLI fixtures, and run the golden comparison.
6. **Capture interface (US3)**: traits, `CaptureSource`, `native_backend()` returning `None`, stand-in test, silence-rule tests.
7. **Cross-cutting**: CI job without FFmpeg and trimmed FFmpeg packages, ADR 0015 and the ADR 0003 note, README prerequisites, perf comparison (SC-006), docs-curator pass.

## Constitution Check (post-design re-check)

| Item | Result |
|---|---|
| I. Silence While Playing | ✅ Holds. Capture is an interface only, with no device opened and no `device` FFmpeg feature linked. The live-source rules (no read access, no `open`, no `prepare` before `end()`) are in the contract and have tests. |
| II. Determinism | ✅ Holds. Bit-identical samples are checked against the pre-split golden, and the decoder version comes from the stream that was actually read. |
| V. Simplicity | ✅ Two crates, no new third-party dependency, no new thread, no callback or event channel. The engine API gets one changed method (`attach_media` → `attach_source`) and loses one field (`SystemInfo.decoder`). The rejected alternative (trait inside the engine) would have been simpler by one crate, but contradicts FR-006 (R1). |
| Single process / in-process / compiled | ✅ No new process, socket or interpreted code. |

**Gate result (post-design)**: PASS.

## Complexity Tracking

No constitution violations.
The two new crates are layers under Principle V and are justified above.

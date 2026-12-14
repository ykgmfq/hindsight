# Tasks: IO Module

**Input**: Design documents from `specs/005-io-module/`

**Prerequisites**: [plan.md](./plan.md), [spec.md](./spec.md), [research.md](./research.md) (R1–R14), [data-model.md](./data-model.md), [contracts/](./contracts/), [quickstart.md](./quickstart.md)

**Tests**: Included.
The spec demands them (FR-021, SC-001 to SC-008, Constitution: determinism and synthetic-ground-truth tests).

**Organization**: By user story.
This is a refactor, so the engine switch and the `hindsight-audio` crate are foundational (Phase 2) and block every story.
Phase 2 ends with a core that builds and tests **without FFmpeg**, which is already US2's raw material.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- Paths are repository-relative.
- "data-model.md `Entity.field`" cites the canonical definition of a constrained field.
  Do not restate it in code comments; link to the entity.

## Conventions for every task

- Before any `cargo` call in this repository, run `export LIBRARY_PATH=/home/linuxbrew/.linuxbrew/lib LD_LIBRARY_PATH=/home/linuxbrew/.linuxbrew/lib` (build-env memory).
  Use `cargo test --workspace --no-fail-fast` to see all failures.
- Python helpers run through `uv run python`.
- Doc comments and prose follow the repo style: one sentence per line, rationale only.
- Commit messages carry no co-author lines (CLAUDE.md).

---

## Phase 1: Setup, baselines and contract first

**Purpose**: Record what "unchanged" means on the *unchanged* code, change the contract documents first (FR-020), and create the crate shells.

**⚠️ T001 and T002 MUST run before any code is moved or edited.**

- [X] T001 Write `tools/record_split_baseline.py` and run it on the unchanged code: for every file in `crates/hindsight-core/tests/fixtures/media/` run `hindsight run --score crates/hindsight-core/tests/fixtures/scores/scale_g_major.musicxml --take <file>` (release build of `hindsight-cli`), and write one entry per fixture to `crates/hindsight-io/tests/fixtures/golden/pre_split.json`: the take's `media` record without `stored_path`, its `last_media_error` and error kind and message, the analysis `outcome`, `outcome_reason`, `result_digest` and `versions`, and the take report's JSON with ids and timestamps removed. Add a second pass that re-analyses (the `--take` file given twice) to record that a repeat gives the same digest. Commit the script and the golden.
- [X] T002 [P] Record the performance baseline from the unchanged code: run `cargo test -p hindsight-core --release --test perf -- --ignored --nocapture` under `/usr/bin/time -v`, and write attach time, analysis time and peak resident memory to `specs/005-io-module/perf-baseline.md` (R14, SC-006).
- [X] T003 [P] Update `specs/001-headless-backend/contracts/engine-api.md` as listed in `specs/005-io-module/contracts/engine-api-2.0.md`: version 2.0.0, the `attach_source` row and behaviour section, the stability rule note, the silence-rule line, the new error kind and the analysis reason codes `source_failed` and `stored_copy_changed`.
- [X] T004 [P] Update `specs/001-headless-backend/contracts/hindsight-types.schema.json`: make `MediaInfo.stored_path`, `size_bytes`, `sha256` and `audio_track` nullable per data-model.md `MediaInfo.*`, remove `decoder` from the `SystemInfo` definition (the CLI document keeps its `decoder` object, so move it to the CLI's output definition), and add `source_not_finished` with its description to the error reason table.
- [X] T005 Create the crate shells `crates/hindsight-audio/Cargo.toml` and `src/lib.rs` (dependencies: `serde`, `serde_json`, `thiserror`; `[lints] workspace = true`) and `crates/hindsight-io/Cargo.toml` and `src/lib.rs` (dependencies per plan: `hindsight-audio`, `ffmpeg-next` with `default-features = false, features = ["codec", "format", "software-resampling"]`, `sha2`, `serde`, `serde_json`, `thiserror`; feature `test-hooks = []`; dev-dependencies `hindsight-core`, `hound`, `jsonschema`, `tempfile`, `serde_json`).
- [X] T006 In `crates/hindsight-io/src/lib.rs` add a throwaway `ffmpeg_next::init()` call and build with the reduced features (R11). If it links, leave R11 as written. If `ffmpeg-sys-next` needs one of the dropped libraries, restore the minimal set of features and change R11 in `specs/005-io-module/research.md` to say so, and make T043 and T052 assert "no device opened" instead of "libavdevice not linked".

**Checkpoint**: Baselines are committed, the contract documents describe 2.0.0, and both crates build empty.

---

## Phase 2: Foundational (blocking prerequisites)

**Purpose**: The audio source API, and the engine switched to it.
No user story can start before this is done.

### 2a. `hindsight-audio` (FR-003 to FR-010)

- [X] T007 [P] Implement `crates/hindsight-audio/src/format.rs`: `SAMPLE_RATE`, `SampleType`, `SeamFormat`, `SEAM` and `verify_chunk`, with the values of data-model.md `SeamFormat.sample_rate`, `SeamFormat.channels` and `SeamFormat.sample`. Document the byte order as in contracts/audio-source-api.md.
- [X] T008 [P] Implement `crates/hindsight-audio/src/error.rs`: `SourceErrorKind` (`#[non_exhaustive]`, kinds from data-model.md `SourceError`), `SourceError { kind, message, detail }`, constructors per kind, `Display` as `"<reason>: <message>"`, and a stable snake_case `reason()` per kind.
- [X] T009 [P] Implement `crates/hindsight-audio/src/description.rs`: `Limits`, `SourceContext`, `SourceKind` (`#[non_exhaustive]`), `StoredCopy`, `SourceDescription` (fields of data-model.md `SourceDescription.*`, including `exact_samples`), and `AudioTrack` and `SelectionReason` moved from `crates/hindsight-core/src/types.rs` with their serde attributes unchanged.
- [X] T010 Implement `crates/hindsight-audio/src/source.rs`: the `AudioSource` and `AudioStream` traits, `StreamInfo` (data-model.md `StreamInfo.announced_samples`), and `verify_stream` (format, every chunk, announced length). Re-export everything in `src/lib.rs`. Depends on T007 to T009.
- [X] T011 Implement `crates/hindsight-audio/src/memory.rs`: `MemorySource` with `tone`, `from_samples`, `then_fail_at`, `then_end_at`, `with_prepare_delay(Duration)` and `refusing(SourceError)` (every `prepare` or `open` returns that error), `kind = Memory`, `exact_samples = Some(n)`, `decoder = "none"`, `stored = None` (data-model.md `MemorySource`). Add the two new constructors to the list in contracts/audio-source-api.md. Depends on T010.
- [X] T012 [P] Write `crates/hindsight-audio/tests/seam.rs` and `tests/conformance.rs`: `verify_stream` accepts `MemorySource`, rejects a stream with another format, a chunk with NaN or infinity, an empty chunk, an early end and an overlong end; two `open` calls return identical samples; `then_fail_at` yields `StreamFailed` after exactly that sample. Add a rustdoc example in `src/lib.rs` showing a minimal custom source (FR-010). Depends on T011.

### 2b. Engine switched to the source API (FR-001, FR-002, FR-006, FR-009, FR-020, FR-023)

- [X] T013 In `crates/hindsight-core/Cargo.toml` remove `ffmpeg-next`, remove dev-dependency `hound` and the `test-hooks` feature with its self dev-dependency, and add `hindsight-audio` (path). In `crates/hindsight-core/src/error.rs` add `ErrorKind::SourceNotFinished` (`source_not_finished`), grow `ALL` to 23 and extend the reason table.
- [X] T014 In `crates/hindsight-core/src/types.rs` apply data-model.md `MediaInfo.stored_path`, `MediaInfo.size_bytes`, `MediaInfo.sha256` and `MediaInfo.audio_track` (`Option`, serialised as today when present), remove `SystemInfo.decoder` and `DecoderVersions`, and re-export `AudioTrack` and `SelectionReason` from `hindsight-audio` so the public paths and the JSON stay the same. Depends on T009.
- [X] T015 Create `crates/hindsight-core/src/sources.rs`: the per-take registry (`Mutex<HashMap<TakeId, Arc<dyn AudioSource>>>`), the `SourceError` → `Error` mapping and the `SourceError` → verdict mapping of data-model.md `SourceError`, `MediaInfo` construction from a `SourceDescription`, the generic duration check (R8), and `read_samples(stream, limits, progress)` that reads the stream into one `Vec<f32>` while applying `verify_chunk`, the `max_media_seconds × SAMPLE_RATE` cap and the `exact_samples` rule, and reports progress as samples read over announced duration. Unit-test every row of the mapping table. Depends on T010, T013, T014.
- [X] T016 In `crates/hindsight-core/src/lib.rs` replace `attach_media` and `copy_and_probe` with `attach_source(&self, &TakeId, Arc<dyn AudioSource>)` (R3, R4: build `SourceContext` from `EngineConfig` and `<work dir>/<take id>.media`, call `prepare`, delete the file on error, keep the claim and `MediaClaim` logic, register the source on success), remove `media::init()` and `__set_copy_throttle`, drop `decoder` from `info()`, set `API_VERSION` to `"2.0.0"`, and update the crate docs and example. Depends on T015.
- [X] T017 In `crates/hindsight-core/src/analysis/pipeline.rs` change `Inputs` to carry `source: Arc<dyn AudioSource>` and `duration_hint`, replace `decode::decode` by `open` plus `sources::read_samples`, overwrite `Versions.decoder` with `stream.info().decoder` (R7), map errors to verdicts per data-model.md (`decode_error` unchanged, `source_failed`, `too_long`; `StoredCopyChanged` and `Internal` end the analysis `failed` with the codes of the contract), and make `start_analysis` in `lib.rs` pre-fill `Versions.decoder` from `source.decoder_version()`. Re-point `analysis::SAMPLE_RATE` to `hindsight_audio::SAMPLE_RATE`. Replace the unit test `a_missing_media_file_is_a_decode_error_not_a_failure` by one with a `MemorySource::refusing(StoredCopyChanged)` that expects `failed` and `stored_copy_changed` (research R9, FR-024). Depends on T015, T016.
- [X] T018 Move the FFmpeg code out of the engine without editing it: `git mv crates/hindsight-core/src/media/{copy,probe,decode}.rs crates/hindsight-io/src/file/` and `git mv crates/hindsight-core/src/media/mod.rs crates/hindsight-io/src/file/ffmpeg.rs`, and delete `pub(crate) mod media;` from `crates/hindsight-core/src/lib.rs`. The moved files are wired up in Phase 3 (T031 to T036); `hindsight-io/src/lib.rs` does not declare them yet. Depends on T016.

### 2c. Core tests move to in-memory sources (SC-003, FR-021)

- [X] T019 In `crates/hindsight-core/tests/support/synth.rs` set `DEFAULT_SAMPLE_RATE` to 22 050, delete `write_wav` and `TempWav`, and add `write_f32le(path, samples)` for the fixture generator. In `tests/support/performance.rs` replace `to_temp_wav` by `Performance::to_source(&self, name) -> MemorySource`, which asserts the performance is at the seam rate. Ground truth must not change; if a test tolerance fails at 22 050 Hz, record the failing test and the reason in the commit message before touching a tolerance.
- [X] T020 [P] Switch the helpers and tests that attach performances to `engine.attach_source(&take.id, Arc::new(perf.to_source(name)))`: `tests/analysis_common/mod.rs`, `tests/pipeline_smoke.rs`, `tests/report_engine.rs`, `tests/ear_training.rs`, `tests/ear_training_engine.rs`, `tests/support_selftest.rs` (replace the hound round-trip test by a `MemorySource` round trip), `tests/perf.rs` (synthetic-take perf test; the file-based perf test moves in T037). Depends on T016, T019.
- [X] T021 [P] Rewrite `crates/hindsight-core/tests/gen_media_sources.rs` to write raw `f32le` files (`scale_g_major.f32` and `scale_g_major_restart.f32`) and their truth JSON, and update the header comment. The matching `make_fixtures.sh` change is in T039. Depends on T019.
- [X] T022 Split the media-file tests out of the engine tests. `git mv crates/hindsight-core/tests/fixtures/media crates/hindsight-io/tests/fixtures/media` and `git mv crates/hindsight-core/tests/take_media.rs crates/hindsight-io/tests/take_media.rs`. Cut the tests that attach `media_fixture(...)` out of `tests/silence_rule.rs` (lines near 86 to 149), `tests/analysis_edge.rs` (104 to 154) and `tests/contract_types.rs` (215 to 417) into `crates/hindsight-io/tests/` (done in T037), and re-create their engine-level meaning in core with sources: the silence rule during a slow `prepare` with `MemorySource::with_prepare_delay`, the error categories `undecodable_media`, `no_audio_track`, `too_long` with `MemorySource::refusing(...)`, and the limits with a `MemorySource` longer than `EngineConfig.max_media_seconds`. Remove `media_fixture` from `tests/support/fixtures.rs`. Depends on T016, T020.
- [X] T023 Update the pins in `crates/hindsight-core/tests/api_snapshot.rs` (`attach_source` signature, `SystemInfo` fields, the 23 `ErrorKind`s, `API_VERSION`) and fix `tests/contract_types.rs` against the schema of T004. Depends on T004, T016, T022.

**Checkpoint**: on a shell where the FFmpeg libraries are not on the library path, `cargo test -p hindsight-audio -p hindsight-core -p hindsight-notation` builds and passes, and `cargo tree -p hindsight-core -e normal,build,dev` names no multimedia crate.

---

## Phase 3: User Story 1 - Adding a take from a file works exactly as before (Priority: P1) 🎯 MVP

**Goal**: The file source produces the same takes, analyses and rejections as before the split (FR-011 to FR-014, FR-020, FR-023, FR-024).

**Independent Test**: `cargo test -p hindsight-io -p hindsight-cli` is green, and `golden_split` reports no difference against `pre_split.json`.

### Tests for User Story 1 (write first, expect failure)

- [ ] T024 [P] [US1] `crates/hindsight-io/tests/golden_split.rs`: for every fixture, attach a `FileSource` to an engine, analyse, and compare the normalised take record, error kind and message, outcome, `result_digest`, `Versions` and report with `tests/fixtures/golden/pre_split.json` (SC-001, SC-007, SC-008). Share the normalisation rules with `tools/record_split_baseline.py` through a comment pointing at the script.
- [ ] T025 [P] [US1] `crates/hindsight-io/tests/stored_copy.rs`: an unchanged stored copy re-analyses to the same digest (SC-008); a deleted, a same-size-but-altered and a truncated copy each end the next analysis `failed` with `stored_copy_changed`, while the take, its `media` and its earlier analyses stay byte-identical (FR-024); the first open does the cheap check only and later opens re-hash (R9, observable through an altered copy that keeps size and mode).
- [ ] T026 [P] [US1] `crates/hindsight-io/tests/seam_conversion.rs`: sources at other sample rates, stereo, and integer and float sample types convert to the seam and pass `verify_stream`; a WAV whose format changes mid-file is converted in every part or rejected with `decode_error` (spec edge cases); two decodes of the same file are bit-identical (FR-022). Use `hound` to write the inputs.
- [ ] T027 [P] [US1] `crates/hindsight-io/tests/file_source.rs`: `prepare` reads no audio (a counter-free check: a file whose audio data is corrupt after the header still describes), a second `prepare` and an `open` before `prepare` return `Internal` (data-model.md `FileSource`), only local files are opened (a `http://` string and a relative path give `invalid_path`, FR-014), the source file is never modified, renamed or removed (FR-013), and the description holds container, duration, `has_video`, tracks and the choice with its reason (FR-007).

### Implementation for User Story 1

- [ ] T028 [US1] `crates/hindsight-io/src/file/guard.rs`: copy of `crates/hindsight-core/src/paths.rs::open_regular_file` returning `SourceError` of kind `InvalidPath` with identical messages (research "Interpretations": duplicated on purpose).
- [ ] T029 [US1] `crates/hindsight-io/src/file/ffmpeg.rs` (moved in T018): keep `init` (once, quiet logging) and the version formatting, add `DecoderVersions` with serde and `decoder_versions()`, and make `libavcodec_version()` public to the crate. Depends on T018.
- [ ] T030 [US1] `crates/hindsight-io/src/file/copy.rs` (moved in T018): return `SourceError` with the same kinds, messages and detail as the current `Error`s, use the guard of T028, and keep `CopyPace` with its `test-hooks` throttle. Its unit tests move with it and must pass unchanged apart from the error type. Depends on T028.
- [ ] T031 [US1] `crates/hindsight-io/src/file/probe.rs` (moved in T018): same conversion to `SourceError`, and return the pieces of a `SourceDescription` (container, duration, `has_video`, track count, `AudioTrack` with `SelectionReason`). Keep the `protocol_whitelist=file` option and the no-packet-decoded rule. Unit tests move with it.
- [ ] T032 [US1] `crates/hindsight-io/src/convert.rs`: extract `Converter` and `append` from the moved `decode.rs` into a module that the capture source can reuse (R10), without changing a call. Depends on T018.
- [ ] T033 [US1] `crates/hindsight-io/src/file/decode.rs` (moved in T018): turn `decode` into a pull stream `FileStream: AudioStream`. Each `read()` sends packets, drains frames through `Converter` and returns the next non-empty chunk; at the end it sends EOF, drains, flushes and returns `None`. Keep the order of `send_packet`, `receive_frame`, `push` and `finish` exactly (R6), the damaged-packet skip, the missing-channel-layout fix, the non-finite-sample check (still `UndecodableMedia`, the unchanged category) and the conversion of mid-stream format changes. `StreamInfo.decoder` is the libavcodec version and `announced_samples` is `None`. Move its unit tests, adapted to read all chunks. Depends on T029, T032.
- [ ] T034 [US1] `crates/hindsight-io/src/file/mod.rs`: `FileSource` with the states of data-model.md `FileSource`. `prepare(ctx)` runs copy (limits from `ctx.limits`, destination `ctx.store_path`), probe, builds the `SourceDescription` (`kind = File`, `label` = the path, `exact_samples = None`, `stored = Some(..)`) and remembers the stored copy, its checksum and the chosen stream index. `open()` checks the stored copy, re-hashes from the second open on (R9, `StoredCopyChanged`), and returns a `FileStream`. `decoder_version()` returns the libavcodec version. `FileSource::new(path)` does no I/O, and `FileSource::throttled(path, delay)` exists with `test-hooks`. Depends on T030, T031, T033.
- [ ] T035 [US1] `crates/hindsight-io/src/lib.rs`: declare `file`, `convert`, re-export `hindsight_audio::*`, `FileSource`, `DecoderVersions` and `decoder_versions()`, and replace the T006 throwaway code. Depends on T034.
- [ ] T036 [US1] `crates/hindsight-io/tests/take_media.rs` (moved in T022): drive a real `Engine` through `FileSource` and `attach_source` in place of `attach_media`, keeping every scenario and expected error kind and message (SC-007). Replace `__set_copy_throttle` by `FileSource::throttled`. Depends on T035.
- [ ] T037 [P] [US1] Re-home the media tests cut out in T022: the silence-rule, contract-type and edge-case tests that need real files go to `crates/hindsight-io/tests/media_engine.rs`, and the file-based perf test (`perf_attach_and_analysis_of_a_file_take`) to `crates/hindsight-io/tests/perf.rs`, with the generator of long takes copied as a small WAV writer using `hound`. Depends on T035.
- [ ] T038 [US1] `crates/hindsight-cli`: add `hindsight-io` to `Cargo.toml`, build `FileSource::new(absolute(path))` in `run_take` in `src/main.rs` and call `attach_source`, and add the `decoder` object (from `hindsight_io::decoder_versions()`) to the `info` and `run` output without changing its JSON shape. Point `tests/common/mod.rs::media_fixture` at `../hindsight-io/tests/fixtures/media`. Depends on T035.
- [ ] T039 [P] [US1] Update `crates/hindsight-io/tests/fixtures/media/make_fixtures.sh` and `README.md` for the moved location and for the `f32le` inputs of T021 (`ffmpeg -f f32le -ar 22050 -ac 1 -i …`). The committed encoded fixtures stay byte-identical. Depends on T022.
- [ ] T040 [US1] Run the verification of quickstart.md scenario 1 and 5: `cargo test -p hindsight-io -p hindsight-cli`, the by-hand CLI comparison, and the perf test against `specs/005-io-module/perf-baseline.md` (SC-006). Fix any difference in code, never in the golden. Depends on T024 to T038.

**Checkpoint**: User Story 1 is complete: the player-visible behaviour is unchanged for every fixture.

---

## Phase 4: User Story 2 - Analyse audio that never came from a file (Priority: P2)

**Goal**: A developer analyses a synthetic tone with no media file, codec or multimedia library; the dependency boundary is checked mechanically (FR-002, FR-010, FR-021, SC-002, SC-003).

**Independent Test**: With no FFmpeg on the machine, `cargo test -p hindsight-audio -p hindsight-core -p hindsight-notation` passes, including `seam_tone` and `deps_audit`.
This phase needs only Phase 2, so it can run in parallel with Phase 3.

### Tests for User Story 2

- [ ] T041 [P] [US2] `crates/hindsight-core/tests/seam_tone.rs`: add `MemorySource::tone(220.0, 3.0)` as a take, analyse it, and assert the take is `analysed`, the media record has `container = "memory"` and null `stored_path` and `sha256`, and `Versions.decoder = "none"`. Add a second case with a performance at the seam rate whose known pitches and onsets match the synthetic ground truth within the tolerances of `tests/analysis_common/mod.rs`.
- [ ] T042 [P] [US2] `crates/hindsight-core/tests/source_failures.rs`: a source that fails after N samples, one that ends before its announced length, one longer than `max_media_seconds`, one with the wrong format and one with a non-finite sample each end `not_analysable` with the codes of data-model.md `SourceError`, with **no result and no notes stored** (US2 scenario 3), and a take whose source refuses `prepare` stays `receiving` with the mapped error kind.
- [ ] T043 [P] [US2] `crates/hindsight-core/tests/deps_audit.rs`: run `cargo metadata --format-version 1` and assert (a) the closure of `hindsight-core` over normal, build and dev dependencies contains none of `ffmpeg*`, `hound`, `symphonia*`, `cpal`, `alsa*`, `pipewire*`, `libpulse*`, `coreaudio*`, `wasapi*` (FR-002, SC-002), (b) `hindsight-cli` reaches an `ffmpeg*` crate only through `hindsight-io`, (c) the `ffmpeg-next` entry of `hindsight-io` has no `device` feature enabled (R11, skip this assertion if T006 recorded the fallback). Mark the module as the single place that lists the denylist.

### Implementation for User Story 2

- [ ] T044 [US2] Make T041 to T043 pass. Expected code changes are small: fix any gap in `sources.rs` or `pipeline.rs` that T042 reveals (for example the cap, the exact-length rule, or leaving a partial result in the store). Depends on T041 to T043.
- [ ] T045 [US2] Add the CI job in `.github/workflows/ci.yml`: `core-without-ffmpeg` on `ubuntu-26.04` that installs only the pinned toolchain and the cargo cache (not `.github/actions/setup`), then runs `cargo test -p hindsight-audio -p hindsight-core -p hindsight-notation`, so SC-002 is proven on a machine with no FFmpeg.

**Checkpoint**: User Stories 1 and 2 both pass.

---

## Phase 5: User Story 3 - Recording can be added later without changing the engine (Priority: P3)

**Goal**: The capture interface and its use through the audio source API are fixed and tested with a stand-in, with no real backend and no device opened (FR-015 to FR-019, SC-004, SC-005).

**Independent Test**: `cargo test -p hindsight-io --test capture_standin` passes, and the dependency audit still passes.

### Tests for User Story 3

- [ ] T046 [P] [US3] `crates/hindsight-io/tests/capture_standin.rs` with a test-only `ToneBackend` (44.1 kHz stereo) implementing `CaptureBackend`: the five checks listed in contracts/capture-interface.md ("Test-only stand-in"), including that a captured take reaches `Engine::attach_source` and analysis without any change to the engine (SC-004), `prepare`, `open` and `attach_source` fail while `Capturing` (`StillCapturing`, `source_not_finished`), and a backend that fails mid-capture leaves `Failed` and never a `complete` take.
- [ ] T047 [P] [US3] `crates/hindsight-io/tests/capture_unavailable.rs`: `CaptureSource::native()` returns `Unavailable` with the message of contracts/capture-interface.md on every target, repeatedly, and no file descriptor is opened (compare `/proc/self/fd` before and after) (SC-005, FR-017).
- [ ] T048 [P] [US3] A compile-time silence check in `crates/hindsight-io/tests/capture_standin.rs` or an `api_snapshot`-style test in `crates/hindsight-io/tests/capture_api.rs`: pin the public methods of `CaptureSource` so that no method returning samples, a level or a length can be added without a failing test (FR-019, Principle I).

### Implementation for User Story 3

- [ ] T049 [US3] `crates/hindsight-io/src/capture/mod.rs`: `CaptureBackend`, `CaptureSession`, `CaptureRequest`, `DeviceChoice` and `NativeFormat` as in contracts/capture-interface.md. Depends on T035.
- [ ] T050 [US3] `crates/hindsight-io/src/capture/mod.rs` (same module, after T049): `CaptureSource` with the states and transitions of data-model.md `CaptureSource`, a private recorder that pulls blocks from the session and converts them to the seam with `crate::convert::Converter` (T032), `begin`, `end`, `state`, and the `AudioSource` implementation whose `prepare` and `open` fail with `StillCapturing` until `Ended` and with `StreamFailed` after `Failed`. The recorder's buffer has no accessor before `Ended`. Depends on T049, T032.
- [ ] T051 [US3] `crates/hindsight-io/src/capture/platform.rs`: `native_backend()` returning `None`, with a comment naming where per-`target_os` modules go, and `CaptureSource::native()` mapping `None` to `Unavailable`. Depends on T050.
- [ ] T052 [US3] Make T046 to T048 pass and extend `deps_audit.rs` (T043) so that `hindsight-io` is also checked for audio-device crates (SC-005). Depends on T046 to T051.

**Checkpoint**: All three user stories pass.

---

## Phase 6: Polish and cross-cutting concerns

- [ ] T053 [P] Write `docs/adr/0015-audio-source-seam-and-io-crate.md` (decision, alternatives from R1 and R3, consequences) and add a status note to `docs/adr/0003-ffmpeg-for-media-decoding.md` that decoding now lives in `hindsight-io`.
- [ ] T054 [P] Update `README.md` prerequisites: FFmpeg is needed for `hindsight-io` and the CLI only, and the engine builds without it. If T006 confirmed the reduced features, drop `libavdevice`, `libavfilter` and `libswscale` from `.github/actions/setup/action.yml` and the README.
- [ ] T055 [P] Update the 001 living-spec references and `specs/001-headless-backend/contracts/engine-api.md` cross-links to point at the final names, and mark the 2.0.0 changes in the `CHANGELOG` section of that contract if one exists.
- [ ] T056 Run the full quickstart.md (scenarios 0 to 6) and record the outcome. Run `cargo fmt --all --check`, `cargo clippy --workspace -- -D warnings` and `cargo test --workspace`.
- [ ] T057 Run the `docs-curator` agent over all new and changed rustdoc, `README.md`, ADRs, fixture READMEs and `specs/005-io-module/` (repo rule: last step of any task that changes prose).
- [ ] T058 Re-check the plan's constitution table against the code (Principle I: no device opened, no live read access) and fill in `specs/005-io-module/checklists/requirements.md` notes if anything changed.

---

## Dependencies and execution order

### Phase dependencies

- **Phase 1**: T001 and T002 first, alone with respect to code. T003 and T004 are independent of them. T005 then T006.
- **Phase 2**: needs Phase 1. 2a (T007 to T012) can run before 2b; 2b is a chain T013 → T014 → T015 → T016 → T017/T018; 2c needs 2b.
- **Phase 3 (US1)** and **Phase 4 (US2)** both need Phase 2 and are independent of each other.
- **Phase 5 (US3)** needs T032 and T035 from US1 (the converter and the io crate exports).
- **Phase 6**: after the stories that are in scope.

### Within a story

Tests first and failing, then implementation in the order given.

### Parallel opportunities

- Phase 1: T002, T003 and T004 together.
- Phase 2a: T007, T008 and T009 together, then T012 beside T011's tail.
- Phase 2c: T020 and T021 together after T019.
- US1: T024 to T027 together; T028 and T029 together; T037 and T039 together.
- US2 can be staffed in parallel with US1, and its three test files (T041 to T043) together.
- US3: T046 to T048 together.

### Parallel example: User Story 1 tests

```text
Task: "golden_split.rs in crates/hindsight-io/tests/golden_split.rs"
Task: "stored_copy.rs in crates/hindsight-io/tests/stored_copy.rs"
Task: "seam_conversion.rs in crates/hindsight-io/tests/seam_conversion.rs"
Task: "file_source.rs in crates/hindsight-io/tests/file_source.rs"
```

---

## Implementation strategy

### MVP first (Phases 1 to 3)

1. Phase 1: baselines and contract documents, then the crate shells.
2. Phase 2: the audio crate and the engine switch, until the core is green without FFmpeg.
3. Phase 3: the file source and CLI, until `golden_split` and the perf comparison pass.
4. **Stop and validate**: scenario 1 and 5 of quickstart.md. This is the shippable split.

### Incremental delivery

1. MVP above.
2. Phase 4 adds the proofs of the seam (US2) and the FFmpeg-free CI job.
3. Phase 5 fixes the capture interface (US3) with no behaviour change for players.
4. Phase 6 documents and cleans up.

### Risks to watch

- **Sample rate of synthetic performances (T019)**: tests that were fed 44.1 kHz WAVs through FFmpeg's resampler now get 22 050 Hz directly, so results can move slightly. Treat a failing tolerance as a finding, not as something to loosen silently.
- **Bit-identity (T033, R6)**: if `golden_split` shows a digest difference for an accepted fixture, the order or number of resampler calls differs; fix the stream, not the golden.
- **Reduced FFmpeg features (T006)**: the fallback is in R11.
- **Workspace is not green between T018 and T036**: only the core, audio and notation crates are expected to build and test during that window.

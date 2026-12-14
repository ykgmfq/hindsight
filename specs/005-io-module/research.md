# Research: IO Module

Decisions for [plan.md](./plan.md).
Each has the decision, the rationale and the alternatives considered.
Nothing is left open.

## R1. Two crates: `hindsight-audio` (the API) and `hindsight-io` (the multimedia parts)

**Decision**: `hindsight-audio` holds only what the engine must name: the seam format, the source and stream traits, the description, the error type, a conformance check and an in-memory source.
`hindsight-io` holds the FFmpeg `FileSource`, the capture interface and `decoder_versions()`, and re-exports everything from `hindsight-audio` so clients import from one place.
The engine depends on `hindsight-audio` only.

**Rationale**: FR-002 and FR-006 want the engine to build with no multimedia library and the API to be implementable without one.
A crate boundary makes that structural, and `cargo tree -p hindsight-core` proves it (R12).

**Alternatives considered**:
- *One `hindsight-io` crate with an `ffmpeg` feature, which the engine depends on with default features off.*
  Cargo unifies features across the workspace: building `hindsight-cli` and `hindsight-core` in one invocation turns the feature on for the engine's copy too.
  The "engine has no multimedia library" claim would then depend on how it is built.
- *The traits inside `hindsight-core`; `hindsight-io` depends on the engine.*
  One crate fewer, and the IO crate could return the engine's `Error` directly, with no mapping layer.
  Rejected because the spec makes the IO module the provider of the API (FR-006), and because every future recorder or tool that only needs a source would have to link the whole analysis engine.
- *Modules inside the engine behind a feature.*
  Violates FR-002 by construction.

## R2. The seam: a pull stream of `&[f32]`, one fixed format, no byte transport

**Decision**: the seam format is mono, IEEE-754 `f32` samples, 22 050 Hz (`SEAM`).
A stream is read by `read() -> Result<Option<&[f32]>, SourceError>`, which returns the next non-empty chunk and `None` at a clean end.
The chunk is borrowed from the stream's own buffer, so the engine copies each chunk once, into the single `Vec<f32>` analysis needs.
The samples are native-endian values in process memory.
Anything that ever serialises them uses little-endian IEEE-754 (documented in [audio-source-api.md](./contracts/audio-source-api.md)).

**Rationale**: the engine is in the same process (constitution), so a slice is the simplest generic stream and needs no byte-order handling.
The fixed format is the analysis format of today (Clarifications Q2), so analysis code is unchanged.
Chunk boundaries do not matter to the analysis, because the engine concatenates them before the first stage.

**Alternatives considered**:
- *Bytes (`Read`)*: needs framing and endianness for no benefit in one process.
- *A native-format stream plus a converter in the engine*: contradicts FR-003 (the engine never converts).
- *Push (callback) interface*: contradicts ADR 0002 (no callbacks) and is not needed for a pull-only analysis.

## R3. Source lifecycle: `prepare` once, `open` per analysis; the engine keeps the source

**Decision**: an `AudioSource` has two operations.
`prepare(&self, ctx)` is the only step that may copy or inspect; it returns the `SourceDescription` and reads no audio.
`open(&self)` returns a fresh `AudioStream` and may be called again for every analysis.
`Engine::attach_source(take, Arc<dyn AudioSource>)` calls `prepare`, stores the description as the take's `media`, and keeps the `Arc` in a per-take registry for the engine's lifetime.
`start_analysis(take)` keeps its signature; the worker calls `source.open()`.

**Rationale**: FR-023 requires re-analysis to take its audio from "an audio source over the stored copy, which the client supplies and the engine identifies".
The client supplies the source at attach time, and the engine identifies it by take id.
The engine's state is in memory and its work directory dies with it (ADR 0008), so a source held by the engine is valid exactly as long as the stored copy it re-reads.
This changes one engine method instead of two, and `start_analysis` callers (about 40 test sites) stay as they are.

**Alternatives considered**:
- *Client passes a source to every `start_analysis`.*
  Matches the letter of FR-023 more closely, but changes a second method and forces every client to rebuild a `FileSource` from `MediaInfo.stored_path` for re-analysis, with no benefit while state is in memory.
  It stays possible later as an additive method if state ever becomes persistent.
- *An opener registered on the engine at construction.*
  Hides which source belongs to which take, and the engine tests would need a fake opener.

**Note for the capture feature**: a live source cannot be re-opened.
It ends by writing its stored copy, and the take is then attached through a `FileSource` over that copy (spec Assumptions, last two bullets).
This feature fixes only the interface rule: a source that is still capturing fails `prepare` and `open` with `StillCapturing`.

## R4. The copy belongs to the source, at a place the engine names

**Decision**: `prepare` receives a `SourceContext { limits, store_path }`.
`limits` carries the engine's `max_media_bytes` and `max_media_seconds`; `store_path` is `<work dir>/<take id>.media`.
A source that keeps a verified read-only copy (the file source) creates it at `store_path` and reports it in the description (`stored: Some(StoredCopy {path, size_bytes, sha256})`).
A source that keeps nothing (memory) ignores `store_path`.
On any `prepare` error the engine deletes `store_path`, exactly as `attach_media` does today.

**Rationale**: the work directory, its permissions (0700), its removal at shutdown and the limits stay engine configuration, so behaviour and `EngineConfig` do not change (FR-020).
The file source stays the owner of copy, checksum and decoding (Key Entities).

**Alternatives considered**: the client passes a work directory to `FileSource::new`.
Rejected: two places would then need to agree on the directory, and the engine could not guarantee cleanup.

## R5. One error type in the API, mapped to the engine's `ErrorKind`

**Decision**: `SourceError { kind: SourceErrorKind, message, detail }` lives in `hindsight-audio`.
The kinds that exist today keep their names and their messages, because the code that builds them moves unchanged: `InvalidPath`, `TooLarge`, `TooLong`, `SourceChanged`, `Interrupted`, `UndecodableMedia`, `NoAudioTrack`, `Internal`.
New kinds: `StreamFailed`, `StreamEndedEarly`, `FormatMismatch`, `StoredCopyChanged`, `StillCapturing`, `Unavailable`.
The engine maps them as in [data-model.md](./data-model.md).
New engine `ErrorKind`: `source_not_finished` only.

**Rationale**: the engine cannot be named by the IO crate (R1), so the API needs its own error.
Messages are produced where the failure happens, so wording and category stay identical (SC-007) without a translation table.

**Alternatives considered**: a shared error crate (a third new crate for about 100 lines); generic `Box<dyn Error>` (loses the stable categories).

## R6. Identical results: same FFmpeg calls, and a golden recorded before the split

**Decision**: `decode.rs` moves with its logic.
Its loop over packets becomes a pull stream that runs the same `send_packet`, `receive_frame`, `Converter::push` and `Converter::finish` calls in the same order.
Each `read()` runs packets until at least one converted frame exists, or the end.
The resampler output depends on its input frames and their order, not on how the output is chunked, so the concatenated samples are bit-identical.
Before any code moves, a script runs the unchanged code over every media fixture and records, per fixture: the rejection kind and message, the `MediaInfo` fields (without the work-directory path), the analysis `result_digest` and the `Versions`.
`golden_split.rs` compares the post-split output to that file.

**Rationale**: SC-001, SC-007 and SC-008 demand 100% identity, and only a recording made on the old code can prove it.
Digests exist already (ADR 0007), so no new hashing is needed.

**Alternatives considered**: compare against the old tests' tolerances only (too weak for "no numeric difference").

## R7. The decoder version travels on the stream

**Decision**: `StreamInfo { format: SeamFormat, decoder: String, announced_samples: Option<u64> }` is returned by `AudioStream::info()`.
The file source reports the libavcodec version (as today's `Versions.decoder`); the memory source reports `"none"`.
`start_analysis` pre-fills `Versions.decoder` from `AudioSource::decoder_version()` so the queued analysis already shows it, and the worker overwrites it with `stream.info().decoder` when it opens the stream.
`Engine::info()` no longer reports FFmpeg versions, because the engine does not know them: `SystemInfo.decoder` is removed (API 2.0.0), and the CLI adds `decoder_versions()` from `hindsight-io` to its own `info` and `run` output, which keeps the CLI JSON unchanged.

**Rationale**: FR-005 and FR-023 say the recorded decoder version is the one used for that analysis.
Taking it from the opened stream makes that true by construction.

**Alternatives considered**: record only the pre-filled value (could differ from the stream's if a source swapped decoders); keep `SystemInfo.decoder` as an opaque map (an engine field that nothing in the engine can fill).

## R8. Limits and stream guards in the engine, announced length from the source

**Decision**:
- Bytes and duration limits are enforced by the source in `prepare` (the file source keeps its copy-time and probe-time checks and messages), and re-checked generically by the engine: a description whose duration exceeds `max_media_seconds` is refused with `TooLong`.
- While reading, the engine stops at `max_media_seconds × 22 050 + one chunk` samples with a `too_long` verdict, so an unbounded source cannot exhaust memory (FR-009).
- `SourceDescription.exact_samples: Option<u64>` is set only by sources that know their length exactly (memory, later capture).
  If such a stream ends earlier or later, the engine's verdict is `source_failed`.
  The file source leaves it `None`, because container durations are estimates and today's behaviour accepts a short or long decode (SC-001).
- Progress is `samples read / (duration × rate)`, capped to the decode stage's share, replacing the decoder's packet-time progress.
  Progress shows stage and fraction only, as before.

**Rationale**: the limits and the length check cannot depend on a source being well-behaved.

## R9. Stored-copy checks on every open

**Decision**: `FileSource::open` always checks that the stored copy exists, is a regular file, has the recorded size and mode.
On every open after the first it also re-hashes the file and compares the SHA-256 with the recorded one.
A mismatch is `StoredCopyChanged`, and the worker ends that analysis as `failed` with reason code `stored_copy_changed`.
Nothing already stored (take, media, earlier analyses) is touched (FR-024).

**Rationale**: the first open follows `prepare` within the same call chain, in a 0700 directory, with a 0400 file, which is the situation today.
A re-analysis happens later, so it earns the full check.
Hashing 4 GiB costs seconds against a decode of up to 30 minutes of audio, and keeps SC-006 (adding a take) unaffected.

**Alternatives considered**: hash on every open (adds a full read to every first analysis); never re-hash (cannot meet FR-024 for an altered but same-sized file).

**Behaviour change, deliberate**: before the split a vanished media file ended an analysis as `not_analysable` with `decode_error` (a unit test pins that).
FR-024 asks for a specific failure instead, so that unit test moves and changes to `stored_copy_changed`.

## R10. Capture: an interface, a lifecycle, and no read access while live

**Decision** (full surface in [capture-interface.md](./contracts/capture-interface.md)):
- `CaptureBackend::start(request) -> Box<dyn CaptureSession>`, and `CaptureSession` hands out raw blocks in the device's native format and stops on request.
  Backends know nothing about the seam.
- `CaptureSource` wraps a backend as an `AudioSource`.
  Its states are `Idle → Capturing → Ended` (or `Failed`).
  Blocks go to an internal recorder, which converts to the seam format.
  There is no accessor for samples, levels or a pitch while `Capturing`.
  `prepare` and `open` return `StillCapturing` until `end()`.
- `native_backend()` selects per `target_os` and returns `None` everywhere in this feature.
  `CaptureSource::native()` therefore returns `Unavailable("audio capture is not available on this build")` without opening anything.
- The test-only stand-in lives in `hindsight-io/tests/` and implements `CaptureBackend` with a tone.

**Rationale**: this fixes the shape (FR-015, FR-016, FR-019) and leaves the stored-copy format, device choice and controls to the capture feature (spec Assumptions).
The recorder keeps seam samples in memory in this iteration, which suffices for the stand-in; the file it eventually writes is decided later.

**Alternatives considered**: expose a level or sample tap for a meter (forbidden by Principle I); give the backend the seam format (pushes conversion into every backend, where it would be duplicated and could diverge).

## R11. FFmpeg without `device`, `filter` and `software-scaling`

**Decision**: `ffmpeg-next` is declared with `default-features = false, features = ["codec", "format", "software-resampling"]`.
The code uses only libavformat, libavcodec and libswresample today, so nothing is lost.
With `device` off, libavdevice is not linked, and `ffmpeg_next::init()` does not register any capture device demuxer.

**Rationale**: FR-017 and SC-005 say no audio input is ever opened.
Not linking the device library makes that structural for the FFmpeg path, in addition to the whitelist of the `file` protocol (FR-014) and the regular-file check.
As a side effect CI and developers need fewer `-dev` packages (`libavdevice`, `libavfilter`, `libswscale`).
This is checked at build time during implementation; if `ffmpeg-sys-next` needs one of them to link, the feature stays and the audit test (R12) asserts that nothing opens a device instead.

## R12. Test strategy

**Decision**:
- `MemorySource` (in `hindsight-audio`) is the engine's test source: a tone, a sample buffer, an injected failure at sample N, an early end, and a wrong-format stream for the conformance test.
  All analysis and report tests that today write a WAV through `TempWav` use it, which also removes `hound` from the engine.
- Media tests (`take_media.rs`, the fixtures) move to `hindsight-io/tests` and drive a real `Engine` through `FileSource` (dev-dependency on `hindsight-core`; there is no cycle because the engine does not depend on the IO crate).
- `deps_audit.rs` in `hindsight-core` runs `cargo metadata` and asserts that the engine's dependency closure (normal, build and dev) contains no crate from a denylist (`ffmpeg*`, `hound`, `cpal`, `alsa*`, `pipewire*`, `libpulse*`, `coreaudio*`, `wasapi*`, `symphonia*`), that `hindsight-cli` reaches FFmpeg only through `hindsight-io`, and that `hindsight-io` has no audio-device crate (SC-005).
- A CI job installs no FFmpeg and runs `cargo test -p hindsight-audio -p hindsight-core -p hindsight-notation` (SC-002).
- The conformance check (`verify_stream`) is also run in the tests of every source, including the stand-in capture source.

## R13. API 2.0.0 and contract-first

**Decision**: the engine API goes from 1.1.0 to 2.0.0, because `attach_media` is replaced and `SystemInfo.decoder` is removed (the 1.x stability rule allows additive changes only).
`engine-api.md` and `hindsight-types.schema.json` are updated first (Phase 0), then the code, so the `api_snapshot` and `contract_types` tests drive the change.
`MediaInfo` keeps every field and its JSON for file sources.
Fields that only a file has become nullable (`stored_path`, `size_bytes`, `sha256`, `audio_track`), and `source_path` is documented as the source's label (a path for files).
New values: error reason `source_not_finished`, analysis reason codes `source_failed` and `stored_copy_changed`.

**Rationale**: FR-020 requires the contract to change first.
Keeping the file-source JSON identical is what SC-001 compares.

## R14. Performance baseline from the unchanged code

**Decision**: before moving code, run `tests/perf.rs` on the pre-split code and write the attach time, the analysis time and the peak resident memory of the existing perf fixtures into `specs/005-io-module/` as `perf-baseline.md`.
After the split the same test must stay within +10% time and +0% peak memory (SC-006).
The extra cost is one `dyn` call per chunk and one chunk copy, both small against decoding.

## Interpretations of the spec that the plan fixes

- **"The take is rejected" for a stream that fails or ends early (US2 scenario 3)**: attach reads no audio, so such a failure happens in the analysis.
  The analysis ends `not_analysable` with reason code `source_failed` and **no result**; the take is kept, as for every other unusable recording.
  Nothing partial is stored.
- **"The client supplies the source for re-analysis" (FR-023)**: satisfied at attach time (R3).
- **Where `open_regular_file` lives**: the engine still needs it for scores, and the IO crate needs it for media.
  The 25-line guard is duplicated instead of adding a shared crate for it.

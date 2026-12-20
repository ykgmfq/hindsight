# IO Module

**Status**: Living spec (delivered 2026-12-19)
**Origin**: 005-io-module

This is the contract for how audio gets into Hindsight.
Change it first when behaviour changes, then change the code and tests.
Requirement and criterion numbers are stable identifiers: do not renumber them.
Design rationale is in the ADRs listed under [Related decisions](#related-decisions).

## Overview

One module owns every way audio enters Hindsight.
It copies, inspects and decodes the player's recordings, saves a new recording as a file, and it hands the engine (`hindsight-core`) nothing but a plain, source-independent stream of audio samples.
The engine knows no container, codec or audio device, and it names no multimedia library.

The module offers one **audio source** API (`hindsight-audio`, which the engine depends on).
The IO module (`hindsight-io`, the only part that depends on a multimedia library) implements it for finished audio and video files.
It also defines the interface that operating-system capture implementations fill in, with one backend per platform.
The only backend is PipeWire on Linux, and it is built into every Linux build.
The desktop app is the one client that uses capture, only through the `Recording` type described under [The capture interface](#the-capture-interface).

The player-visible product is unchanged: the player adds the same files and gets the same reports.
What the split buys is that the analysis can be built, tested and reasoned about without any multimedia library, and that recording inside the app is added without touching the analysis.

## User Scenarios

### User Story 1 - Adding a take from a file (Priority: P1)

A player (or a script using the command-line tool) adds an audio or video file as a take.
The IO module copies and inspects the file, picks the audio track, decodes it, and hands the engine a stream of audio samples.
The engine analyses that stream and produces the take, the analysis and the report.

Everything else (testing without media files, capture) depends on this seam being right.

**Independent test**: add every media fixture (audio, video, multi-track, unusable files) as a take and compare the stored take records, rejection reasons, analyses and reports with the recorded outcome from before the split.

**Acceptance scenarios**:

1. **Given** an audio file that the engine accepted before the split, **When** it is added as a take, **Then** the take is stored, analysed and reported with results identical to those from before the split.
2. **Given** a video file, or a file with several audio tracks, **When** it is added, **Then** the track used and the reason are recorded and shown.
3. **Given** a file that cannot be decoded, has no audio track, exceeds the size or duration limit, is not a regular file, or changes while it is being copied, **When** it is added, **Then** it is rejected with a specific reason and the take stays incomplete.
4. **Given** a take that was analysed before, **When** the same file is analysed again, **Then** the result is identical, and the record still states which decoder version produced the audio.

### User Story 2 - Analyse audio that never came from a file (Priority: P2)

A developer supplies audio from any audio source, such as a synthetic tone or a sample buffer held in memory, and runs it through the engine.
No media file, codec or multimedia library is involved on the engine's side.

Analysis tests and tools need no encoded fixtures or system libraries, and the engine builds on a machine that has none.

**Independent test**: build and test the engine with no multimedia library present, feeding it an in-memory source that generates a known tone.
The take is analysed and the result matches the tone's known pitch and timing.

**Acceptance scenarios**:

1. **Given** an in-memory audio source producing a known tone, **When** it is added as a take, **Then** the engine stores and analyses it without any file or codec being involved.
2. **Given** the engine's dependency list, **When** it is inspected, **Then** it names no multimedia library.
3. **Given** a source whose stream ends early or fails part-way, **When** its take is analysed, **Then** the analysis ends as not analysable with a specific reason, and no partial analysis is kept.

### User Story 3 - Recording can be added later without changing the engine (Priority: P3)

Recording from the computer's audio input is added by supplying a capture backend for each platform and nothing else.
The capture interface and the way a capture-based source plugs into the audio source API are fixed here.
The only real backend is PipeWire on Linux, and the application uses it only through `Recording`.

**Independent test**: register a test-only stand-in capture backend that delivers a known tone, and use it as the audio source for a take, with no change to the engine and no audio device.
Then ask for the real capture source on a build that has no backend and confirm it reports that capture is unavailable.
On Linux, capture a known tone from a virtual input of a private PipeWire server and check that it reaches the engine as a take.

**Acceptance scenarios**:

1. **Given** a stand-in capture backend, **When** it is used as an audio source, **Then** its stream reaches the engine through the same path as a file's stream.
2. **Given** a platform with no capture backend, **When** a client asks for the capture source, **Then** it is told plainly that capture is not available, and no audio device is opened.
3. **Given** the application, **When** it runs, **Then** it opens an audio input device only while the player has asked to record.
4. **Given** Linux with a reachable PipeWire server that has an input, **When** a client asks for the native capture source, **Then** it receives an idle source and no input stream has been opened; and **When** a capture is begun and ended, **Then** the stream reaches the engine in the seam format.
5. **Given** Linux where PipeWire is not running, or has no input, **When** a client asks for the native capture source, **Then** it is told which of the two is missing, before any recording starts.
6. **Given** a capture on the PipeWire backend, **When** the input disappears or is blocked, **Then** the capture fails with a specific reason, and the source never yields an analysable take.
   The samples received before the failure may leave only as a saved file (see `Recording`), and a take made from that file is a normal file take.

## Edge cases

- A file is still being written, or changes while the copy is being made: the copy is refused.
- A video file has no audio track, or a file has several audio tracks: the outcome and the stated reason are those of the take-media rules in [001-headless-backend](../001-headless-backend/spec.md).
- A file is empty, shorter than the analysable minimum, or silent: the take is kept and reported as not analysable.
- A stream ends before its announced length, or fails part-way: the analysis ends as not analysable with a specific reason, and nothing partial is kept.
- A source's audio format differs from the seam format (other sample rate, stereo, other sample type): the IO module converts it, so the engine never sees the difference.
  The one converter takes a target rate: the seam rate for every source the engine reads, 48 kHz for a recording that is to be saved.
- The audio format changes in the middle of a source: the IO module converts every part to the seam format, or, if it cannot, fails with a specific reason rather than yielding mixed content.
- A very long recording is handled as a stream, within the size and duration limits, without a second full copy in memory beyond what analysis already needs.
- A stored copy was deleted or altered since it was added: re-analysis fails with a specific reason and earlier results are kept.
- A capture device disappears or is blocked by the system: the source reports a specific failure, and a failed capture never yields an analysable take.
  Its samples may leave only as a saved file through `Recording`.
- Capture is requested on a platform with no backend: capture is reported as unavailable, and file-based sources keep working.
- Capture is requested on Linux, but PipeWire is not running or has no input: capture is reported as unavailable with a message naming which, before any recording starts, and file-based sources keep working.

## Requirements

### Functional requirements

**Ownership and the seam**

- **FR-001**: All reading, copying, inspecting and decoding of take media MUST be done by the IO module.
  The engine MUST NOT open take media files itself.
  Scores, sidecars and take records are not media and stay in the engine.
- **FR-002**: The IO module MUST be the only part of Hindsight that depends on a multimedia library.
  Neither the engine nor the command-line tool nor a future GUI may depend on one directly.
- **FR-003**: At the seam, the IO module MUST deliver audio to the engine as one generic stream of audio samples in a single fixed format (single channel, floating-point samples, fixed sample rate), whatever the source's container, codec, sample rate, channel layout or origin.
  The IO module performs every conversion to that format, capture included, and the engine MUST NOT convert audio.
  The engine MUST NOT receive, and MUST NOT need, any container- or codec-specific information.
  The one converter takes a target rate: the seam rate for everything the engine reads, and 48 kHz for a recording that is to be saved.
- **FR-004**: The seam format MUST be fully documented (sample type, rate, channel layout, byte order), and a stream MUST be checkable against it, so that a source that is not the IO module's own (FR-010) can be verified to conform.
- **FR-005**: Whatever is needed to keep results reproducible (such as the version of the decoder that produced the audio) MUST travel with the stream, so that the engine can record it with each analysis.

**The audio source API**

- **FR-006**: The IO module MUST provide one audio source API through which the engine obtains audio, regardless of where it comes from.
  The engine's operation for adding a take MUST accept an audio source chosen by the client, instead of a file path.
  The engine MUST depend only on the audio source API's interface, never on the IO module's multimedia-dependent parts.
  The command-line tool and the GUI create the file source and pass it to the engine.
- **FR-007**: The API MUST let a client obtain, for a source, a description of what the source offers before reading any audio (for a file: container, duration, whether it has video, the audio tracks found, and which one is used and why).
- **FR-008**: The API MUST let a client read the source's audio as a stream and MUST report end of stream and failures distinctly, each with a specific reason in plain words.
- **FR-009**: The API MUST apply the size and duration limits, and MUST reject sources over a limit before an unbounded amount of audio has been read.
- **FR-010**: The API MUST be implementable by a source that is not the IO module's own, such as a test source held in memory, with no multimedia library involved.

**File-based source**

- **FR-011**: The IO module MUST provide a file-based implementation of the audio source API for finished audio and video files.
- **FR-012**: The file-based source MUST keep every behaviour that the engine had for take media before the split.
  This includes the verified read-only copy with its checksum, the stability check against files that change while being copied, the audio-track choice and its stated reason, video handling that uses only the audio, acceptance of lossy formats, and the specific rejection reasons.
- **FR-013**: The file-based source MUST read only the player's files and MUST NOT modify, rename, move or delete them.
- **FR-014**: The file-based source MUST open files only as local files, never as network locations.

**Capture interface (an interface only)**

- **FR-015**: The IO module MUST define an operating-system audio capture interface that a platform-specific backend implements, with the platform backends selected per platform.
- **FR-016**: The audio source API MUST be able to wrap a capture backend so that capture is just another audio source, with no change to the engine and no change to the seam format.
- **FR-017**: Only the `Recording` type asks for capture, and only the desktop app uses `Recording`.
  The engine and the command-line tool never ask for capture, and no client opens an audio input device except while the player has asked to record.
  On a platform with no capture backend, asking for capture MUST report that it is unavailable on this build.
- **FR-025**: On Linux, the IO module MUST include a PipeWire capture backend in every build, without a build option, and the native backend selection MUST return it there.
  It implements the capture interface of FR-015 and nothing else.
- **FR-026**: The PipeWire backend MUST be verifiable in two ways.
  Its conversion and error handling MUST be covered by tests that need no PipeWire server.
  A further test MUST capture a known tone from a virtual input on a real PipeWire server that the test starts privately, so that the machine's own audio input is never opened.
  It MUST skip with a clear message when PipeWire's server programs are not installed, so machines without them still pass.
- **FR-027**: When a client asks for the native capture source on Linux, the PipeWire backend MUST check, before any recording starts, that a PipeWire server is reachable and has an input.
  If not, the request MUST fail as `Unavailable` with a plain message that says which is missing ("PipeWire is not running" or "no audio input found").
  The check connects to the server and lists inputs, and MUST NOT open an input stream.
  The answer is advisory: a device that disappears or is blocked before or during a recording is `StreamFailed`, as for any backend.
- **FR-018**: The capture interface MUST be exercisable by a test-only stand-in backend, so that the path from a capturing source to the engine is covered by tests without hardware.
- **FR-019**: The capture interface and its use in the audio source API MUST keep the rule that nothing derived from a performance is available while the take is being captured.
  The stream of a source that is still capturing MUST be usable only for recording the take, and analysis MUST start only after the take has ended.

**Behaviour and verification**

- **FR-020**: The player-visible behaviour of adding a take MUST be the same as before the split: the same take records, states, rejection reasons, analyses and reports for the same inputs.
  The engine's operation for adding a take is the one FR-006 requires, and the engine API contract says so.
- **FR-021**: The engine's analysis tests, and the media tests of the IO module, MUST pass, and the engine's tests MUST run without a multimedia library.
- **FR-022**: Analysis stages MUST stay deterministic for identical inputs across the seam, as the constitution requires.
- **FR-023**: A stored take MUST keep the verified copy of its original file, and MUST NOT store decoded samples.
  Re-analysing a stored take MUST obtain its audio from an audio source over that stored copy, which the client supplies at attach time (FR-006) and the engine identifies by take.
  The decoder version recorded with the new analysis MUST be the one used for it.
- **FR-024**: When the stored copy is missing or no longer matches its recorded checksum, re-analysis MUST fail with a specific reason and MUST NOT alter the stored take or its earlier analyses.

### Key entities

- **Audio source**: anything that can supply the audio of one take.
  It describes itself before it is read, then yields audio samples as a stream.
  Examples are a finished file, an in-memory test source, and (later) a live capture.
- **Audio stream**: the ordered samples of one source in the seam format, with an end, or a failure with a reason.
  It carries the information needed to reproduce the result later (such as the decoder version) and, for sources that know their exact length, that length.
- **Source description**: what a source tells a client before it is read: kind, label, container, duration, number and choice of audio tracks and the reason for the choice, and the stored copy (path, size, checksum) if the source keeps one.
- **File source**: the audio source for a finished audio or video file.
  It owns the copy of the file, its checksum and the decoding, and serves one take.
- **Capture backend**: the platform-specific part that talks to the operating system's audio input.
  One per platform, all behind the same interface.
  Only PipeWire on Linux exists.
- **Capture source**: an audio source built on a capture backend.
  It records one take and exists only on platforms that have a backend.
- **Recording**: the one thing a client uses to record.
  It owns a capture backend, keeps the samples at 48 kHz in memory and, on request, saves them as an Opus file.
  It gives out no sample, level, length or count, so the silence rule holds for the client by construction.

## The contract

The Rust signatures and the rustdoc of `hindsight-audio` and `hindsight-io` are the reference.
The behaviour a client or a source author relies on is as follows.
How the engine handles an attached source is in [engine-api.md](../001-headless-backend/contracts/engine-api.md), and the JSON of `MediaInfo` is in [hindsight-types.schema.json](../001-headless-backend/contracts/hindsight-types.schema.json).

### The seam format

| | |
|---|---|
| Channels | 1 (mono) |
| Sample type | IEEE-754 binary32 (`f32`), nominal range −1.0 to 1.0, finite |
| Sample rate | 22 050 Hz |
| Byte order | Native-endian in memory. Little-endian if samples are ever serialised. |
| Chunks | Non-empty slices of any size. Their concatenation is the stream. |

The engine compares a stream's reported format with this one when it opens the stream, and checks every chunk (non-empty, finite).
`verify_stream` runs the same checks, and the announced length, for source authors and tests.

### Audio source operations

- **Prepare**: inspects the source and, if it keeps a copy, makes it at the path the engine names.
  It receives the size and duration limits, reads no audio, and is called once per take before the take is complete.
- **Open**: returns a new stream from the start.
  The engine calls it from its analysis worker, once per analysis, and only for a complete take.
  Every open of the same source yields the same samples for the same decoder version.
- **Decoder version**: the label that the source's streams report.
  The engine shows it on a queued analysis and replaces it with the stream's own once opened.
- **Read**: returns the next non-empty chunk, or the end.
  After a failure the stream is finished.

A source converts to the seam format itself, refuses over-limit input before reading an unbounded amount, and names the offending input in plain words in every error.
The engine enforces the limits again whatever the source does.

### Errors

Every source failure has a kind and a plain message.
The engine maps the kind to an error when attaching, and to an ending when the failure happens during analysis.
File failures keep the categories and wording they had before the split.

| Kind | Raised by | Error at attach | Ending of an analysis |
|---|---|---|---|
| `InvalidPath` | file prepare | `invalid_path` | `not_analysable`, `source_failed` |
| `TooLarge` | file prepare | `too_large` | `not_analysable`, `source_failed` |
| `TooLong` | file prepare, engine guard | `too_long` | `not_analysable`, `too_long` |
| `SourceChanged` | file prepare | `source_changed` | `not_analysable`, `source_failed` |
| `Interrupted` | file prepare | `interrupted` | `not_analysable`, `source_failed` |
| `UndecodableMedia` | file prepare, open, read | `undecodable_media` | `not_analysable`, `decode_error` |
| `NoAudioTrack` | file prepare | `no_audio_track` | `not_analysable`, `source_failed` |
| `StreamFailed` | capture start, any read | `interrupted` | `not_analysable`, `source_failed` |
| `StreamEndedEarly` | engine length check, sources | `internal` | `not_analysable`, `source_failed` |
| `FormatMismatch` | stream checks | `internal` | `not_analysable`, `source_failed` |
| `StoredCopyChanged` | file open | `internal` | `failed`, `stored_copy_changed` |
| `StillCapturing` | capture prepare, open | `source_not_finished` | `failed`, `internal` |
| `Unavailable` | asking for the native capture source | `internal` | `failed`, `internal` |
| `Internal` | any | `internal` | `failed`, `internal` |

The engine opens no stream before a take is complete, so the analysis endings of the attach-only kinds are a fallback.
A failed or early-ended stream leaves the take in place and stores no partial analysis.
A source that promises an exact length (memory sources, later capture) must deliver exactly that many samples; the file source promises none, because container durations are estimates.

### The in-memory source

A source with no I/O for tests and tooling: a tone of given pitch and length, or a given buffer of samples at the seam format.
It can be told to fail at a sample, to end before its announced length, to delay its preparation, or to refuse with a given error.
It reports decoder version `none` and keeps no stored copy.

### The file source

- It is constructed from a path and does no I/O until prepared.
- Prepare makes the verified read-only copy with its checksum, applies the stability check, probes the container, picks the audio track (the default one, else the first) and records why.
- Every open checks that the stored copy exists, is a regular file and has the recorded size and mode.
  Every open after the first also compares the copy's checksum with the recorded one (`StoredCopyChanged` on any mismatch).
- It reports the decoder library versions as the stream's decoder version.
  `decoder_versions()` in `hindsight-io` returns them for clients; the engine's `info` no longer does, and the command-line tool adds them to its `info` and `run` output.
- A test-hooks feature adds a throttled copy, so that concurrency tests can observe a copy in progress.

### The capture interface

- A **backend** (one per platform) starts a **session**, which hands out raw blocks in the device's native format and stops on request.
  Backends know nothing about the seam.
  A device that disappears or is blocked surfaces as `StreamFailed` with a plain message.
- A **capture source** wraps a backend as an audio source and moves through `Idle → Capturing → Ended`, or `Failed`.
  Beginning twice, or ending before beginning, is an `Internal` error with a plain message.
- **Silence (FR-019)**: while `Idle` or `Capturing`, prepare and open fail with `StillCapturing`, and the engine refuses to attach the source (`source_not_finished`).
  The source has no method that returns samples, a level, a length or anything derived from them before `Ended`.
- After `Ended` the source behaves like any other: its stream is in the seam format, produced by the same converter as the file source's.
- A `Failed` capture never yields an analysable take.
- Backends are selected per platform.
  On Linux the native selection is the PipeWire backend (FR-025).
  On Linux, asking for the native capture source first checks the server and its inputs (FR-027) and returns `Unavailable` with a plain message if either is missing.
  On a platform with no backend, it returns `Unavailable` ("audio capture is not available on this build") without opening anything.
  File sources are unaffected.
- **PipeWire backend**:
  - It records the system's default audio input, takes the rate and channels the input has, and converts nothing itself: the one converter does every conversion.
  - Beginning a capture returns once the input is streaming, and fails as `StreamFailed` if it cannot start in a few seconds.
  - Reading returns promptly, possibly with no samples yet, and returns a failure only after the samples received before it.
  - An input that disappears during a capture is `StreamFailed` ("the audio input was disconnected", or the server's own message).
  - It creates only an input stream: no output, monitor, meter or tap, so nothing is played or shown while the player plays (FR-019).
  - Dropping a source that is capturing releases the input.
  - `PIPEWIRE_REMOTE` and `XDG_RUNTIME_DIR` select the server, as for any PipeWire client; tests rely on that to use a private server.
- A live source cannot be re-opened.
  A capture ends by writing a file, and the take is then attached through a file source over that file.
- **Recording**: the facade through which a client records: `native` (probes the audio server, opens no input) or `with_backend` (for tests and tools) with an optional duration limit, then `start`, `stop`, `state`, `save_to` and `discard`.
  - One recording is in one state: idle, recording, stopped (by the player or by reaching the limit), failed (the input was lost or blocked, with whether any audio was captured and the reason), saving, saved or discarded.
    A client sees a recording that stopped by itself (limit or lost input) from `state` without making a call.
  - `start` returns once the input is streaming, in a few seconds at most.
    If the input is missing or blocked it fails as `StreamFailed`, and if the system's FFmpeg cannot write Opus as `Unavailable`; in both cases the recording stays idle and no input was opened.
  - With a limit of n seconds the recording stops by itself within one block of the nth second, and the saved file never holds more than n seconds.
  - If the input is lost after samples were captured, the recording is failed with audio, and `save_to` writes exactly those samples.
  - `save_to` accepts a path once, from stopped or failed-with-audio, and runs on the calling thread.
    A write failure returns the reason and leaves the state and the samples as they were, so another place can be tried.
    While it runs, `discard` and a second `save_to` are refused.
  - `discard` drops the samples from any state except recording.
    Dropping a recording releases the input.
  - A saved file, read back through a file source, has the recording's length within one Opus frame, its tuning within 3 cents of the unencoded samples and every onset within one analysis frame, with the first onset not moved.
    The file is lossy, so there is no equality.
  - It uses the same backend and session as a capture source and the same converter, with a target rate of 48 kHz in place of the seam rate.
  - Its states and every value it returns carry nothing derived from the audio (FR-019): the elapsed time a player sees is the client's own clock.
  - Its samples leave only through `save_to`, which writes a mono 48 kHz Opus file with FFmpeg.
    A recording that failed after capturing samples may save those samples.
    A capture source that failed still never yields an analysable take: the file is a new, finished source.
  - It refuses to start, before any input is opened, if the linked FFmpeg cannot write Opus.
- The test-only stand-in backend produces a tone in a different native format (44.1 kHz stereo).
  Its tests cover: capture then attach and analysis like a file; the `StillCapturing` and `source_not_finished` refusals while capturing; conformance of the converted stream; a mid-capture failure leaving `Failed`; and `Unavailable` from the native selector.

### Engine API 2.0.0

The change to the engine's contract, made first:

- `attach_media(take, path)` is replaced by `attach_source(take, source)`.
  `start_analysis(take)` and every other method keep their signatures.
- `MediaInfo`: `stored_path`, `size_bytes`, `sha256` and `audio_track` are nullable (only a file has them), and `source_path` is the source's label (a path for files).
  The JSON for file sources is unchanged.
- `SystemInfo.decoder` is removed, because the engine cannot know the decoder.
  The command-line tool prints a `decoder` object itself, so its output is unchanged.
- New error `source_not_finished`.
  New analysis reason codes `source_failed` and `stored_copy_changed`.
  Existing codes are unchanged, including `decode_error`.
- The command-line commands, options, output and exit codes are unchanged.

## Success criteria

- **SC-001**: For every media fixture in the test set, the take records, rejection reasons, analyses and reports are identical to those recorded before the split (100% of fixtures, no numeric difference).
- **SC-002**: The list of libraries the engine depends on contains no multimedia library, and the engine builds and passes its tests on a machine that has none installed.
- **SC-003**: A developer can analyse a synthetic tone as a take without creating or decoding any media file, and 100% of the engine's analysis-level tests that need only audio samples do so.
- **SC-004**: A test-only stand-in capture backend feeds a take through the same path as a file, and doing so requires no change to the engine's code.
- **SC-005**: On a platform with no capture backend, 100% of requests for capture report that it is unavailable.
  In 100% of runs of the engine, the command-line tool and the GUI, and in all their tests, no audio input device is opened.
- **SC-006**: Adding a take from a file takes no more than 10% longer, and uses no more peak memory, than before the split on the performance fixture (a five-minute take).
  Before the split the median attach took 0.189 s, the analysis 3.285 s and the peak resident memory was 197 568 kB.
  After it the medians were 0.163 s, 2.896 s and 194 948 kB.
- **SC-007**: Every rejection reason that a client could get for a file before the split is still produced, with the same category and wording, in 100% of the rejection tests.
- **SC-008**: Re-analysing a stored take gives the same result as before the split when the same decoder version is used, in 100% of fixtures.
  When the stored copy is missing or altered, 100% of attempts fail with a specific reason and change nothing.
- **SC-009**: On a machine with PipeWire's server programs installed, a 440 Hz tone captured from a virtual input of a private server through the PipeWire backend arrives at the engine in the seam format with a pitch within 5 Hz of 440 Hz, and the machine's own audio input is never opened.
  The same test skips, not fails, on a machine without those programs.

## Assumptions and constraints

- The IO module is a separate unit of the same single process, called directly through the library API, as the constitution requires.
  There is no separate server, device daemon or inter-process channel.
- Take-media limits (size, duration), the decoder-version record and the checksum behave as specified in [001-headless-backend](../001-headless-backend/spec.md), whose living spec remains the contract for them.
- The command-line tool keeps its behaviour, and the GUI keeps its user-visible behaviour, but both create the file source and pass it to the engine.
- What a capture writes as the stored copy of its take is a file (FR-023 allows no stored samples): `Recording` saves it as Opus, and the take is attached through a file source over it.
  The platforms that get a backend after PipeWire, the device-selection experience and the recording controls are decided by the desktop app's spec.
- The silence rule (Principle I) is structural: FR-019 makes silence part of the capture interface, and `Recording` returns nothing derived from the audio.
- The Flatpak sandbox reaches the audio server through the `filesystem=xdg-run/pipewire-0` permission, which the delivery spec's permission set lists.
  Without it the PipeWire check reports `Unavailable`.

## Out of scope

- Any capture backend other than PipeWire on Linux, any client that uses capture other than through `Recording`, device selection and permission prompts.
- Playback of takes.
- Moving score or take-record storage out of the engine.
- Network sources of audio.
- Changes to the analysis algorithms or to report content.

## Related decisions

- [0003 FFmpeg decodes take media](../../docs/adr/0003-ffmpeg-for-media-decoding.md)
- [0008 In-memory state, private media directory, one analysis worker](../../docs/adr/0008-in-memory-state-with-single-worker.md)
- [0015 The engine reads audio through a source trait in `hindsight-audio`, and `hindsight-io` provides the sources](../../docs/adr/0015-audio-source-seam-and-io-crate.md)
- [0016 The seam is a pull stream of borrowed `f32` slices in one fixed format](../../docs/adr/0016-seam-is-a-pull-stream-of-f32-slices.md)
- [0017 A file source re-hashes its stored copy whenever a take is re-opened](../../docs/adr/0017-stored-copy-is-verified-when-a-take-is-reopened.md)
- [0018 A capture source offers no read access until the capture has ended](../../docs/adr/0018-live-capture-offers-no-read-access-until-it-ends.md)
- [0019 The engine guards every stream, and a failing stream leaves no partial analysis](../../docs/adr/0019-the-engine-guards-every-stream.md)
- [0033 The PipeWire capture backend runs its own loop thread, and selection is a connect-time probe](../../docs/adr/0033-pipewire-backend-runs-its-own-loop-thread.md)
- [0034 A recording is one facade over capture that gives out no audio](../../docs/adr/0034-recording-is-one-facade-over-capture.md)
- [0035 A recording is saved as mono Opus through FFmpeg at 48 kHz](../../docs/adr/0035-recordings-are-saved-as-opus-at-48-khz.md)

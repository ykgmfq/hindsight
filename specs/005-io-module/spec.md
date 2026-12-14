# Feature Specification: IO Module

**Feature Branch**: `005-io-module`

**Created**: 2026-12-14

**Status**: Draft

**Input**: User description: "io-module. takes over all io from core and emits generic audio bytstream at the seam. the only module that depends on a multimedia lib. has an os audio capture interface with platform-specific backends. capture is for later iteration. provides audiosource api which is implemented by a file-based backend and the mentioned os capture"

## Overview

Today the engine (`hindsight-core`) both reads media files and analyses audio, so everything in it is tied to one multimedia library.
This feature separates the two.
A new IO module owns every way audio gets into Hindsight: it copies, inspects and decodes the player's recordings, and it hands the engine nothing but a plain, source-independent stream of audio samples.
The engine no longer knows what a container, codec or audio device is.

The module offers one **audio source** API.
This feature delivers one implementation of it, which reads finished audio and video files.
It also delivers the interface that a future operating-system capture implementation will fill in, with one backend per platform.
Capture itself is a later iteration.

The visible product does not change: the player adds the same files and gets the same reports.
What changes is where the line sits, so that the analysis can be built, tested and reasoned about without any multimedia library, and so that recording inside the app can be added later without touching the analysis.

## Clarifications

### Session 2026-12-14

- Q: Does "all IO from core" mean only audio and media IO, or also score, sidecar and take-record file access? → A: Audio and media IO only (copy, probe, decode). Scores, sidecars and take records stay in the engine.
- Q: Does the seam carry the source's native audio format, or one fixed analysis format? → A: One fixed seam format, the analysis format the engine uses today (single channel, floating-point samples at a fixed rate). The IO module converts every source to it, capture included. The engine never converts.
- Q: Does the engine's add-take call keep taking a file path, or does the client pass in an audio source? → A: The client passes in an audio source. The engine depends only on the audio-source interface, and the command-line tool and the GUI create the file source.
- Q: Where does re-analysis of a stored take get its audio? → A: From the stored verified copy of the original file, as today. The take does not store decoded samples, and the file source re-reads the stored copy on request. The decoder version recorded is the one used for that analysis.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Adding a take from a file works exactly as before (Priority: P1)

A player (or a script using the command-line tool) adds an audio or video file as a take.
The IO module copies and inspects the file, picks the audio track, decodes it, and hands the engine a stream of audio samples.
The engine analyses that stream and produces the same take, the same analysis and the same report as before the split.

**Why this priority**: The split is only worth doing if nothing the player relies on is lost.
Every later step (testing without media files, capture) depends on this seam being right.

**Independent Test**: Add every existing media fixture (audio, video, multi-track, unusable files) as a take before and after the split, and compare the stored take records, rejection reasons, analyses and reports.

**Acceptance Scenarios**:

1. **Given** an audio file that was accepted before the split, **When** it is added as a take, **Then** the take is stored, analysed and reported with results identical to those from before the split.
2. **Given** a video file, or a file with several audio tracks, **When** it is added, **Then** the track used and the reason are recorded and shown as before.
3. **Given** a file that cannot be decoded, has no audio track, exceeds the size or duration limit, is not a regular file, or changes while it is being copied, **When** it is added, **Then** it is rejected with the same specific reason as before and the take stays incomplete.
4. **Given** a take that was analysed before the split, **When** the same file is analysed again, **Then** the result is identical, and the record still states which decoder version produced the audio.

---

### User Story 2 - Analyse audio that never came from a file (Priority: P2)

A developer working on the analysis supplies audio from any audio source, such as a synthetic tone or a sample buffer held in memory, and runs it through the engine.
No media file, codec or multimedia library is involved on the engine's side.

**Why this priority**: This is the payoff of the seam for everyday work.
Analysis tests and tools no longer need encoded fixtures or system libraries, and the engine can be built on a machine that has none.

**Independent Test**: Build and test the engine with no multimedia library present, feeding it an in-memory source that generates a known tone.
The take is analysed and the result matches the tone's known pitch and timing.

**Acceptance Scenarios**:

1. **Given** an in-memory audio source producing a known tone, **When** it is added as a take, **Then** the engine stores and analyses it without any file or codec being involved.
2. **Given** the engine's dependency list, **When** it is inspected, **Then** it names no multimedia library.
3. **Given** a source whose stream ends early or fails part-way, **When** it is added as a take, **Then** the take is rejected with a specific reason and no partial analysis is kept.

---

### User Story 3 - Recording can be added later without changing the engine (Priority: P3)

A later feature adds recording from the computer's audio input.
That feature supplies a capture backend for each platform and nothing else.
This iteration makes it possible by defining the capture interface and the way a capture-based source plugs into the same audio source API.
No real capture backend is delivered here.

**Why this priority**: Capture is explicitly deferred.
What is needed now is only that the shape is fixed, so that the engine does not have to change when capture arrives.

**Independent Test**: Register a test-only stand-in for a capture backend that delivers a known tone.
Use it as the audio source for a take, with no change to the engine and no real audio device.
Then ask for the real capture source on a build that has no backend and confirm it reports that capture is unavailable.

**Acceptance Scenarios**:

1. **Given** a stand-in capture backend, **When** it is used as an audio source, **Then** its stream reaches the engine through the same path as a file's stream.
2. **Given** a platform with no capture backend, **When** a client asks for the capture source, **Then** it is told plainly that capture is not available, and no audio device is opened.
3. **Given** this feature as delivered, **When** the application runs, **Then** it never opens an audio input device.

---

### Edge Cases

- A file is still being written, or changes while the copy is being made: the copy is refused, as before.
- A video file has no audio track, or a file has several audio tracks: the outcome and the stated reason are those of the existing take-media rules.
- A file is empty, shorter than the analysable minimum, or silent: the take is kept and reported as not analysable, as before.
- A stream ends before its announced length, or fails part-way: the take fails with a specific reason and nothing partial is analysed.
- A source's audio format differs from the seam format (other sample rate, stereo, other sample type): the IO module converts it, so the engine never sees the difference.
- The audio format changes in the middle of a source: the IO module converts every part to the seam format, or, if it cannot, the take is rejected with a specific reason rather than analysed with mixed content.
- A very long recording: it is handled as a stream, within the existing size and duration limits, without needing a second full copy in memory beyond what analysis already requires.
- A stored copy was deleted or altered since it was added: re-analysis fails with a specific reason and earlier results are kept.
- A capture device disappears or is blocked by the system (future capture): the source reports a specific failure, and a failed capture never yields an analysable take.
- Capture is requested on a platform with no backend: capture is reported as unavailable, and file-based sources keep working.

## Requirements *(mandatory)*

### Functional Requirements

**Ownership and the seam**

- **FR-001**: All reading, copying, inspecting and decoding of take media MUST be done by the IO module.
  The engine MUST NOT open take media files itself.
- **FR-002**: The IO module MUST be the only part of Hindsight that depends on a multimedia library.
  Neither the engine nor the command-line tool nor a future GUI may depend on one directly.
- **FR-003**: At the seam, the IO module MUST deliver audio to the engine as one generic stream of audio samples in a single fixed format, the analysis format the engine used before the split (single channel, floating-point samples, fixed sample rate), whatever the source's container, codec, sample rate, channel layout or origin.
  The IO module performs every conversion to that format, and the engine MUST NOT convert audio.
  The engine MUST NOT receive, and MUST NOT need, any container- or codec-specific information.
- **FR-004**: The seam format MUST be fully documented (sample type, rate, channel layout, byte order), and a stream MUST be checkable against it, so that a source that is not the IO module's own (FR-010) can be verified to conform.
- **FR-005**: Whatever is needed to keep results reproducible (such as the version of the decoder that produced the audio) MUST travel with the stream, so that the engine can record it with each analysis.

**The audio source API**

- **FR-006**: The IO module MUST provide one audio source API through which the engine obtains audio, regardless of where it comes from.
  The engine's operation for adding a take MUST accept an audio source chosen by the client, instead of a file path.
  The engine MUST depend only on the audio source API's interface, never on the IO module's multimedia-dependent parts, so that the interface can be built without the multimedia library.
  The command-line tool and the GUI create the file source and pass it to the engine.
- **FR-007**: The API MUST let a client obtain, for a source, a description of what the source offers before reading any audio (for a file: container, duration, whether it has video, the audio tracks found, and which one is used and why).
- **FR-008**: The API MUST let a client read the source's audio as a stream and MUST report end of stream and failures distinctly, each with a specific reason in plain words.
- **FR-009**: The API MUST apply the existing size and duration limits, and MUST reject sources over a limit before an unbounded amount of audio has been read.
- **FR-010**: The API MUST be implementable by a source that is not the IO module's own, such as a test source held in memory, with no multimedia library involved.

**File-based source**

- **FR-011**: The IO module MUST provide a file-based implementation of the audio source API for finished audio and video files.
- **FR-012**: The file-based source MUST keep every behaviour that the engine had for take media before the split.
  This includes the verified read-only copy with its checksum, the stability check against files that change while being copied, the audio-track choice and its stated reason, video handling that uses only the audio, acceptance of lossy formats, and the specific rejection reasons.
- **FR-013**: The file-based source MUST read only the player's files and MUST NOT modify, rename, move or delete them.
- **FR-014**: The file-based source MUST open files only as local files, never as network locations.

**Capture interface (delivered as an interface only)**

- **FR-015**: The IO module MUST define an operating-system audio capture interface that a platform-specific backend implements, with the platform backends selected per platform.
- **FR-016**: The audio source API MUST be able to wrap a capture backend so that capture is just another audio source, with no change to the engine and no change to the seam format.
- **FR-017**: This feature MUST NOT deliver any working capture backend and MUST NOT open any audio input device.
  Asking for capture MUST report that it is unavailable on this build.
- **FR-018**: The capture interface MUST be exercisable by a test-only stand-in backend, so that the path from a capturing source to the engine is covered by tests without hardware.
- **FR-019**: The capture interface and its use in the audio source API MUST keep the rule that nothing derived from a performance is available while the take is being captured.
  The stream of a source that is still capturing MUST be usable only for recording the take, and analysis MUST start only after the take has ended.

**Preserved behaviour and verification**

- **FR-020**: The player-visible behaviour of adding a take MUST be unchanged: the same take records, states, rejection reasons, analyses and reports for the same inputs.
  The engine's operation for adding a take changes as FR-006 requires, and its contract (the engine API document) MUST be updated first to say so.
- **FR-021**: The existing analysis tests, and the existing media tests moved to the IO module, MUST keep passing, and the engine's tests MUST run without a multimedia library.
- **FR-022**: Analysis stages MUST stay deterministic for identical inputs across the seam, as required by the constitution.
- **FR-023**: A stored take MUST keep the verified copy of its original file, as before, and MUST NOT store decoded samples.
  Re-analysing a stored take MUST obtain its audio from an audio source over that stored copy, which the client supplies (FR-006) and the engine identifies.
  The decoder version recorded with the new analysis MUST be the one used for it.
- **FR-024**: When the stored copy is missing or no longer matches its recorded checksum, re-analysis MUST fail with a specific reason and MUST NOT alter the stored take or its earlier analyses.

### Key Entities

- **Audio source**: Anything that can supply the audio of one take.
  Describes itself before it is read, then yields audio samples as a stream.
  Examples are a finished file, an in-memory test source, and (later) a live capture.
- **Audio stream**: The ordered samples of one source in the seam format, with an end, or a failure with a reason.
  It carries the information needed to reproduce the result later (such as the decoder version).
- **Source description**: What a source tells a client before it is read: kind, duration, number and choice of audio tracks and the reason for the choice, and the limits that apply.
- **File source**: The audio source for a finished audio or video file.
  Owns the copy of the file, its checksum and the decoding.
- **Capture backend**: The platform-specific part that talks to the operating system's audio input.
  One per platform, all behind the same interface.
  None is delivered in this iteration.
- **Capture source**: An audio source built on a capture backend.
  Records one take, and is available only on platforms that have a backend.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every media fixture in the existing test set, the take records, rejection reasons, analyses and reports after the split are identical to those from before it (100% of fixtures, no numeric difference).
- **SC-002**: The list of libraries the engine depends on contains no multimedia library, and the engine builds and passes its tests on a machine that has none installed.
- **SC-003**: A developer can analyse a synthetic tone as a take without creating or decoding any media file, and 100% of the engine's analysis-level tests that need only audio samples do so.
- **SC-004**: A test-only stand-in capture backend feeds a take through the same path as a file, and doing so requires no change to the engine's code.
- **SC-005**: On a build with no capture backend, 100% of requests for capture report that it is unavailable, and in 100% of test runs no audio input device is opened.
- **SC-006**: Adding a take from a file takes no more than 10% longer, and uses no more peak memory, than before the split on the existing performance fixtures.
- **SC-007**: Every rejection reason that a client could get for a file before the split is still produced, with the same category and wording, in 100% of the existing rejection tests.
- **SC-008**: Re-analysing a stored take after the split gives the same result as before it, when the same decoder version is used, in 100% of fixtures. When the stored copy is missing or altered, 100% of attempts fail with a specific reason and change nothing.

## Assumptions

- "All IO from core" means all audio and media IO: copying, inspecting and decoding take media (clarified, see Clarifications).
  Reading scores and sidecars, and keeping take records, stays in the engine because it involves no multimedia library and no audio.
- The seam format is the one the analysis already works on, a single channel of floating-point samples at a fixed rate (clarified, see Clarifications).
  The IO module converts, so the engine sees one format only.
- The IO module is a separate unit of the same single process, called directly through the library API, as the constitution requires (single full-stack process, in-process communication).
  There is no separate server, device daemon or inter-process channel.
- A new IO unit and the dependency boundary justify themselves under Principle V because they remove the multimedia dependency from the engine and make the seam testable.
  The plan records this.
- Take-media limits (size, duration), the decoder-version record and the checksum behave as specified in 001-headless-backend, and its living spec remains the contract for them.
- The engine's add-take operation changes from a file path to an audio source (clarified, see Clarifications).
  The command-line tool keeps its command-line behaviour, and the GUI (002-desktop-app) keeps its user-visible behaviour, but both now create the file source and pass it to the engine.
  Their call sites change and their screens do not.
- What a capture writes as the stored copy of its take (a file, since FR-023 allows no stored samples) is decided in the later capture feature.
- The capture interface in this iteration is a contract and a stand-in for tests only.
  Which platforms get a backend first, the device-selection experience and the recording controls are decided in the later capture feature.

### Out of scope

- Any working operating-system capture backend, device selection, recording controls or permission prompts.
- Playback of takes.
- Moving score or take-record storage out of the engine.
- Network sources of audio.
- Changes to the analysis algorithms or to report content.

## Constitution check

- **Principle I (silence while playing)**: This feature adds no capture and no feedback.
  For the later capture, FR-019 makes silence part of the interface: a live stream serves recording only, and analysis starts after the take has ended.
- **Principle II (offline, deterministic analysis)**: FR-005 and FR-022 keep the decoder record and determinism across the seam.
- **Principle V (local-first, simple)**: No network source is added (FR-014), and the new boundary is justified in the Assumptions.
- **Technical constraints**: Compiled code, one process and direct calls are kept, so this feature meets them.

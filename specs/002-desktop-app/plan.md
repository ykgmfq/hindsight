# Implementation Plan: Record and save a take (extension of the desktop app)

**Branch**: `002-desktop-app` (work is done on `main` for now) | **Date**: 2026-12-19 | **Spec**: [spec.md](spec.md)

**Input**: The five clarifications of 2026-12-19 and FR-040 of the living spec, plus the delivered [IO module](../005-io-module/spec.md), which already ships a PipeWire capture backend that no client uses.

## Summary

The player presses **Record** on the Score view, plays, presses **Stop**, and saves the recording as an audio file at a place they choose.
The saved file is then added as a take through the existing file path (`FileSource`), so analysis, reports, limits and error wording are unchanged.

The work is in three places and touches no engine code:

1. **`hindsight-io`** gets a small public type, `Recording`, that wraps the existing `CaptureSource` and offers only what the app may use: start, stop, state, save to a path, discard.
   It has no accessor for samples, levels or lengths, so silence while playing stays structural (ADR 0018).
   `Recording` reuses the capture backend and the one converter, but converts to 48 kHz mono, not to the engine's 22 050 Hz: the engine decodes the saved file to its own rate afterwards, like any file, so the file keeps what the microphone gave.
   Two changes to the shared recorder loop are needed: a duration limit that stops it by itself, and keeping the samples captured before a device failure so they can be saved.
   An Opus writer on FFmpeg (libavcodec's `libopus` encoder and the Ogg Opus muxer, both already behind the `codec` and `format` features) saves them as a mono `.opus` file at 48 kHz.
2. **`hindsight-app`** gets a recording bar and a recording page, a Record action, a "Discard this recording?" dialog, and recording as a kind of work that FR-027's quit warning counts.
3. **Packaging** gets the audio-server permission that [ADR 0033](../../docs/adr/0033-pipewire-backend-runs-its-own-loop-thread.md) says the recording feature must add.

## Technical Context

**Language/Version**: Rust (workspace toolchain in `rust-toolchain.toml`)

**Primary Dependencies**: existing only: GTK 4 and libadwaita for the UI, `pipewire` and FFmpeg inside `hindsight-io`. No new crate and no new Cargo feature: `ffmpeg-next` already exposes the encoder and the muxer. It needs the system FFmpeg to include the libopus encoder and the Ogg Opus muxer (research R2 and R10).

**Storage**: the saved audio file at the player's chosen place. Takes, ratings and reports stay in memory (FR-027).

**Testing**: `cargo test` per package in the container (see memory notes); `hindsight-io` tests with the stand-in backend and the private PipeWire server; app presentation tests; UI tests in the private headless compositor ([ADR 0024](../../docs/adr/0024-ui-tests-run-in-a-private-headless-compositor.md)) with a stand-in backend injected; the Flatpak sandbox check.

**Target Platform**: GNOME 47+ on Linux, x86_64 and aarch64, sandboxed Flatpak.

**Project Type**: desktop app over a library engine, one process.

**Performance Goals**: pressing Record starts streaming within the backend's 5 s start limit, normally well under 1 s. Stop to save chooser under 1 s for a 30-minute recording; encoding a 30-minute recording is expected to take well under a minute on a typical laptop and is to be measured (quickstart), with the window responsive meanwhile. Interactions stay under 100 ms while recording (SC-004).

**Constraints**: nothing derived from the audio is visible or sound while recording (FR-003); a 30-minute recording is about 346 MB of samples (mono float at 48 kHz) held in memory until saved or discarded, which is the largest allocation of the app and is accepted for a 30-minute limit; the saved file is lossy (Opus), about 22 MB for 30 minutes at the chosen bitrate.

**Scale/Scope**: one recording at a time; at most the engine's default limit of 30 minutes.

## Constitution Check

*GATE: passes before research and after design.*

| Principle | Result |
|---|---|
| I. Silence While Playing | **Pass, with structural enforcement.** The app uses only `Recording`, which returns no sample, level, length or any value derived from them. The elapsed time on the bar is the wall clock since Record returned, not audio. No engine call is made for the recording until the saved file is added as a take. `deps_audit` keeps forbidding `CaptureSource` and `capture::` in app sources and gains a rule for the new type's surface (see [contract](contracts/recording-api.md)). |
| II. Offline analysis | Pass. Unchanged: the take is analysed after it is complete, from a file. |
| III. Context-aware reference | Not affected. |
| IV. Aggregated reports | Not affected. |
| V. Local-first, private, simple | **Pass.** Audio stays on the machine. No new dependency. One new public type instead of exposing the capture interface to the app. The saved file is the one new thing that outlives the session, and the player chose its place. |
| VI. Provenance and review status | Not affected: recordings are takes, not scores. |
| Technical constraints | Compiled code, one process, in-process calls: pass. |

No violation, so there is no Complexity Tracking table.

## Decisions (details in [research.md](research.md))

- **D1**: The app uses a purpose-built `hindsight_io::Recording`, not `CaptureSource`.
- **D2**: The recording is captured and saved at 48 kHz, as mono Opus in an Ogg file (`.opus`) written with FFmpeg; the analysis still runs at 22 050 Hz, after the engine decodes the saved file.
- **D3**: A recording is kept in memory until saved or discarded; there is no temporary file. Encoding runs on a worker thread while the window shows "Saving".
- **D4**: The limit and the partial capture are handled inside `hindsight-io`.
- **D5**: The elapsed time is wall-clock, and the app polls state with one timer.
- **D6**: The recording bar is a bottom bar of the Score view; the narrow layout swaps the page.
- **D7**: The saved file is added through the existing `add_takes_paths`.
- **D8**: The Flatpak gets `--filesystem=xdg-run/pipewire-0` (checked on this machine, R6), and a build check keeps proving that the runtime's FFmpeg can write Opus (R10).

## Project Structure

### Documentation (this feature)

```text
specs/002-desktop-app/
├── spec.md              # living spec, clarified
├── plan.md              # this file
├── research.md          # decisions and alternatives
├── data-model.md        # recording states and what each owns
├── quickstart.md        # how to see it working
└── contracts/
    └── recording-api.md # the Recording type and the app's recording behaviour
```

### Source code

```text
crates/hindsight-io/
├── src/
│   ├── lib.rs                    # export Recording, RecordingState, RecordingOutcome
│   ├── recording.rs              # NEW: the facade over CaptureSource
│   ├── opus.rs                   # NEW: Opus/Ogg writer on FFmpeg, and the encoder availability check
│   ├── convert.rs                # the one converter gets a target rate
│   └── capture/mod.rs            # recorder loop: target rate, limit, partial samples on failure
└── tests/
    ├── recording.rs              # NEW: stand-in backend, limit, failure, save, round-trip
    └── capture_pipewire.rs       # extended: Recording over the private server

crates/hindsight-app/
├── src/
│   ├── session.rs                # recording state, save, hand-over to add_takes
│   ├── present/recording.rs      # NEW: words, elapsed-time text, outcome sentences
│   ├── present/loss.rs           # a recording counts as lost work
│   └── ui/
│       ├── recording_bar.rs      # NEW: bar and page
│       ├── score_page.rs         # hosts the bar; narrow layout swaps to the page
│       ├── window.rs             # Record, Stop and Discard actions; disable list; quit
│       └── dialogs.rs            # "Discard this recording?"
└── tests/
    ├── deps_audit.rs             # forbids the capture API, allows only Recording
    ├── present/recording.rs      # NEW
    └── ui/recording.rs           # NEW: stand-in backend injected

packaging/flatpak/                # manifest and permissions.expected: the PipeWire socket
```

**Structure Decision**: the capture machinery stays in `hindsight-io`, which is the only crate allowed to touch audio devices. The app depends on one small type there, and everything about the screen goes in the files the app already uses for such things.

## Documents to amend before the code

The IO module spec says to change it first ([005-io-module](../005-io-module/spec.md)).
These statements become wrong and need amending as the first tasks:

- 005 and ADR 0016: the one converter now has a target rate (the engine's seam rate for a capture source, 48 kHz for a recording); the seam itself and every file or in-memory source are unchanged.
- 005: "No client uses capture yet", FR-017 ("no client asks for capture"), the out-of-scope line, and the rule that a failed capture never yields an analysable take (it stays true for the source; a failed capture's samples may now leave only as a saved file, and a take from that file is a normal file take).
- 006-delivery: FR-007 and the permission set (audio server added), the line that the bundle "decodes the audio only" (it now also encodes Opus, which is royalty-free), and a new `encode` build check next to `decode`.
- 002: FR-014 said the app never writes the player's recording files. The app now writes one file, once, at save (done in this planning step).
- The ADRs of the feature: one for the `Recording` facade and one for saving as Opus through FFmpeg, written at wrap-up. ADR 0003 ("FFmpeg decodes take media") gets a note that the IO module now also encodes.

## Risks

- **Lossy copy**: the take is analysed from the Opus file, not from the samples the player played. At a music bitrate Opus keeps pitch and timing well inside the engine's thresholds, but that is checked by a test (research R2), not assumed. Analysis sees the file at 22 050 Hz like any file, but the saved file itself keeps the 48 kHz mono sound. It is mono and lossy, so a practice recording and not a master.
- **Encoder availability**: the linked FFmpeg must include `libopus` and the Ogg Opus muxer. Both are present in the GNOME 51 runtime the manifest names (checked, research R10); the development container is expected to have them. The `encode` build check keeps it so, and Record refuses up front where it is missing.
- **Sandbox permission**: `--socket=pulseaudio` does not expose the PipeWire socket; `--filesystem=xdg-run/pipewire-0` does, and a native client then lists the inputs (R6, checked in a GNOME 51 runtime on this machine). It is a narrow grant of one socket, but it appears as a `filesystem` entry in `permissions.expected`, so the delivery spec's wording needs care.
- **Memory**: about 346 MB for 30 minutes (mono float at 48 kHz), twice what the seam rate would need, held from Record until the save ends. Accepted for the limit; holding 16-bit samples instead would halve it and is the first thing to do if it proves too much.

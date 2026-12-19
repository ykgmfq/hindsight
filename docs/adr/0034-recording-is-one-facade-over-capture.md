# 0034. A recording is one facade over capture that gives out no audio

- Status: Accepted
- Date: 2026-12-19
- Feature: 002-desktop-app

## Context
The app now records the player.
[0018](0018-live-capture-offers-no-read-access-until-it-ends.md) made silence structural for a `CaptureSource` by giving it no accessor before `Ended`, but after `Ended` it is an ordinary audio source whose `open` returns samples.
The app needs only to start, stop, save and discard a recording, never to read it.
A client handed a `CaptureSource` could read the performance and show it, and only review would stop that.

## Decision
`hindsight_io::Recording` is the one type a client records with.
Its surface is `native`, `with_backend`, `start`, `stop`, `state`, `save_to` and `discard`, and nothing it returns carries a sample, a level, a length or a count.
The elapsed time a player sees is the app's own wall clock.

- **It sits on the capture interface of 0018**, with the same backend, session and converter.
  The converter's target rate is 48 kHz here and stays the seam rate for a `CaptureSource` ([0016](0016-seam-is-a-pull-stream-of-f32-slices.md)).
- **The samples are held in memory until `save_to` or `discard`.**
  They leave only as an Opus file ([0035](0035-recordings-are-saved-as-opus-at-48-khz.md)), and the take is then a normal file take.
- **The duration limit is the recorder's, not the app's**, so it does not depend on a timer or on the window being responsive.
- **A recording that failed after capturing samples may save them.**
  This is the one exception to "a failed capture yields nothing", and it holds because the samples leave as a file and not as a source.
  A failed `CaptureSource` still never opens.
- **The app's source audit allows `Recording`, `RecordingState` and `StopReason`** and still forbids `CaptureSource`, `CaptureBackend`, `CaptureSession` and `capture::`.
  Tests may use a backend, so a UI test can play a known tone without a device.

## Alternatives considered
- **The app uses `CaptureSource` and never calls `open`**: Principle I would rest on review.
- **The recording lives in `hindsight-core`**: the engine must stay free of devices and encoding ([0015](0015-audio-source-seam-and-io-crate.md)).
- **A temporary file written at Stop**: leaves the performance on disk after a crash, before the player chose to keep it.
- **The app counts time and presses Stop at the limit**: the limit would depend on UI timers.

## Consequences
- Silence while playing is a property of the type, and an audit test keeps `Recording`'s public items free of anything derived from the audio.
- Memory is the cost: about 346 MB for 30 minutes of mono `f32` at 48 kHz, held until the save ends.
  Holding 16-bit samples would halve it.
- A recording is tied to one process: nothing survives a crash.

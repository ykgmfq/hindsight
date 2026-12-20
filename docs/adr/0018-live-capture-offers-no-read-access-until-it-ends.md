# 0018. A capture source offers no read access until the capture has ended

- Status: Accepted
- Date: 2026-12-14
- Feature: 005-io-module

See [0033](0033-pipewire-backend-runs-its-own-loop-thread.md) for the Linux backend, which runs its own loop thread, and for the dependency-audit change that follows from it.
A client now uses capture, but only through `Recording`, which gives out no audio at all ([0034](0034-recording-is-one-facade-over-capture.md)).

## Context
Principle I of the constitution: nothing derived from a performance may be shown, played or computed while the player plays.
Recording from the computer's audio input will be added later, one backend per platform.
This iteration fixes only the shape, so that the engine does not change when capture arrives.
The seam format is one fixed format (ADR 0016), and the device's native format is whatever the hardware offers.

## Decision
The capture interface is two traits and a source.
A `CaptureBackend` (one per platform) starts a `CaptureSession`, which hands out raw blocks in the device's native format and stops on request.
Backends know nothing about the seam.
A `CaptureSource` wraps a backend as an ordinary audio source, converts to the seam format with the same converter as the file source, and moves through `Idle → Capturing → Ended` (or `Failed`).

While the source is `Idle` or `Capturing`, `prepare` and `open` fail with `StillCapturing`, and the engine refuses to attach it (`source_not_finished`).
The source has no method that returns samples, a level, a length or any value derived from them before `Ended`.
Its recorder buffer is private and leaves the recording thread only when that thread ends.
A `Failed` capture never yields an analysable take.

`native_backend()` selects a backend per `target_os` and returns `None` on every target in this iteration.
`CaptureSource::native()` then reports `Unavailable` and opens nothing.
FFmpeg is built without its device library, so the FFmpeg path cannot open an input device either.
A test-only stand-in backend, with a deliberately different native format, covers the whole path without hardware.

## Alternatives considered
- **A level or sample tap for a recording meter**: forbidden by Principle I, and impossible to retrofit safely once clients depend on it.
- **Backends deliver the seam format**: pushes rate, channel and sample-type conversion into every platform backend, where it would be duplicated and could diverge.
- **Ship a working backend now**: capture is a later iteration, and device choice, controls, permission prompts and the stored-copy format are undecided.

## Consequences
- Silence while playing is structural: there is no accessor to misuse, and the engine only opens streams for a `complete` take.
- A live source cannot be re-opened.
  The later capture feature ends a capture by writing its stored copy, and attaches the take through a `FileSource` over it (ADR 0017).
- Blocks are pulled on a private recorder thread inside `hindsight-io`, because the IO module owns capture.
  It is a thread beyond the engine's worker, accepted for that reason.
  No channel or callback crosses the seam, and backends stay single-threaded: they only answer `read_block`.
- Audio-device crates must stay out of `hindsight-io` until that feature adds a backend, and a dependency audit test checks it.

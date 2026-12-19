# Contract: native capture selection and the PipeWire backend

The public Rust API of `hindsight-io` does not change: `CaptureSource::native() -> Result<CaptureSource, SourceError>` keeps its signature.
Only what it returns on Linux changes.
The traits `CaptureBackend` and `CaptureSession` are as in [ADR 0018](../../../docs/adr/0018-live-capture-offers-no-read-access-until-it-ends.md).

## Selection: `CaptureSource::native()`

| Situation | Result | Message |
|---|---|---|
| Linux, server reachable, one or more inputs | `Ok`, state `Idle`, nothing started | none |
| Linux, no server reachable | `Err(Unavailable)` | `PipeWire is not running` |
| Linux, server reachable, no input | `Err(Unavailable)` | `no audio input found` |
| Any other platform | `Err(Unavailable)` | `audio capture is not available on this build` |

Selection connects and lists, and opens no input stream.
It leaves no file descriptor open when it returns.
It does not run in any program of this workspace, because no client calls it.

## Session

| Call | Behaviour |
|---|---|
| `start(SystemDefault)` | Returns when the stream is streaming. `StreamFailed("no audio input found")` if that takes over 5 s, and `StreamFailed` with the server's message on a connection or stream error. |
| `native_format()` | The negotiated rate and channels, interleaved `f32`. Never zero. |
| `read_block(out)` | Appends the samples received since the last call. Returns within about 20 ms, possibly with nothing. After a failure, returns the error once the earlier samples were returned. |
| `stop()` | Asks the loop to end. Samples already received are still returned. |
| drop | Ends the loop and joins its thread. A source dropped while capturing releases the input. |

The input disappearing during a capture is `StreamFailed("the audio input was disconnected")`, or the server's message when it gives one.
A failed capture stays `Failed` and never yields an analysable take (FR-019).

## What is not offered

No level, meter, peak, sample count, monitor or playback exists on the backend, the session or the source before `end()`.

## Environment

`PIPEWIRE_REMOTE` and `XDG_RUNTIME_DIR` select the server, as PipeWire clients do everywhere.
Tests rely on that to use a private server.

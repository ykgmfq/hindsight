# Data model: PipeWire capture backend

Nothing is stored and no public type is added to `hindsight-io`: `PipewireBackend` stays crate-private and is reached through `CaptureSource::native()`.

## Entities

| Entity | Fields | Rules |
|---|---|---|
| `PipewireBackend` | none | One value per `native()` call. Implements `CaptureBackend`; `platform()` is `"pipewire"`. `start` accepts only `DeviceChoice::SystemDefault`. |
| Probe result | `inputs: usize`, or an `Unavailable` error | Built by connecting, one round trip and closing. `inputs == 0` is `Unavailable("no audio input found")`. A refused connection is `Unavailable("PipeWire is not running")`. |
| `PipewireSession` | `format: NativeFormat`, `blocks: Receiver<Block>`, `quit: Sender<Quit>`, `thread: JoinHandle`, `stopped: bool` | Implements `CaptureSession`. Dropping it quits the loop and joins the thread. |
| `Block` | `Samples(Vec<f32>)`, or `Failed(SourceError)` | Sent by the loop thread in order. A `Failed` is last. A closed channel after a stop is the end. |
| `Quit` | none | The message that ends the loop. |
| Node info | `id: u32`, `media_class: String`, `name: String` | Read from registry globals. Only the class is used to choose. |

## States

The lifecycle stays that of `CaptureSource` (`Idle → Capturing → Ended | Failed`, ADR 0018).
Inside a session:

```text
Starting ── streaming ──▶ Running ── stop ──▶ Draining ──▶ Closed
   │                         │
   └── error / 5 s ──▶ Failed └── error / unconnected ──▶ Failed
```

`read_block` returns `Ok(true)` in `Running`, `Ok(true)` while `Draining` has blocks, `Ok(false)` once `Closed`, and the stored error in `Failed` after the received blocks.

## Validation rules

- The first format parameter must give a non-zero rate and channel count, or `start` fails with `StreamFailed` (the same check `CaptureSource::begin` applies).
- Samples are finite; a non-finite block fails the capture through the existing check in `pull_blocks`.

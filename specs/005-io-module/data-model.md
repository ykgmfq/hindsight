# Data Model: IO Module

Entities of [spec.md](./spec.md), as they appear in code.
Public surfaces are in [contracts/](./contracts/).

## `hindsight-audio`

### SeamFormat

| Field | Value |
|---|---|
| `sample_rate` | `22_050` Hz (`SAMPLE_RATE`) |
| `channels` | `1` |
| `sample` | `F32`: IEEE-754 binary32 |

`SEAM` is the one constant instance.
Every stream reports its format, and `verify_stream` rejects any other.
A chunk is valid when it is non-empty and every sample is finite.

### AudioSource (trait) and AudioStream (trait)

| Operation | Meaning |
|---|---|
| `AudioSource::prepare(ctx) -> SourceDescription` | Inspect, and keep a verified copy if the source does. Reads no audio. Called once per take. |
| `AudioSource::open() -> Box<dyn AudioStream>` | A fresh stream from the start. Callable once per analysis. |
| `AudioSource::decoder_version() -> String` | The version label that the streams of this source will report. |
| `AudioStream::info() -> &StreamInfo` | Format, decoder version, announced length. |
| `AudioStream::read() -> Option<&[f32]>` | Next non-empty chunk; `None` is a clean end. |

Sources are `Send + Sync`, streams are `Send`.

### StreamInfo

`format: SeamFormat`, `decoder: String`, `announced_samples: Option<u64>` (set when the source knows its exact length).

### SourceContext and Limits

`SourceContext { limits: Limits { max_bytes: u64, max_seconds: u32 }, store_path: PathBuf }`.
The engine builds it from `EngineConfig` and the take id.

### SourceDescription

| Field | Type | Notes |
|---|---|---|
| `kind` | `SourceKind` (`file`, `memory`, `capture`; `#[non_exhaustive]`) | |
| `label` | `String` | The file's absolute path, or a short name for other sources. Becomes `MediaInfo.source_path`. |
| `container` | `String` | FFmpeg format name; `"memory"` or `"capture"` for the others. |
| `duration_seconds` | `f64` | Announced or estimated. |
| `exact_samples` | `Option<u64>` | R8. |
| `has_video` | `bool` | |
| `audio_track_count` | `usize` | `0` for sources without tracks. |
| `audio_track` | `Option<AudioTrack>` | The track used and why. |
| `stored` | `Option<StoredCopy>` | `{ path, size_bytes, sha256 }`. |

`AudioTrack` and `SelectionReason` move here from `hindsight-core::types` unchanged (the engine re-exports them, so its JSON and schema stay the same).

### SourceError

`SourceError { kind: SourceErrorKind, message: String, detail: Option<serde_json::Value> }`.

| Kind | Raised by | Engine ErrorKind at attach | Analysis result in the worker |
|---|---|---|---|
| `InvalidPath` | file `prepare` | `invalid_path` | n/a |
| `TooLarge` | file `prepare` | `too_large` | n/a |
| `TooLong` | file `prepare`, engine guard | `too_long` | `not_analysable`, code `too_long` |
| `SourceChanged` | file `prepare` | `source_changed` | n/a |
| `Interrupted` | file `prepare`, file read | `interrupted` | `not_analysable`, code `source_failed` |
| `UndecodableMedia` | file `prepare`, `open`, `read` | `undecodable_media` | `not_analysable`, code `decode_error` (unchanged) |
| `NoAudioTrack` | file `prepare` | `no_audio_track` | n/a |
| `StreamFailed` | any `read` | `interrupted` | `not_analysable`, code `source_failed` |
| `StreamEndedEarly` | engine length check (also constructible by sources) | n/a | `not_analysable`, code `source_failed` |
| `FormatMismatch` | `verify_stream`, `FileSource` when it cannot convert | n/a | `not_analysable`, code `source_failed` (`decode_error` for the file source, as before) |
| `StoredCopyChanged` | file `open` | n/a | `failed`, code `stored_copy_changed` |
| `StillCapturing` | capture `prepare`, `open` | `source_not_finished` | n/a (the engine never opens before `complete`) |
| `Unavailable` | `CaptureSource::native()` | n/a (returned to the client before any take) | n/a |
| `Internal` | any | `internal` | `failed`, code `internal` |

### MemorySource

Test and tooling source with no I/O.
Constructors: `tone(hz, seconds)`, `from_samples(Vec<f32>)`, `then_fail_at(sample, message)`, `then_end_at(sample)`.
`kind = memory`, `exact_samples = Some(n)`, `decoder = "none"`, `stored = None`.

## `hindsight-io`

### FileSource

| State | Meaning |
|---|---|
| `Fresh` | Constructed from a path; no I/O yet. |
| `Prepared` | Verified read-only copy exists at `store_path`; track chosen; checksum known. |
| `Failed` | `prepare` returned an error; the partial copy is gone. |

`prepare` on a source that is not `Fresh` returns `Internal` ("a file source serves one take").
`open` on a `Fresh` source returns `Internal`.
The first `open` after `prepare` does the cheap stored-copy check; later ones also re-hash (R9).

### Capture entities

| Entity | Role |
|---|---|
| `CaptureBackend` | Per-platform entry: `platform()`, `start(request) -> CaptureSession`. |
| `CaptureSession` | Raw blocks in the device's native format: `native_format()`, `read_block(&mut Vec<f32>)`, `stop()`. |
| `CaptureRequest` | `device: DeviceChoice::SystemDefault` only; device selection is a later feature. |
| `CaptureSource` | `AudioSource` over a backend. State machine below. |

```text
Idle --begin()--> Capturing --end()--> Ended
                      |                 (prepare/open work)
                      +--device lost--> Failed (prepare/open return StreamFailed, never an analysable take)
```

`prepare` and `open` fail with `StillCapturing` in `Idle` and `Capturing`.
There is no method that returns samples, levels or a count of them before `Ended`.

## `hindsight-core` changes

### Engine registry (new, private)

`Mutex<HashMap<TakeId, Arc<dyn AudioSource>>>`, filled by `attach_source` on success, removed with the engine.
The worker reads it to open streams.

### MediaInfo

| Field | Before | After | JSON for a file source |
|---|---|---|---|
| `source_path` | `String` | `String` (the description's `label`) | unchanged |
| `stored_path` | `String` | `Option<String>` | unchanged value |
| `size_bytes` | `u64` | `Option<u64>` | unchanged value |
| `sha256` | `String` | `Option<String>` | unchanged value |
| `container` | `String` | `String` | unchanged |
| `duration_seconds` | `f64` | `f64` | unchanged |
| `has_video` | `bool` | `bool` | unchanged |
| `audio_track_count` | `usize` | `usize` | unchanged |
| `audio_track` | `AudioTrack` | `Option<AudioTrack>` | unchanged value |

### Other

- `SystemInfo.decoder` and the `DecoderVersions` type are removed from the engine (the type moves to `hindsight-io` and is serialised by the CLI).
- `ErrorKind` gains `SourceNotFinished` (`source_not_finished`); `ErrorKind::ALL` grows to 23.
- `MediaError` is unchanged (still the six file failures; a `StillCapturing` attach leaves `last_media_error` unset).
- `Analysis.versions.decoder` stays a `String`; its source is R7.

## State transitions

Unchanged: `Receiving → Complete → Analysed` for takes, `queued → running → succeeded | failed` for analyses.
What changes is who moves a take to `Complete` (`attach_source`, after `prepare` succeeds) and which failures end an analysis `not_analysable` or `failed` (table above).

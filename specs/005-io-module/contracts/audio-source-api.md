# Contract: `hindsight-audio`, the audio source API

The public surface of the crate the engine depends on.
`hindsight-io` re-exports all of it.
Signatures are the contract; rustdoc carries the detail.

## The seam format

| | |
|---|---|
| Channels | 1 (mono) |
| Sample type | IEEE-754 binary32 (`f32`), nominal range −1.0 to 1.0, finite |
| Sample rate | 22 050 Hz |
| Byte order | Native-endian in memory. If samples are ever serialised, little-endian. |
| Chunks | Non-empty slices; any size; their concatenation is the stream |

```rust
pub const SAMPLE_RATE: u32 = 22_050;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SampleType { F32 }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SeamFormat { pub sample_rate: u32, pub channels: u16, pub sample: SampleType }

pub const SEAM: SeamFormat;

/// Fails with `FormatMismatch` unless the chunk is non-empty and finite.
pub fn verify_chunk(chunk: &[f32]) -> Result<(), SourceError>;

/// Reads `stream` to the end and checks the format, every chunk, and the announced length.
/// Returns the sample count. For tests and for authors of sources (FR-004, FR-010).
pub fn verify_stream(stream: &mut dyn AudioStream) -> Result<u64, SourceError>;
```

The engine applies `verify_chunk` to every chunk it reads and compares `StreamInfo.format` with `SEAM` when it opens a stream.

## Traits

```rust
pub trait AudioSource: Send + Sync + std::fmt::Debug {
    /// Inspect the source and, if it keeps a copy, make it. Reads no audio.
    /// Called once per take, by the engine, before the take is `complete`.
    fn prepare(&self, ctx: &SourceContext) -> Result<SourceDescription, SourceError>;

    /// A new stream from the start. Called by the engine's worker, once per analysis,
    /// and only for a `complete` take.
    fn open(&self) -> Result<Box<dyn AudioStream>, SourceError>;

    /// The decoder version label that streams of this source report.
    fn decoder_version(&self) -> String;
}

pub trait AudioStream: Send {
    fn info(&self) -> &StreamInfo;

    /// The next non-empty chunk, or `Ok(None)` at the end.
    /// After an `Err` the stream is finished.
    fn read(&mut self) -> Result<Option<&[f32]>, SourceError>;
}

pub struct StreamInfo {
    pub format: SeamFormat,
    pub decoder: String,
    pub announced_samples: Option<u64>,
}
```

Rules for implementors:
1. `prepare` may read container metadata but never decodes audio, so nothing derived from the performance exists before the take is complete (Principle I).
2. Limits in `SourceContext` bind the source: it refuses over-limit input before reading an unbounded amount (FR-009).
3. `open` may be called many times and must return the same samples each time for the same decoder version (FR-022).
4. A stream converts to `SEAM` itself, including mid-source format changes, or fails with a specific error; it never yields mixed content (spec edge cases).
5. Errors name the offending input in plain words (FR-008).

## Data

```rust
pub struct Limits { pub max_bytes: u64, pub max_seconds: u32 }
pub struct SourceContext { pub limits: Limits, pub store_path: PathBuf }

#[non_exhaustive] pub enum SourceKind { File, Memory, Capture }

pub struct SourceDescription {
    pub kind: SourceKind,
    pub label: String,
    pub container: String,
    pub duration_seconds: f64,
    pub exact_samples: Option<u64>,
    pub has_video: bool,
    pub audio_track_count: usize,
    pub audio_track: Option<AudioTrack>,
    pub stored: Option<StoredCopy>,
}
pub struct StoredCopy { pub path: PathBuf, pub size_bytes: u64, pub sha256: String }

// Re-exported by the engine; serde shape as in the types schema:
pub struct AudioTrack { /* stream_index, codec, channels, sample_rate, language, title, is_default, selection_reason */ }
pub enum SelectionReason { DefaultDisposition, FirstAudioStream }
```

## Errors

```rust
#[non_exhaustive]
pub enum SourceErrorKind {
    InvalidPath, TooLarge, TooLong, SourceChanged, Interrupted, UndecodableMedia, NoAudioTrack,
    StreamFailed, StreamEndedEarly, FormatMismatch, StoredCopyChanged,
    StillCapturing, Unavailable, Internal,
}
pub struct SourceError { pub kind: SourceErrorKind, pub message: String, pub detail: Option<serde_json::Value> }
```

The engine maps each kind to an error when attaching and to an analysis ending when a stream fails:

| Kind | Raised by | Engine `ErrorKind` at attach | Ending of an analysis |
|---|---|---|---|
| `InvalidPath` | file `prepare` | `invalid_path` | `not_analysable`, `source_failed` |
| `TooLarge` | file `prepare` | `too_large` | `not_analysable`, `source_failed` |
| `TooLong` | file `prepare`, engine guard | `too_long` | `not_analysable`, `too_long` |
| `SourceChanged` | file `prepare` | `source_changed` | `not_analysable`, `source_failed` |
| `Interrupted` | file `prepare` | `interrupted` | `not_analysable`, `source_failed` |
| `UndecodableMedia` | file `prepare`, `open`, `read` | `undecodable_media` | `not_analysable`, `decode_error` |
| `NoAudioTrack` | file `prepare` | `no_audio_track` | `not_analysable`, `source_failed` |
| `StreamFailed` | any `read` | `interrupted` | `not_analysable`, `source_failed` |
| `StreamEndedEarly` | engine length check, sources | `internal` | `not_analysable`, `source_failed` |
| `FormatMismatch` | `verify_stream`, engine chunk check | `internal` | `not_analysable`, `source_failed` |
| `StoredCopyChanged` | file `open` | `internal` | `failed`, `stored_copy_changed` |
| `StillCapturing` | capture `prepare`, `open` | `source_not_finished` | `failed`, `internal` |
| `Unavailable` | `CaptureSource::native()` | `internal` | `failed`, `internal` |
| `Internal` | any | `internal` | `failed`, `internal` |

The engine never opens a stream before the take is `complete`, so the analysis endings of the attach-only kinds are a fallback.

## In-memory source

```rust
impl MemorySource {
    pub fn tone(hz: f64, seconds: f64) -> MemorySource;     // sine at SEAM, amplitude 0.5
    pub fn from_samples(samples: Vec<f32>) -> MemorySource; // already at SEAM
    pub fn then_fail_at(self, sample: u64, message: &str) -> MemorySource;
    pub fn then_end_at(self, sample: u64) -> MemorySource;  // ends before the announced length
    pub fn with_prepare_delay(self, d: Duration) -> MemorySource; // slow `prepare`, for concurrency and silence-rule tests
    pub fn refusing(error: SourceError) -> MemorySource;   // `prepare` and `open` return this error
}
```

It exists so that analysis tests and tools need no encoded fixture and no multimedia library (SC-003).

## `hindsight-io` additions

```rust
impl FileSource {
    pub fn new(path: impl Into<PathBuf>) -> FileSource;   // no I/O; opens only local files (FR-014)
}
pub struct DecoderVersions { pub libavformat: String, pub libavcodec: String, pub libswresample: String }
pub fn decoder_versions() -> DecoderVersions;
```

With feature `test-hooks`: `FileSource::throttled(path, delay)` slows the copy so that concurrency tests can observe it mid-copy.

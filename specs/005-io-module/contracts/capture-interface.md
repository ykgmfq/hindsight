# Contract: capture interface (`hindsight-io::capture`)

An interface and a lifecycle only.
**No backend is delivered, and no audio input device is opened by any code of the crate** (FR-017).
Device choice, recording controls, permission prompts and the stored-copy format belong to the later capture feature.

## Traits

```rust
/// One per platform. Knows the operating system's audio input, and nothing about the seam.
pub trait CaptureBackend: Send + Sync {
    fn platform(&self) -> &'static str;
    fn start(&self, request: &CaptureRequest) -> Result<Box<dyn CaptureSession>, SourceError>;
}

pub struct CaptureRequest { pub device: DeviceChoice }
#[non_exhaustive] pub enum DeviceChoice { SystemDefault }

/// A running capture. Blocks are in the device's native format.
pub trait CaptureSession: Send {
    fn native_format(&self) -> NativeFormat;                      // sample rate, channels
    /// Appends interleaved f32 samples. `Ok(false)` after `stop`.
    /// Must return in bounded time, possibly with an empty block,
    /// because the recorder thread notices a request to stop only between reads.
    fn read_block(&mut self, out: &mut Vec<f32>) -> Result<bool, SourceError>;
    fn stop(&mut self) -> Result<(), SourceError>;
}
```

A device that disappears or is blocked surfaces as `StreamFailed` from `read_block` or `start`, with a plain message.

## The source built on a backend

```rust
impl CaptureSource {
    pub fn new(backend: Box<dyn CaptureBackend>) -> CaptureSource;
    /// The backend of this platform, or `Unavailable`.
    pub fn native() -> Result<CaptureSource, SourceError>;

    pub fn begin(&self) -> Result<(), SourceError>;   // Idle → Capturing
    pub fn end(&self) -> Result<(), SourceError>;     // Capturing → Ended (or Failed)
    pub fn state(&self) -> CaptureState;              // Idle | Capturing | Ended | Failed
}
impl AudioSource for CaptureSource { /* see rules */ }
```

Rules:
1. **Silence (FR-019, Principle I)**: while `Idle` or `Capturing`, `prepare` and `open` fail with `StillCapturing`.
   `CaptureSource` has no method that returns samples, a level, a length or any value derived from them before `Ended`.
   The recorder's buffer is private and is read only by the stream that `open` returns after `end`.
2. After `end`, the source behaves like any other: its stream is in `SEAM` format, produced by the same converter as the file source (rate, channel and sample-type conversion in one shared module).
3. A `Failed` capture never yields an analysable take: `prepare` returns `StreamFailed` with the device's reason.
4. `begin` twice, or `end` before `begin`, returns `Internal` with a plain message.

## Platform selection

```rust
// capture/platform.rs
pub(crate) fn native_backend() -> Option<Box<dyn CaptureBackend>> { None }   // no target has a backend
```

A later feature adds one module per platform (`#[cfg(target_os = "linux")]` and so on) and returns it here.
`CaptureSource::native()` turns `None` into `SourceError { kind: Unavailable, message: "audio capture is not available on this build" }`.
File sources are unaffected.

## Test-only stand-in

`crates/hindsight-io/tests/capture_standin.rs` implements `CaptureBackend` with a generated tone, in a different native format (44.1 kHz stereo), and checks:
1. begin → capture → end → the source goes through `Engine::attach_source` and analysis like a file, with no engine change (SC-004).
2. During `Capturing`, `prepare` and `open` fail, and `Engine::attach_source` returns `source_not_finished`.
3. The stream passes `verify_stream` after conversion.
4. A backend that fails mid-capture leaves `Failed`, and the take is never `complete`.
5. `CaptureSource::native()` returns `Unavailable`, and the dependency audit shows no audio-device crate and no `libavdevice` (SC-005).

//! Live capture as an [`AudioSource`]: the interface for platform backends, and the lifecycle
//! that keeps a take silent until it is over.
//!
//! No code of this crate opens an input device; backends plug in through [`CaptureBackend`].

mod platform;

use crate::convert::{Converter, packed_f32_frame};
use hindsight_audio::{
    AudioSource, AudioStream, SEAM, SourceContext, SourceDescription, SourceError, SourceErrorKind,
    SourceKind, StreamInfo,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

/// Samples per chunk of a recorded stream.
const CHUNK: usize = 4096;

/// The message of `CaptureSource::native` on a build without a backend.
const UNAVAILABLE: &str = "audio capture is not available on this build";

/// Where a backend gets its audio from.
///
/// Device selection belongs to the later capture feature, so there is one choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum DeviceChoice {
    /// The input the operating system names as its default.
    #[default]
    SystemDefault,
}

/// What a backend is asked to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CaptureRequest {
    /// The input to capture from.
    pub device: DeviceChoice,
}

/// The format in which a session hands out blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeFormat {
    /// Frames per second.
    pub sample_rate: u32,
    /// Interleaved channels per frame.
    pub channels: u16,
}

/// The operating system's audio input of one platform.
///
/// It knows nothing about the seam, so conversion stays in one place.
pub trait CaptureBackend: Send + Sync {
    /// A short name of the platform for messages.
    fn platform(&self) -> &'static str;

    /// Start capturing.
    ///
    /// A device that is missing or blocked is `StreamFailed` with a plain message.
    fn start(&self, request: &CaptureRequest) -> Result<Box<dyn CaptureSession>, SourceError>;
}

/// One running capture, in the device's native format.
pub trait CaptureSession: Send {
    /// The format of every block of this session.
    fn native_format(&self) -> NativeFormat;

    /// Append the next block of interleaved samples to `out`, which may stay empty.
    ///
    /// It returns `Ok(true)` while the capture runs,
    /// and `Ok(false)` after `stop` once no block is left.
    /// It must return in bounded time, possibly with an empty block,
    /// because the recorder thread notices a request to stop only between reads.
    /// A device that disappears is `StreamFailed`.
    fn read_block(&mut self, out: &mut Vec<f32>) -> Result<bool, SourceError>;

    /// Ask the device to stop.
    ///
    /// Blocks that were already captured are still returned by `read_block`.
    fn stop(&mut self) -> Result<(), SourceError>;
}

/// The lifecycle of a [`CaptureSource`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureState {
    /// Nothing was started.
    Idle,
    /// The device is being recorded, and nothing of it can be read.
    Capturing,
    /// The recording is finished and behaves like any other source.
    Ended,
    /// The device failed or was lost; no take can come from this source.
    Failed,
}

/// Pulls blocks from a session on its own thread and keeps them in seam format.
///
/// Its buffer travels out of the thread only when the thread ends,
/// so nothing of it can be read while capturing.
struct Recorder {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<Result<Vec<f32>, SourceError>>>,
}

impl Recorder {
    /// Start the thread that pulls blocks from `session` until `stop` is set.
    fn spawn(session: Box<dyn CaptureSession>) -> Result<Recorder, SourceError> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let handle = std::thread::Builder::new()
            .name("hindsight-capture".into())
            .spawn(move || pull(session, &flag))
            .map_err(|e| SourceError::internal(format!("the recorder could not start: {e}")))?;
        Ok(Recorder {
            stop,
            handle: Some(handle),
        })
    }

    /// Whether the thread has ended, by a request to stop or by a failure.
    fn is_finished(&self) -> bool {
        self.handle.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Wait for the thread and take what it recorded.
    fn finish(mut self) -> Result<Vec<f32>, SourceError> {
        let handle = self.handle.take().expect("a recorder is finished once");
        handle
            .join()
            .unwrap_or_else(|_| Err(SourceError::internal("the recorder stopped unexpectedly")))
    }
}

impl Drop for Recorder {
    /// A source dropped while capturing releases the device.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// Read blocks until the session ends, converting each to the seam.
///
/// Ending without a request to stop means the device went away.
fn pull(mut session: Box<dyn CaptureSession>, stop: &AtomicBool) -> Result<Vec<f32>, SourceError> {
    let result = pull_blocks(&mut *session, stop);
    if result.is_err() {
        // The device is already in trouble, so a failing stop adds nothing to report.
        let _ = session.stop();
    }
    result
}

/// The loop of [`pull`]: forwards a request to stop to the session, then drains it.
fn pull_blocks(
    session: &mut dyn CaptureSession,
    stop: &AtomicBool,
) -> Result<Vec<f32>, SourceError> {
    crate::file::init_ffmpeg();
    let format = session.native_format();
    let channels = usize::from(format.channels);
    let mut converter: Option<Converter> = None;
    let mut seam = Vec::new();
    let mut block = Vec::new();
    // A block may end inside a frame; the rest joins the next block.
    let mut pending: Vec<f32> = Vec::new();
    let mut stopping = false;
    loop {
        if !stopping && stop.load(Ordering::Acquire) {
            session.stop()?;
            stopping = true;
        }
        block.clear();
        let more = session.read_block(&mut block)?;
        pending.extend_from_slice(&block);
        let whole = pending.len() / channels * channels;
        if whole > 0 {
            let frame = packed_f32_frame(&pending[..whole], format.channels, format.sample_rate);
            if converter.is_none() {
                converter = Some(Converter::new(&frame).map_err(unconvertible)?);
            }
            if let Some(c) = converter.as_mut() {
                c.push(&frame, &mut seam).map_err(unconvertible)?;
            }
            pending.drain(..whole);
        }
        if !more {
            break;
        }
    }
    if !stopping {
        return Err(SourceError::stream_failed(
            "the audio input stopped by itself",
        ));
    }
    if let Some(c) = converter.as_mut() {
        c.finish(&mut seam).map_err(unconvertible)?;
    }
    if seam.iter().any(|s| !s.is_finite()) {
        return Err(SourceError::stream_failed(
            "the audio input produced non-finite samples",
        ));
    }
    Ok(seam)
}

/// A conversion failure, reported as a failure of the audio input.
fn unconvertible(why: ffmpeg_next::Error) -> SourceError {
    SourceError::stream_failed(format!("the audio input format cannot be converted: {why}"))
}

/// A failure of the device, as `prepare` and `open` report it.
fn device_failure(e: &SourceError) -> SourceError {
    if e.kind == SourceErrorKind::StreamFailed {
        e.clone()
    } else {
        SourceError::stream_failed(e.message.clone())
    }
}

/// The states of a [`CaptureSource`], with what each one owns.
enum Inner {
    Idle,
    Capturing(Recorder),
    Ended(Arc<[f32]>),
    Failed(SourceError),
}

/// A live capture that becomes a source once it is over.
///
/// Nothing derived from the performance can be read before [`CaptureSource::end`], by construction.
pub struct CaptureSource {
    backend: Box<dyn CaptureBackend>,
    inner: Mutex<Inner>,
}

impl CaptureSource {
    /// A source on `backend`; nothing is started.
    pub fn new(backend: Box<dyn CaptureBackend>) -> CaptureSource {
        CaptureSource {
            backend,
            inner: Mutex::new(Inner::Idle),
        }
    }

    /// A source on the backend of this platform.
    ///
    /// `Unavailable` when there is none, without opening anything.
    pub fn native() -> Result<CaptureSource, SourceError> {
        platform::native_backend()
            .map(CaptureSource::new)
            .ok_or_else(|| SourceError::unavailable(UNAVAILABLE))
    }

    /// Start recording: `Idle` to `Capturing`.
    ///
    /// A backend that cannot start leaves the source `Failed` and returns its error.
    pub fn begin(&self) -> Result<(), SourceError> {
        let mut inner = self.lock();
        if !matches!(*inner, Inner::Idle) {
            return Err(SourceError::internal(
                "a capture source records once, and begin was already called",
            ));
        }
        let started = self
            .backend
            .start(&CaptureRequest::default())
            .and_then(|mut session| {
                let format = session.native_format();
                if format.sample_rate == 0 || format.channels == 0 {
                    let _ = session.stop();
                    return Err(SourceError::stream_failed(format!(
                        "the audio input reports an unusable format ({} Hz, {} channels)",
                        format.sample_rate, format.channels
                    )));
                }
                Recorder::spawn(session)
            });
        match started {
            Ok(recorder) => {
                *inner = Inner::Capturing(recorder);
                Ok(())
            }
            Err(e) => {
                *inner = Inner::Failed(device_failure(&e));
                Err(e)
            }
        }
    }

    /// Stop recording: `Capturing` to `Ended`, or to `Failed` with the device's error.
    pub fn end(&self) -> Result<(), SourceError> {
        let mut inner = self.lock();
        settle(&mut inner);
        match std::mem::replace(&mut *inner, Inner::Idle) {
            Inner::Capturing(recorder) => {
                recorder.stop.store(true, Ordering::Release);
                match recorder.finish() {
                    Ok(samples) => {
                        *inner = Inner::Ended(samples.into());
                        Ok(())
                    }
                    Err(e) => {
                        *inner = Inner::Failed(device_failure(&e));
                        Err(e)
                    }
                }
            }
            Inner::Failed(e) => {
                *inner = Inner::Failed(e.clone());
                Err(e)
            }
            other => {
                let message = if matches!(other, Inner::Idle) {
                    "end was called before begin"
                } else {
                    "the capture has already ended"
                };
                *inner = other;
                Err(SourceError::internal(message))
            }
        }
    }

    /// Where the source is in its lifecycle.
    pub fn state(&self) -> CaptureState {
        let mut inner = self.lock();
        settle(&mut inner);
        match *inner {
            Inner::Idle => CaptureState::Idle,
            Inner::Capturing(_) => CaptureState::Capturing,
            Inner::Ended(_) => CaptureState::Ended,
            Inner::Failed(_) => CaptureState::Failed,
        }
    }

    /// The state, usable even after a panic while it was held.
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The recording, or why there is none yet.
    fn recording(&self) -> Result<Arc<[f32]>, SourceError> {
        let mut inner = self.lock();
        settle(&mut inner);
        match &*inner {
            Inner::Ended(samples) => Ok(Arc::clone(samples)),
            Inner::Failed(e) => Err(e.clone()),
            Inner::Idle | Inner::Capturing(_) => Err(SourceError::still_capturing(
                "the capture has not ended, so nothing of it can be read yet",
            )),
        }
    }
}

/// Move a recorder that stopped on its own into `Failed`.
fn settle(inner: &mut Inner) {
    if matches!(inner, Inner::Capturing(r) if r.is_finished())
        && let Inner::Capturing(recorder) = std::mem::replace(inner, Inner::Idle)
    {
        *inner = match recorder.finish() {
            Ok(samples) => Inner::Ended(samples.into()),
            Err(e) => Inner::Failed(device_failure(&e)),
        };
    }
}

impl std::fmt::Debug for CaptureSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CaptureSource")
            .field("platform", &self.backend.platform())
            .field("state", &self.state())
            .finish()
    }
}

impl AudioSource for CaptureSource {
    fn prepare(&self, ctx: &SourceContext) -> Result<SourceDescription, SourceError> {
        let samples = self.recording()?;
        let n = samples.len() as u64;
        let duration_seconds = n as f64 / f64::from(SEAM.sample_rate);
        if duration_seconds > f64::from(ctx.limits.max_seconds) {
            return Err(SourceError::with_detail(
                SourceErrorKind::TooLong,
                format!(
                    "the capture lasts {duration_seconds:.1} s, over the limit of {} s",
                    ctx.limits.max_seconds
                ),
                serde_json::json!({
                    "duration_seconds": duration_seconds,
                    "max_media_seconds": ctx.limits.max_seconds,
                }),
            ));
        }
        Ok(SourceDescription {
            kind: SourceKind::Capture,
            label: "capture".into(),
            container: "capture".into(),
            duration_seconds,
            exact_samples: Some(n),
            has_video: false,
            audio_track_count: 0,
            audio_track: None,
            stored: None,
        })
    }

    fn open(&self) -> Result<Box<dyn AudioStream>, SourceError> {
        let samples = self.recording()?;
        Ok(Box::new(RecordedStream {
            info: StreamInfo {
                format: SEAM,
                decoder: self.decoder_version(),
                announced_samples: Some(samples.len() as u64),
            },
            samples,
            pos: 0,
        }))
    }

    fn decoder_version(&self) -> String {
        format!(
            "capture, libswresample {}",
            crate::decoder_versions().libswresample
        )
    }
}

/// The recording of an ended capture, from the start.
struct RecordedStream {
    info: StreamInfo,
    samples: Arc<[f32]>,
    pos: usize,
}

impl AudioStream for RecordedStream {
    fn info(&self) -> &StreamInfo {
        &self.info
    }

    fn read(&mut self) -> Result<Option<&[f32]>, SourceError> {
        if self.pos >= self.samples.len() {
            return Ok(None);
        }
        let start = self.pos;
        self.pos = (start + CHUNK).min(self.samples.len());
        Ok(Some(&self.samples[start..self.pos]))
    }
}

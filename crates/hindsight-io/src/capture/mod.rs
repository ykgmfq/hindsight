//! Live capture as an [`AudioSource`]: the interface for platform backends, and the lifecycle
//! that keeps a take silent until it is over.
//!
//! Backends plug in through [`CaptureBackend`], one module per `target_os`; Linux has one, on PipeWire.
//! Nothing in the workspace calls [`CaptureSource::native`] yet.

#[cfg(target_os = "linux")]
mod pipewire;
mod platform;

pub(crate) use platform::native_backend;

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

/// How a recorder thread ended.
#[derive(Debug, Clone)]
pub(crate) enum Outcome {
    /// A request to stop was honoured.
    Stopped,
    /// The recording reached its limit, and the session was stopped by the loop.
    LimitReached,
    /// The device failed or was lost; the samples before that are kept.
    Failed(SourceError),
}

/// What a recorder thread brings back: the converted samples, also after a failure.
#[derive(Debug)]
pub(crate) struct Captured {
    /// Mono samples at the recorder's target rate, never more than its limit.
    pub(crate) samples: Vec<f32>,
    /// Why the thread ended.
    pub(crate) outcome: Outcome,
}

/// Pulls blocks from a session on its own thread and keeps them at a target rate.
///
/// Its buffer travels out of the thread only when the thread ends,
/// so nothing of it can be read while capturing.
///
/// For the recording type: [`start_recorder`] opens the session,
/// [`Recorder::has_stopped`] polls for a limit or a failure without taking samples,
/// [`Recorder::request_stop`] ends a running session,
/// and [`Recorder::finish`] joins the thread and returns [`Captured`], also after a failure.
pub(crate) struct Recorder {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<Captured>>,
}

/// Start `backend` and a [`Recorder`] on its session.
///
/// The samples come at `target_rate`. With `limit_seconds` the recorder stops the session by itself
/// once that much audio at the target rate was converted, and keeps exactly that much.
/// A device that cannot start, or reports an unusable format, is `StreamFailed`.
pub(crate) fn start_recorder(
    backend: &dyn CaptureBackend,
    target_rate: u32,
    limit_seconds: Option<u32>,
) -> Result<Recorder, SourceError> {
    let mut session = backend.start(&CaptureRequest::default())?;
    let format = session.native_format();
    if format.sample_rate == 0 || format.channels == 0 {
        let _ = session.stop();
        return Err(SourceError::stream_failed(format!(
            "the audio input reports an unusable format ({} Hz, {} channels)",
            format.sample_rate, format.channels
        )));
    }
    Recorder::spawn(session, target_rate, limit_seconds)
}

impl Recorder {
    /// Start the thread that pulls blocks from `session` until `stop` is set or the limit is reached.
    fn spawn(
        session: Box<dyn CaptureSession>,
        target_rate: u32,
        limit_seconds: Option<u32>,
    ) -> Result<Recorder, SourceError> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let limit = limit_seconds.map(|s| u64::from(s) * u64::from(target_rate));
        let handle = std::thread::Builder::new()
            .name("hindsight-capture".into())
            .spawn(move || pull(session, &flag, target_rate, limit))
            .map_err(|e| SourceError::internal(format!("the recorder could not start: {e}")))?;
        Ok(Recorder {
            stop,
            handle: Some(handle),
        })
    }

    /// Whether the thread has ended, by a request to stop, by the limit or by a failure.
    pub(crate) fn has_stopped(&self) -> bool {
        self.handle.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Ask the thread to stop the session; [`Recorder::finish`] then returns what was recorded.
    pub(crate) fn request_stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    /// Wait for the thread and take what it recorded.
    pub(crate) fn finish(mut self) -> Captured {
        let handle = self.handle.take().expect("a recorder is finished once");
        handle.join().unwrap_or_else(|_| Captured {
            samples: Vec::new(),
            outcome: Outcome::Failed(SourceError::internal("the recorder stopped unexpectedly")),
        })
    }
}

impl Drop for Recorder {
    /// A source dropped while capturing releases the device.
    fn drop(&mut self) {
        self.request_stop();
    }
}

/// Read blocks until the session ends, converting each to `target_rate`.
///
/// Ending without a request to stop means the device went away.
fn pull(
    mut session: Box<dyn CaptureSession>,
    stop: &AtomicBool,
    target_rate: u32,
    limit: Option<u64>,
) -> Captured {
    let mut samples = Vec::new();
    let end = pull_blocks(&mut *session, stop, target_rate, limit, &mut samples);
    let mut outcome = end.unwrap_or_else(Outcome::Failed);
    if let Some(bad) = samples.iter().position(|s| !s.is_finite()) {
        samples.truncate(bad);
        if !matches!(outcome, Outcome::Failed(_)) {
            outcome = Outcome::Failed(SourceError::stream_failed(
                "the audio input produced non-finite samples",
            ));
        }
    }
    if matches!(outcome, Outcome::Failed(_)) {
        // The device is already in trouble, so a failing stop adds nothing to report.
        let _ = session.stop();
    }
    Captured { samples, outcome }
}

/// The loop of [`pull`]: forwards a request to stop to the session, then drains it.
///
/// `seam` is the caller's, so what was converted survives an error.
fn pull_blocks(
    session: &mut dyn CaptureSession,
    stop: &AtomicBool,
    target_rate: u32,
    limit: Option<u64>,
    seam: &mut Vec<f32>,
) -> Result<Outcome, SourceError> {
    crate::file::init_ffmpeg();
    let format = session.native_format();
    let channels = usize::from(format.channels);
    let mut converter: Option<Converter> = None;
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
                converter = Some(Converter::with_rate(&frame, target_rate).map_err(unconvertible)?);
            }
            if let Some(c) = converter.as_mut() {
                c.push(&frame, seam).map_err(unconvertible)?;
            }
            pending.drain(..whole);
        }
        if let Some(limit) = limit
            && seam.len() as u64 >= limit
        {
            seam.truncate(limit as usize);
            // The session is dropped next, so a failing stop adds nothing to report.
            let _ = session.stop();
            return Ok(Outcome::LimitReached);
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
        c.finish(seam).map_err(unconvertible)?;
    }
    if let Some(limit) = limit {
        seam.truncate(limit as usize);
    }
    Ok(Outcome::Stopped)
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
    /// `Unavailable` with the platform's own message when there is none, without opening an input.
    pub fn native() -> Result<CaptureSource, SourceError> {
        platform::native_backend().map(CaptureSource::new)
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
        let started = start_recorder(&*self.backend, SEAM.sample_rate, None);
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
                recorder.request_stop();
                *inner = settled(recorder.finish());
                match &*inner {
                    Inner::Failed(e) => Err(e.clone()),
                    _ => Ok(()),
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
    if matches!(inner, Inner::Capturing(r) if r.has_stopped())
        && let Inner::Capturing(recorder) = std::mem::replace(inner, Inner::Idle)
    {
        *inner = settled(recorder.finish());
    }
}

/// The state after a recorder ended: a source never opens on a capture that failed.
fn settled(captured: Captured) -> Inner {
    match captured.outcome {
        Outcome::Stopped | Outcome::LimitReached => Inner::Ended(captured.samples.into()),
        Outcome::Failed(e) => Inner::Failed(device_failure(&e)),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// A device at 48 kHz, mono: it delivers `blocks` blocks of 1000 frames, then fails or runs on.
    struct Scripted {
        blocks: usize,
        fail_at_end: bool,
        stopped: bool,
    }

    impl CaptureSession for Scripted {
        fn native_format(&self) -> NativeFormat {
            NativeFormat {
                sample_rate: 48_000,
                channels: 1,
            }
        }

        fn read_block(&mut self, out: &mut Vec<f32>) -> Result<bool, SourceError> {
            if self.stopped {
                return Ok(false);
            }
            if self.blocks == 0 {
                if self.fail_at_end {
                    return Err(SourceError::stream_failed("the input was lost"));
                }
                std::thread::sleep(Duration::from_millis(1));
                return Ok(true);
            }
            self.blocks -= 1;
            out.extend((0..1000).map(|i| (i as f32 * 0.01).sin() * 0.5));
            Ok(true)
        }

        fn stop(&mut self) -> Result<(), SourceError> {
            self.stopped = true;
            Ok(())
        }
    }

    fn record(blocks: usize, fail_at_end: bool, limit: Option<u32>) -> Recorder {
        let session = Scripted {
            blocks,
            fail_at_end,
            stopped: false,
        };
        Recorder::spawn(Box::new(session), 48_000, limit).expect("spawn")
    }

    fn wait_until_stopped(recorder: &Recorder) {
        let start = Instant::now();
        while !recorder.has_stopped() {
            assert!(start.elapsed() < Duration::from_secs(10), "never stopped");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn the_limit_stops_the_session_and_cuts_at_the_limit() {
        // Two seconds are offered; one second is the limit.
        let recorder = record(96, false, Some(1));
        wait_until_stopped(&recorder);
        let captured = recorder.finish();
        assert!(matches!(captured.outcome, Outcome::LimitReached));
        assert_eq!(captured.samples.len(), 48_000);
    }

    #[test]
    fn a_failure_keeps_the_samples_before_it() {
        let recorder = record(10, true, Some(60));
        wait_until_stopped(&recorder);
        let captured = recorder.finish();
        assert!(matches!(captured.outcome, Outcome::Failed(_)));
        assert!(captured.samples.len() > 9_000, "{}", captured.samples.len());
        assert!(captured.samples.len() <= 10_000);
    }

    #[test]
    fn a_request_to_stop_ends_without_a_limit() {
        let recorder = record(5, false, None);
        recorder.request_stop();
        let captured = recorder.finish();
        assert!(matches!(captured.outcome, Outcome::Stopped));
    }
}

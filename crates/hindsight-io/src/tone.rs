//! A scripted capture backend for tests of clients of [`Recording`](crate::Recording), behind `test-hooks`.

use hindsight_audio::SourceError;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::capture::{CaptureBackend, CaptureRequest, CaptureSession, NativeFormat};

const RATE: u32 = 48_000;
/// Frames of a block when the tone is not paced by the clock (20 ms).
const BLOCK_FRAMES: usize = RATE as usize / 50;

/// How the backend breaks, if it does.
#[derive(Clone, Copy)]
enum Fault {
    None,
    ToStart,
    AfterSeconds(f64),
}

/// A sine tone at 48 kHz mono, played as if an input recorded it.
///
/// Inject it with `Recording::with_backend(Box::new(backend), limit)`. The tone is handed out as
/// fast as the recorder pulls it, or paced by the wall clock with [`ToneBackend::real_time`];
/// after its last sample the input stays open and silent until it is stopped.
/// A fault is scripted with [`ToneBackend::failing_to_start`] or [`ToneBackend::failing_after`].
pub struct ToneBackend {
    hz: f64,
    seconds: f64,
    real_time: bool,
    fault: Fault,
    started: Arc<AtomicUsize>,
    finished: Arc<AtomicBool>,
}

impl ToneBackend {
    /// A tone of `hz` that lasts `seconds`, handed out as fast as it is pulled.
    pub fn new(hz: f64, seconds: f64) -> ToneBackend {
        ToneBackend {
            hz,
            seconds,
            real_time: false,
            fault: Fault::None,
            started: Arc::default(),
            finished: Arc::default(),
        }
    }

    /// The same tone, handed out at the pace of the wall clock.
    pub fn real_time(mut self) -> ToneBackend {
        self.real_time = true;
        self
    }

    /// The input fails once `seconds` of the tone (at most its length) were handed out.
    pub fn failing_after(mut self, seconds: f64) -> ToneBackend {
        self.fault = Fault::AfterSeconds(seconds);
        self
    }

    /// The input is blocked: `start` fails.
    pub fn failing_to_start(mut self) -> ToneBackend {
        self.fault = Fault::ToStart;
        self
    }

    /// How many times an input was opened, readable after the backend has moved into a recording.
    pub fn started(&self) -> Arc<AtomicUsize> {
        Arc::clone(&self.started)
    }

    /// Set once the whole tone was handed out.
    pub fn finished(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.finished)
    }
}

impl CaptureBackend for ToneBackend {
    fn platform(&self) -> &'static str {
        "scripted tone"
    }

    fn start(&self, _: &CaptureRequest) -> Result<Box<dyn CaptureSession>, SourceError> {
        self.started.fetch_add(1, Ordering::SeqCst);
        if matches!(self.fault, Fault::ToStart) {
            return Err(SourceError::stream_failed(
                "the microphone is blocked by the system",
            ));
        }
        let total = (self.seconds * f64::from(RATE)) as usize;
        let fail_at = match self.fault {
            Fault::AfterSeconds(s) => Some(((s * f64::from(RATE)) as usize).min(total)),
            _ => None,
        };
        Ok(Box::new(ToneSession {
            hz: self.hz,
            total,
            fail_at,
            real_time: self.real_time,
            finished: Arc::clone(&self.finished),
            began: Instant::now(),
            sent: 0,
            stopped: false,
        }))
    }
}

struct ToneSession {
    hz: f64,
    total: usize,
    fail_at: Option<usize>,
    real_time: bool,
    finished: Arc<AtomicBool>,
    began: Instant,
    sent: usize,
    stopped: bool,
}

impl CaptureSession for ToneSession {
    fn native_format(&self) -> NativeFormat {
        NativeFormat {
            sample_rate: RATE,
            channels: 1,
        }
    }

    fn read_block(&mut self, out: &mut Vec<f32>) -> Result<bool, SourceError> {
        if self.stopped {
            return Ok(false);
        }
        if self.fail_at.is_some_and(|at| self.sent >= at) {
            return Err(SourceError::stream_failed("the microphone was unplugged"));
        }
        if self.sent >= self.total {
            self.finished.store(true, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(1));
            return Ok(true);
        }
        let due = if self.real_time {
            (self.began.elapsed().as_secs_f64() * f64::from(RATE)) as usize
        } else {
            self.sent + BLOCK_FRAMES
        };
        let end = due.min(self.total).min(self.fail_at.unwrap_or(self.total));
        if end <= self.sent {
            std::thread::sleep(Duration::from_millis(2));
            return Ok(true);
        }
        let step = std::f64::consts::TAU * self.hz / f64::from(RATE);
        out.extend((self.sent..end).map(|i| (0.5 * (step * i as f64).sin()) as f32));
        self.sent = end;
        Ok(true)
    }

    fn stop(&mut self) -> Result<(), SourceError> {
        self.stopped = true;
        Ok(())
    }
}

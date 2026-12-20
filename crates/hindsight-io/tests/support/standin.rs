//! A capture backend that plays samples held in memory as if a device recorded them.

use hindsight_io::{
    CaptureBackend, CaptureRequest, CaptureSession, DeviceChoice, NativeFormat, SourceError,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

/// Frames per block that the stand-in hands out.
pub const BLOCK_FRAMES: usize = 1000;

/// What the stand-in tells the test about its sessions.
#[derive(Default)]
pub struct Probe {
    pub starts: AtomicUsize,
    /// Every sample has been handed to the recorder.
    pub delivered_all: AtomicBool,
    pub stopped: AtomicBool,
}

/// How the stand-in misbehaves, if it does.
#[derive(Clone, Copy, PartialEq)]
pub enum Fault {
    None,
    /// `read_block` fails once this many blocks were delivered.
    FailAfterBlocks(usize),
    /// `read_block` reports the end of the capture without `stop`.
    EndByItself,
    /// `start` fails.
    FailToStart,
}

/// Plays `mono` back as if a device recorded it at `rate` Hz with `channels` channels.
pub struct StandIn {
    mono: Arc<Vec<f32>>,
    format: NativeFormat,
    fault: Fault,
    probe: Arc<Probe>,
}

impl StandIn {
    /// A stand-in that plays `mono` as `channels` identical channels at `sample_rate` Hz.
    pub fn new(mono: Vec<f32>, sample_rate: u32, channels: u16) -> StandIn {
        StandIn {
            mono: Arc::new(mono),
            format: NativeFormat {
                sample_rate,
                channels,
            },
            fault: Fault::None,
            probe: Arc::new(Probe::default()),
        }
    }

    /// A sine of `seconds` at 44.1 kHz stereo.
    pub fn tone(hz: f64, seconds: f64) -> StandIn {
        let rate = 44_100;
        let n = (f64::from(rate) * seconds) as usize;
        let mono = (0..n)
            .map(|i| (0.5 * (std::f64::consts::TAU * hz * i as f64 / f64::from(rate)).sin()) as f32)
            .collect();
        StandIn::new(mono, rate, 2)
    }

    /// The same stand-in, misbehaving as `fault` says.
    pub fn with_fault(mut self, fault: Fault) -> StandIn {
        self.fault = fault;
        self
    }

    /// A handle for observing the sessions after the backend has moved into a source.
    pub fn probe(&self) -> Arc<Probe> {
        Arc::clone(&self.probe)
    }
}

impl CaptureBackend for StandIn {
    fn platform(&self) -> &'static str {
        "test tone"
    }

    fn start(&self, request: &CaptureRequest) -> Result<Box<dyn CaptureSession>, SourceError> {
        assert!(matches!(request.device, DeviceChoice::SystemDefault));
        self.probe.starts.fetch_add(1, Ordering::SeqCst);
        if self.fault == Fault::FailToStart {
            return Err(SourceError::stream_failed(
                "the microphone is blocked by the system",
            ));
        }
        Ok(Box::new(StandInSession {
            mono: Arc::clone(&self.mono),
            format: self.format,
            fault: self.fault,
            probe: Arc::clone(&self.probe),
            frames_sent: 0,
            blocks_sent: 0,
            stopped: false,
        }))
    }
}

/// One playback of a [`StandIn`], block by block.
pub struct StandInSession {
    mono: Arc<Vec<f32>>,
    format: NativeFormat,
    fault: Fault,
    probe: Arc<Probe>,
    frames_sent: usize,
    blocks_sent: usize,
    stopped: bool,
}

impl CaptureSession for StandInSession {
    fn native_format(&self) -> NativeFormat {
        self.format
    }

    fn read_block(&mut self, out: &mut Vec<f32>) -> Result<bool, SourceError> {
        if self.stopped {
            return Ok(false);
        }
        match self.fault {
            Fault::FailAfterBlocks(n) if self.blocks_sent >= n => {
                return Err(SourceError::stream_failed("the microphone was unplugged"));
            }
            Fault::EndByItself if self.blocks_sent >= 3 => return Ok(false),
            _ => {}
        }
        if self.frames_sent >= self.mono.len() {
            self.probe.delivered_all.store(true, Ordering::SeqCst);
            // A live device waits for the next block; an empty one is allowed.
            std::thread::sleep(Duration::from_millis(1));
            return Ok(true);
        }
        let end = (self.frames_sent + BLOCK_FRAMES).min(self.mono.len());
        for &s in &self.mono[self.frames_sent..end] {
            for _ in 0..self.format.channels {
                out.push(s);
            }
        }
        self.frames_sent = end;
        self.blocks_sent += 1;
        if self.frames_sent >= self.mono.len() && self.fault == Fault::None {
            self.probe.delivered_all.store(true, Ordering::SeqCst);
        }
        Ok(true)
    }

    fn stop(&mut self) -> Result<(), SourceError> {
        self.stopped = true;
        self.probe.stopped.store(true, Ordering::SeqCst);
        Ok(())
    }
}

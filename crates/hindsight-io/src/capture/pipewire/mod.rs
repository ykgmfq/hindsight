//! The Linux capture backend, on PipeWire (ADR 0033).
//!
//! The PipeWire objects live on a thread of their own, because they are callback driven and
//! not `Send`, while a [`CaptureSession`] is pull driven and `Send`. The thread copies each
//! buffer into a channel, and `read_block` drains it. Nothing here measures, plays or shows
//! the audio: the only stream is an input stream whose callback copies.

mod blocks;
mod probe;
mod stream;

use super::{CaptureBackend, CaptureRequest, CaptureSession, DeviceChoice, NativeFormat};
use hindsight_audio::SourceError;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::Duration;
use stream::{Block, Quit, Started};

/// How long `read_block` waits for samples. The recorder notices a request to stop only
/// between reads, so this bounds how long a stop takes to show.
const BLOCK_WAIT: Duration = Duration::from_millis(20);

/// The backend for this platform when a server answers and has an input.
///
/// Connects, lists and closes; no input stream is opened (FR-027).
pub(super) fn backend() -> Result<Box<dyn CaptureBackend>, SourceError> {
    probe::probe()?;
    Ok(Box::new(PipewireBackend))
}

/// Records the default input of the PipeWire server.
struct PipewireBackend;

impl CaptureBackend for PipewireBackend {
    fn platform(&self) -> &'static str {
        "pipewire"
    }

    fn start(&self, request: &CaptureRequest) -> Result<Box<dyn CaptureSession>, SourceError> {
        match request.device {
            DeviceChoice::SystemDefault => {}
        }
        let Started {
            format,
            blocks,
            quit,
            thread,
        } = stream::start()?;
        Ok(Box::new(PipewireSession {
            format,
            blocks,
            quit,
            thread: Some(thread),
            stopped: false,
        }))
    }
}

/// One capture: the receiving end of the loop thread.
struct PipewireSession {
    format: NativeFormat,
    blocks: Receiver<Block>,
    quit: pipewire::channel::Sender<Quit>,
    thread: Option<JoinHandle<()>>,
    stopped: bool,
}

impl PipewireSession {
    /// Ends the loop. The thread may already be gone, which is as good.
    fn quit(&mut self) {
        if !self.stopped {
            self.stopped = true;
            let _ = self.quit.send(Quit);
        }
    }
}

impl CaptureSession for PipewireSession {
    fn native_format(&self) -> NativeFormat {
        self.format
    }

    fn read_block(&mut self, out: &mut Vec<f32>) -> Result<bool, SourceError> {
        match self.blocks.recv_timeout(BLOCK_WAIT) {
            Ok(Block::Samples(samples)) => {
                out.extend(samples);
                // Whatever else is already waiting goes in the same block.
                while let Ok(Block::Samples(more)) = self.blocks.try_recv() {
                    out.extend(more);
                }
                Ok(true)
            }
            // The failure comes after every sample that was received before it.
            Ok(Block::Failed(error)) => Err(error),
            Err(RecvTimeoutError::Timeout) => Ok(true),
            // The loop is over: the end of a stop, or a thread that died without saying why.
            Err(RecvTimeoutError::Disconnected) if self.stopped => Ok(false),
            Err(RecvTimeoutError::Disconnected) => {
                Err(SourceError::stream_failed(blocks::DISCONNECTED))
            }
        }
    }

    fn stop(&mut self) -> Result<(), SourceError> {
        self.quit();
        Ok(())
    }
}

impl Drop for PipewireSession {
    fn drop(&mut self) {
        self.quit();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

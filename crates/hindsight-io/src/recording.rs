//! One recording from the audio input, saved as an Opus file.
//!
//! The audio goes in and only a file comes out: nothing here returns a sample, a level, a length or
//! a count, so no screen can show anything of a performance before its take is analysed.
//! The recording runs at [`RECORDING_RATE`] mono, which is Opus's own rate, so saving never resamples.
//!
//! # Threads
//!
//! A [`Recording`] is `Send + Sync` and every method takes `&self`, so it can sit in an `Arc`:
//! one thread may be inside [`Recording::save_to`] while another polls [`Recording::state`],
//! which then says [`RecordingState::Saving`]. Only `start` and `stop` hold the lock while they wait
//! for the input, which takes a few seconds at most.

use crate::capture::{CaptureBackend, Captured, Outcome, Recorder, native_backend, start_recorder};
use crate::opus::{check_opus, write_opus};
use hindsight_audio::SourceError;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

/// The rate of the recorded samples, which is also the rate of the saved file.
const RECORDING_RATE: u32 = 48_000;

/// Why a recording stopped without an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// The player stopped it.
    Player,
    /// It reached the duration limit and stopped by itself.
    LimitReached,
}

/// Where a recording is in its life, without anything derived from the audio.
#[derive(Debug, Clone, PartialEq)]
pub enum RecordingState {
    /// Nothing was started.
    Idle,
    /// The input is streaming.
    Recording,
    /// Finished and not saved yet.
    Stopped(StopReason),
    /// The input was lost or blocked; whether samples were captured before that.
    Failed(SourceError, bool),
    /// The file is being encoded and written.
    Saving,
    /// Written to the player's file.
    Saved,
    /// Dropped.
    Discarded,
}

/// How a finished recording ended.
#[derive(Debug, Clone)]
enum End {
    Stopped(StopReason),
    Failed(SourceError),
}

/// What a finished recording holds until it is saved or dropped.
#[derive(Debug, Clone)]
struct Held {
    /// Shared so that a save works on them without the lock, and a failed save keeps them.
    samples: Arc<[f32]>,
    end: End,
}

impl Held {
    fn from_captured(captured: Captured) -> Held {
        let end = match captured.outcome {
            Outcome::Stopped => End::Stopped(StopReason::Player),
            Outcome::LimitReached => End::Stopped(StopReason::LimitReached),
            Outcome::Failed(e) => End::Failed(e),
        };
        Held {
            samples: captured.samples.into(),
            end,
        }
    }

    /// A failure with nothing captured leaves nothing to save.
    fn is_savable(&self) -> bool {
        matches!(self.end, End::Stopped(_)) || !self.samples.is_empty()
    }
}

enum Phase {
    Idle,
    Recording(Recorder),
    Ended(Held),
    /// The samples are with the saving thread, which puts them back when the write fails.
    Saving,
    Saved,
    Discarded,
}

/// One recording of the system's audio input.
///
/// See the module documentation for the rules and the threading.
pub struct Recording {
    backend: Box<dyn CaptureBackend>,
    limit_seconds: Option<u32>,
    encoder_missing: bool,
    phase: Mutex<Phase>,
}

impl Recording {
    /// A recording on the native backend, with an optional duration limit in seconds.
    ///
    /// The audio server is probed and no input is opened.
    ///
    /// # Errors
    ///
    /// `Unavailable` with the platform's own message when there is no server or no input.
    pub fn native(limit_seconds: Option<u32>) -> Result<Recording, SourceError> {
        native_backend().map(|backend| Recording::with_backend(backend, limit_seconds))
    }

    /// A recording on `backend`, for tests and tools; nothing is opened.
    pub fn with_backend(backend: Box<dyn CaptureBackend>, limit_seconds: Option<u32>) -> Recording {
        Recording {
            backend,
            limit_seconds,
            encoder_missing: false,
            phase: Mutex::new(Phase::Idle),
        }
    }

    /// Makes `start` behave as on a system whose FFmpeg cannot write Opus.
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub fn without_opus_encoder(mut self) -> Recording {
        self.encoder_missing = true;
        self
    }

    /// Open the input and begin: `Idle` to `Recording`.
    ///
    /// Returns once the input is streaming. A recording starts once.
    ///
    /// # Errors
    ///
    /// `Unavailable` when this system cannot write Opus, checked before any input opens;
    /// `StreamFailed` when the input is missing or blocked; `Internal` when it was started before.
    /// The state stays `Idle` after the first two.
    pub fn start(&self) -> Result<(), SourceError> {
        let mut phase = self.lock();
        if !matches!(*phase, Phase::Idle) {
            return Err(SourceError::internal(
                "a recording starts once, and this one was started already",
            ));
        }
        if self.encoder_missing {
            return Err(opus_missing());
        }
        check_opus()?;
        let recorder = start_recorder(&*self.backend, RECORDING_RATE, self.limit_seconds)?;
        *phase = Phase::Recording(recorder);
        Ok(())
    }

    /// Stop the player's recording: `Recording` to `Stopped`.
    ///
    /// A recording that already stopped by itself is `Ok` when it stopped at its limit,
    /// and the input's error when it was lost.
    ///
    /// # Errors
    ///
    /// The reason of a lost input, in which case the state is `Failed`; `Internal` when nothing runs.
    pub fn stop(&self) -> Result<(), SourceError> {
        let mut phase = self.lock();
        let held = match std::mem::replace(&mut *phase, Phase::Idle) {
            Phase::Recording(recorder) => {
                recorder.request_stop();
                Held::from_captured(recorder.finish())
            }
            Phase::Ended(held) => held,
            other => {
                *phase = other;
                return Err(SourceError::internal("no recording is running"));
            }
        };
        let result = match &held.end {
            End::Stopped(_) => Ok(()),
            End::Failed(e) => Err(e.clone()),
        };
        *phase = Phase::Ended(held);
        result
    }

    /// Where the recording is. It notices a recording that stopped by itself, at its limit or by
    /// losing the input, without any call.
    pub fn state(&self) -> RecordingState {
        let mut phase = self.lock();
        settle(&mut phase);
        match &*phase {
            Phase::Idle => RecordingState::Idle,
            Phase::Recording(_) => RecordingState::Recording,
            Phase::Ended(Held {
                end: End::Stopped(reason),
                ..
            }) => RecordingState::Stopped(*reason),
            Phase::Ended(Held {
                end: End::Failed(e),
                samples,
            }) => RecordingState::Failed(e.clone(), !samples.is_empty()),
            Phase::Saving => RecordingState::Saving,
            Phase::Saved => RecordingState::Saved,
            Phase::Discarded => RecordingState::Discarded,
        }
    }

    /// Encode the recording as an Opus file at `path`: `Stopped`, or `Failed` with audio, to `Saved`.
    ///
    /// It runs on the calling thread, and the state is `Saving` meanwhile.
    ///
    /// # Errors
    ///
    /// `Internal` when the file cannot be written, with the reason in the message; the state and the
    /// samples are then as they were, so another path can be tried. `Unavailable` when this system
    /// cannot write Opus. `Internal` as well when there is nothing to save yet, or a save is running.
    pub fn save_to(&self, path: &Path) -> Result<(), SourceError> {
        let held = {
            let mut phase = self.lock();
            settle(&mut phase);
            let held = match std::mem::replace(&mut *phase, Phase::Idle) {
                Phase::Ended(held) if held.is_savable() => held,
                other => {
                    let why = refusal(&other);
                    *phase = other;
                    return Err(SourceError::internal(why));
                }
            };
            *phase = Phase::Saving;
            held
        };

        // Back to what it was unless the file is written, also if the encoder panics.
        let mut restore = Restore {
            recording: self,
            held: Some(held),
        };
        let samples = Arc::clone(&restore.held.as_ref().expect("held until restored").samples);
        write_opus(path, &samples)?;
        restore.held = None;
        *self.lock() = Phase::Saved;
        Ok(())
    }

    /// Drop the recording: `Idle`, `Stopped` or `Failed` to `Discarded`.
    ///
    /// # Errors
    ///
    /// `Internal` while it records (stop it first), while it saves, and after it was saved.
    pub fn discard(&self) -> Result<(), SourceError> {
        let mut phase = self.lock();
        settle(&mut phase);
        match &*phase {
            Phase::Idle | Phase::Ended(_) | Phase::Discarded => {
                *phase = Phase::Discarded;
                Ok(())
            }
            other => Err(SourceError::internal(refusal(other))),
        }
    }

    /// The phase, usable even after a panic while it was held.
    fn lock(&self) -> MutexGuard<'_, Phase> {
        self.phase.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl std::fmt::Debug for Recording {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recording")
            .field("platform", &self.backend.platform())
            .field("state", &self.state())
            .finish()
    }
}

/// Puts a recording back to `Ended` when a save ends without the file.
struct Restore<'a> {
    recording: &'a Recording,
    held: Option<Held>,
}

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        if let Some(held) = self.held.take() {
            *self.recording.lock() = Phase::Ended(held);
        }
    }
}

/// Move a recorder that ended on its own, by the limit or by a failure, to `Ended`.
fn settle(phase: &mut Phase) {
    if matches!(phase, Phase::Recording(r) if r.has_stopped())
        && let Phase::Recording(recorder) = std::mem::replace(phase, Phase::Idle)
    {
        *phase = Phase::Ended(Held::from_captured(recorder.finish()));
    }
}

/// Why `save_to` or `discard` does not apply in `phase`.
fn refusal(phase: &Phase) -> &'static str {
    match phase {
        Phase::Idle => "nothing was recorded yet",
        Phase::Recording(_) => "the recording is still running, so stop it first",
        Phase::Ended(_) => {
            "the input was lost before anything was captured, so there is nothing to save"
        }
        Phase::Saving => "the recording is being saved right now",
        Phase::Saved => "the recording was saved already",
        Phase::Discarded => "the recording was discarded",
    }
}

fn opus_missing() -> SourceError {
    SourceError::unavailable("this system's FFmpeg cannot write Opus")
}

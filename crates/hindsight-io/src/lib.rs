//! Audio sources for the engine: media files through FFmpeg, live capture (the interface, and the PipeWire backend on Linux),
//! and the recording that saves a capture as an Opus file.
//!
//! Everything of [`hindsight_audio`] is re-exported, so a client imports from one place.
//! This is the only crate of the workspace that links a multimedia or audio-device library.

mod capture;
mod convert;
mod file;
mod opus;
mod recording;
#[cfg(feature = "test-hooks")]
mod tone;

pub use capture::{
    CaptureBackend, CaptureRequest, CaptureSession, CaptureSource, CaptureState, DeviceChoice,
    NativeFormat,
};
pub use file::{DecoderVersions, FileSource, decoder_versions};
pub use hindsight_audio::*;
pub use opus::check_opus;
pub use recording::{Recording, RecordingState, StopReason};
#[cfg(feature = "test-hooks")]
#[doc(hidden)]
pub use tone::ToneBackend;

/// Writes the saved-recording file; only the tests of this crate call it directly (`Recording` is its caller).
#[cfg(feature = "test-hooks")]
#[doc(hidden)]
pub use opus::write_opus;

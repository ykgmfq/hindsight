//! Audio sources for the engine: media files through FFmpeg, and live capture (the interface, and the PipeWire backend on Linux).
//!
//! Everything of [`hindsight_audio`] is re-exported, so a client imports from one place.
//! This is the only crate of the workspace that links a multimedia or audio-device library.

mod capture;
mod convert;
mod file;

pub use capture::{
    CaptureBackend, CaptureRequest, CaptureSession, CaptureSource, CaptureState, DeviceChoice,
    NativeFormat,
};
pub use file::{DecoderVersions, FileSource, decoder_versions};
pub use hindsight_audio::*;

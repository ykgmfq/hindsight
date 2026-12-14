//! Audio sources for the engine: media files through FFmpeg, and the capture interface.
//!
//! Everything of [`hindsight_audio`] is re-exported, so a client imports from one place.
//! This is the only crate of the workspace that links a multimedia library.

mod capture;
mod convert;
mod file;

pub use capture::{
    CaptureBackend, CaptureRequest, CaptureSession, CaptureSource, CaptureState, DeviceChoice,
    NativeFormat,
};
pub use file::{DecoderVersions, FileSource, decoder_versions};
pub use hindsight_audio::*;

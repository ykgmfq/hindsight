//! The capture backend of the platform this build targets.

use super::CaptureBackend;
use hindsight_audio::SourceError;

/// The backend of this platform, or why there is none.
///
/// Selection opens no audio input. A backend is one module per `target_os` next to this file,
/// returned from here under the matching `cfg`.
pub(crate) fn native_backend() -> Result<Box<dyn CaptureBackend>, SourceError> {
    #[cfg(target_os = "linux")]
    {
        super::pipewire::backend()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err(SourceError::unavailable(
            "audio capture is not available on this build",
        ))
    }
}

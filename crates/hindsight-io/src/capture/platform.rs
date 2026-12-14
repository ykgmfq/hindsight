//! The capture backend of the platform this build targets.

use super::CaptureBackend;

/// The backend of this platform, or `None` when the build has none.
///
/// No target has a backend, so nothing here can open an audio input.
/// A backend is one module per `target_os` next to this file, returned from here under the matching `cfg`.
pub(crate) fn native_backend() -> Option<Box<dyn CaptureBackend>> {
    None
}

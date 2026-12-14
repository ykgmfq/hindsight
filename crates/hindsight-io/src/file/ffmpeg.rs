//! FFmpeg set-up and version reporting for the file source.

use serde::{Deserialize, Serialize};
use std::sync::Once;

static INIT: Once = Once::new();

/// Initialise FFmpeg once and silence its logging.
pub(crate) fn init() {
    INIT.call_once(|| {
        let _ = ffmpeg_next::init();
        ffmpeg_next::util::log::set_level(ffmpeg_next::util::log::Level::Quiet);
    });
}

/// Format a packed FFmpeg version number as `major.minor.micro`.
fn fmt_version(v: u32) -> String {
    format!("{}.{}.{}", v >> 16, (v >> 8) & 0xff, v & 0xff)
}

/// FFmpeg library versions in use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecoderVersions {
    /// libavformat version.
    pub libavformat: String,
    /// libavcodec version.
    pub libavcodec: String,
    /// libswresample version.
    pub libswresample: String,
}

/// The FFmpeg library versions in use.
pub fn decoder_versions() -> DecoderVersions {
    DecoderVersions {
        libavformat: fmt_version(ffmpeg_next::format::version()),
        libavcodec: fmt_version(ffmpeg_next::codec::version()),
        libswresample: fmt_version(ffmpeg_next::software::resampling::version()),
    }
}

/// The libavcodec version, which is what `Versions.decoder` records for a file.
pub(crate) fn libavcodec_version() -> String {
    decoder_versions().libavcodec
}

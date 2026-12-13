//! Take media: copying, probing and decoding with FFmpeg.

// `decode` is called by the analysis pipeline (T065).
#![allow(dead_code)]

pub(crate) mod copy;
pub(crate) mod decode;
pub(crate) mod probe;

use crate::types::DecoderVersions;
use std::sync::Once;

static INIT: Once = Once::new();

/// Initialise FFmpeg once and silence its logging.
pub(crate) fn init() {
    INIT.call_once(|| {
        let _ = ffmpeg_next::init();
        ffmpeg_next::util::log::set_level(ffmpeg_next::util::log::Level::Quiet);
    });
}

fn fmt_version(v: u32) -> String {
    format!("{}.{}.{}", v >> 16, (v >> 8) & 0xff, v & 0xff)
}

/// The FFmpeg library versions in use.
pub(crate) fn decoder_versions() -> DecoderVersions {
    DecoderVersions {
        libavformat: fmt_version(ffmpeg_next::format::version()),
        libavcodec: fmt_version(ffmpeg_next::codec::version()),
        libswresample: fmt_version(ffmpeg_next::software::resampling::version()),
    }
}

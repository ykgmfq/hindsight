//! Errors of the audio source API.
//!
//! The engine maps each kind to its own error or analysis result (data-model.md `SourceError`).

use serde_json::Value;

/// The category of a source failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SourceErrorKind {
    /// The path is not a local regular file.
    InvalidPath,
    /// The input is larger than `Limits::max_bytes`.
    TooLarge,
    /// The input is longer than `Limits::max_seconds`.
    TooLong,
    /// The input changed while it was being read.
    SourceChanged,
    /// Reading was interrupted.
    Interrupted,
    /// The input cannot be read as audio or video.
    UndecodableMedia,
    /// The input has no audio track.
    NoAudioTrack,
    /// A stream failed after it had started.
    StreamFailed,
    /// A stream ended before its announced length.
    StreamEndedEarly,
    /// A stream is not in the seam format, or yielded an invalid chunk.
    FormatMismatch,
    /// The stored copy of a file is missing or altered.
    StoredCopyChanged,
    /// The source is still being captured.
    StillCapturing,
    /// No capture backend exists on this platform.
    Unavailable,
    /// A bug or an unexpected condition in the source.
    Internal,
}

impl SourceErrorKind {
    /// The stable snake_case name of the kind.
    pub fn reason(self) -> &'static str {
        match self {
            Self::InvalidPath => "invalid_path",
            Self::TooLarge => "too_large",
            Self::TooLong => "too_long",
            Self::SourceChanged => "source_changed",
            Self::Interrupted => "interrupted",
            Self::UndecodableMedia => "undecodable_media",
            Self::NoAudioTrack => "no_audio_track",
            Self::StreamFailed => "stream_failed",
            Self::StreamEndedEarly => "stream_ended_early",
            Self::FormatMismatch => "format_mismatch",
            Self::StoredCopyChanged => "stored_copy_changed",
            Self::StillCapturing => "still_capturing",
            Self::Unavailable => "unavailable",
            Self::Internal => "internal",
        }
    }
}

/// A source failure: a stable kind, a message that names the offending input, and optional detail.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("{}: {message}", kind.reason())]
pub struct SourceError {
    /// The category.
    pub kind: SourceErrorKind,
    /// A specific message that names the offending input.
    pub message: String,
    /// Per-kind structured data.
    pub detail: Option<Value>,
}

impl SourceError {
    /// An error of `kind` without detail.
    pub fn new(kind: SourceErrorKind, message: impl Into<String>) -> SourceError {
        SourceError {
            kind,
            message: message.into(),
            detail: None,
        }
    }

    /// An error of `kind` with structured detail.
    pub fn with_detail(
        kind: SourceErrorKind,
        message: impl Into<String>,
        detail: Value,
    ) -> SourceError {
        SourceError {
            kind,
            message: message.into(),
            detail: Some(detail),
        }
    }
}

macro_rules! constructors {
    ($($(#[$doc:meta])* $name:ident => $kind:ident),* $(,)?) => {
        impl SourceError {
            $(
                $(#[$doc])*
                pub fn $name(message: impl Into<String>) -> SourceError {
                    SourceError::new(SourceErrorKind::$kind, message)
                }
            )*
        }
    };
}

constructors! {
    /// A [`SourceErrorKind::InvalidPath`] error.
    invalid_path => InvalidPath,
    /// A [`SourceErrorKind::TooLarge`] error.
    too_large => TooLarge,
    /// A [`SourceErrorKind::TooLong`] error.
    too_long => TooLong,
    /// A [`SourceErrorKind::SourceChanged`] error.
    source_changed => SourceChanged,
    /// A [`SourceErrorKind::Interrupted`] error.
    interrupted => Interrupted,
    /// A [`SourceErrorKind::UndecodableMedia`] error.
    undecodable_media => UndecodableMedia,
    /// A [`SourceErrorKind::NoAudioTrack`] error.
    no_audio_track => NoAudioTrack,
    /// A [`SourceErrorKind::StreamFailed`] error.
    stream_failed => StreamFailed,
    /// A [`SourceErrorKind::StreamEndedEarly`] error.
    stream_ended_early => StreamEndedEarly,
    /// A [`SourceErrorKind::FormatMismatch`] error.
    format_mismatch => FormatMismatch,
    /// A [`SourceErrorKind::StoredCopyChanged`] error.
    stored_copy_changed => StoredCopyChanged,
    /// A [`SourceErrorKind::StillCapturing`] error.
    still_capturing => StillCapturing,
    /// A [`SourceErrorKind::Unavailable`] error.
    unavailable => Unavailable,
    /// A [`SourceErrorKind::Internal`] error.
    internal => Internal,
}

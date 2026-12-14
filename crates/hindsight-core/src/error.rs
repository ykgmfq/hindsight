//! The engine's error type. Every error has a stable, machine-readable [`ErrorKind`].

use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Value, json};

/// Result alias used across the engine.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Stable error categories. The JSON `reason` is the snake_case name.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// An argument is malformed (for example an unknown id format).
    InvalidArgument,
    /// Unknown score, take, analysis or report id.
    NotFound,
    /// Path is not absolute, does not exist, is not a regular file, or is not readable.
    InvalidPath,
    /// File is not valid MusicXML / MXL.
    InvalidScore,
    /// Sidecar does not match the OMR sidecar schema.
    InvalidSidecar,
    /// Several parts and none identifiable as cello; pass `part_id`.
    AmbiguousPart,
    /// Identical score already imported.
    DuplicateScore,
    /// Score failed the time-signature check; it cannot be analysed.
    ScoreInconsistent,
    /// Take is still receiving its media; no analysis or report is available.
    TakeNotComplete,
    /// Take already has its media; it cannot be replaced.
    MediaAlreadyComplete,
    /// A media copy for this take is already running.
    MediaInProgress,
    /// No decoder could read the file.
    UndecodableMedia,
    /// The file has no audio track to analyse.
    NoAudioTrack,
    /// File exceeds the configured size limit.
    TooLarge,
    /// Audio exceeds the configured duration limit.
    TooLong,
    /// Reading the file failed part-way; the partial copy was discarded.
    Interrupted,
    /// The file changed while being copied (still being written?).
    SourceChanged,
    /// The source is still being captured; it can be attached after it ends.
    SourceNotFinished,
    /// No successful analysis yet.
    AnalysisNotReady,
    /// Ear training is on: submit a rating first.
    RatingRequired,
    /// Rating must be one of poor, average, above_average.
    InvalidRating,
    /// The report was already shown; the rating can no longer change.
    RatingLocked,
    /// Unexpected engine failure; the take and score are unchanged.
    Internal,
}

impl ErrorKind {
    /// Every kind, in contract order.
    pub const ALL: [ErrorKind; 23] = [
        ErrorKind::InvalidArgument,
        ErrorKind::NotFound,
        ErrorKind::InvalidPath,
        ErrorKind::InvalidScore,
        ErrorKind::InvalidSidecar,
        ErrorKind::AmbiguousPart,
        ErrorKind::DuplicateScore,
        ErrorKind::ScoreInconsistent,
        ErrorKind::TakeNotComplete,
        ErrorKind::MediaAlreadyComplete,
        ErrorKind::MediaInProgress,
        ErrorKind::UndecodableMedia,
        ErrorKind::NoAudioTrack,
        ErrorKind::TooLarge,
        ErrorKind::TooLong,
        ErrorKind::Interrupted,
        ErrorKind::SourceChanged,
        ErrorKind::SourceNotFinished,
        ErrorKind::AnalysisNotReady,
        ErrorKind::RatingRequired,
        ErrorKind::InvalidRating,
        ErrorKind::RatingLocked,
        ErrorKind::Internal,
    ];

    /// The stable snake_case reason string.
    pub fn reason(self) -> &'static str {
        match self {
            ErrorKind::InvalidArgument => "invalid_argument",
            ErrorKind::NotFound => "not_found",
            ErrorKind::InvalidPath => "invalid_path",
            ErrorKind::InvalidScore => "invalid_score",
            ErrorKind::InvalidSidecar => "invalid_sidecar",
            ErrorKind::AmbiguousPart => "ambiguous_part",
            ErrorKind::DuplicateScore => "duplicate_score",
            ErrorKind::ScoreInconsistent => "score_inconsistent",
            ErrorKind::TakeNotComplete => "take_not_complete",
            ErrorKind::MediaAlreadyComplete => "media_already_complete",
            ErrorKind::MediaInProgress => "media_in_progress",
            ErrorKind::UndecodableMedia => "undecodable_media",
            ErrorKind::NoAudioTrack => "no_audio_track",
            ErrorKind::TooLarge => "too_large",
            ErrorKind::TooLong => "too_long",
            ErrorKind::Interrupted => "interrupted",
            ErrorKind::SourceChanged => "source_changed",
            ErrorKind::SourceNotFinished => "source_not_finished",
            ErrorKind::AnalysisNotReady => "analysis_not_ready",
            ErrorKind::RatingRequired => "rating_required",
            ErrorKind::InvalidRating => "invalid_rating",
            ErrorKind::RatingLocked => "rating_locked",
            ErrorKind::Internal => "internal",
        }
    }
}

impl std::fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.reason())
    }
}

/// An engine error: a stable kind, a specific human-readable message and optional structured
/// detail.
#[derive(Debug, Clone, thiserror::Error)]
#[error("{}: {message}", kind.reason())]
pub struct Error {
    /// The stable category.
    pub kind: ErrorKind,
    /// A specific message that names the offending input (FR-021).
    pub message: String,
    /// Per-reason structured data (`Value::Null` when there is none).
    pub detail: Value,
}

impl Error {
    /// An error without detail.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Error {
        Error {
            kind,
            message: message.into(),
            detail: Value::Null,
        }
    }

    /// An error with structured detail.
    pub fn with_detail(kind: ErrorKind, message: impl Into<String>, detail: Value) -> Error {
        Error {
            kind,
            message: message.into(),
            detail,
        }
    }

    /// An `invalid_argument` error.
    pub(crate) fn invalid_argument(message: impl Into<String>) -> Error {
        Error::new(ErrorKind::InvalidArgument, message)
    }

    /// A `not_found` error for an unknown id of kind `what`.
    pub(crate) fn not_found(what: &str, id: impl std::fmt::Display) -> Error {
        Error::with_detail(
            ErrorKind::NotFound,
            format!("no {what} with id {id}"),
            json!({ "kind": what, "id": id.to_string() }),
        )
    }

    /// An `invalid_path` error that names the path.
    pub(crate) fn invalid_path(path: &std::path::Path, why: impl std::fmt::Display) -> Error {
        Error::with_detail(
            ErrorKind::InvalidPath,
            format!("{}: {why}", path.display()),
            json!({ "path": path.display().to_string() }),
        )
    }

    /// An `internal` error.
    pub(crate) fn internal(message: impl Into<String>) -> Error {
        Error::new(ErrorKind::Internal, message)
    }

    /// The error every method returns after the engine was shut down.
    pub(crate) fn shut_down() -> Error {
        Error::new(ErrorKind::Internal, "engine shut down")
    }
}

impl Serialize for Error {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let len = if self.detail.is_null() { 2 } else { 3 };
        let mut map = serializer.serialize_map(Some(len))?;
        map.serialize_entry("reason", self.kind.reason())?;
        map.serialize_entry("message", &self.message)?;
        if !self.detail.is_null() {
            map.serialize_entry("detail", &self.detail)?;
        }
        map.end()
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::internal(format!("I/O error: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasons_are_unique_snake_case_and_in_schema() {
        let schema: Value = serde_json::from_str(include_str!(
            "../../../specs/001-headless-backend/contracts/hindsight-types.schema.json"
        ))
        .unwrap();
        let allowed: Vec<String> = schema["$defs"]["Error"]["properties"]["reason"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        for k in ErrorKind::ALL {
            assert!(
                allowed.contains(&k.reason().to_string()),
                "{k:?} missing from schema"
            );
            let ser = serde_json::to_value(k).unwrap();
            assert_eq!(ser, Value::String(k.reason().to_string()));
        }
        assert_eq!(allowed.len(), ErrorKind::ALL.len());
    }

    #[test]
    fn serialises_as_schema_error() {
        let e = Error::with_detail(
            ErrorKind::DuplicateScore,
            "dup",
            json!({"existing_score_id": "scr_x"}),
        );
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["reason"], "duplicate_score");
        assert_eq!(v["detail"]["existing_score_id"], "scr_x");
        let e2 = Error::new(ErrorKind::NotFound, "x");
        assert!(serde_json::to_value(&e2).unwrap().get("detail").is_none());
        assert_eq!(e.to_string(), "duplicate_score: dup");
    }
}

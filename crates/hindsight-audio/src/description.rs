//! What a source tells the engine about itself, and what the engine tells the source.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Bounds that a source must respect (FR-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The largest input in bytes.
    pub max_bytes: u64,
    /// The longest input in seconds.
    pub max_seconds: u32,
}

/// What the engine hands to [`AudioSource::prepare`](crate::AudioSource::prepare).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceContext {
    /// The bounds for this take.
    pub limits: Limits,
    /// Where a source that keeps a copy puts it.
    pub store_path: PathBuf,
}

/// What kind of source a take came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SourceKind {
    /// A media file.
    File,
    /// Samples in memory.
    Memory,
    /// A finished capture.
    Capture,
}

/// The verified copy that a file source keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCopy {
    /// Where the copy lives.
    pub path: PathBuf,
    /// Its size in bytes.
    pub size_bytes: u64,
    /// Its SHA-256, lowercase hex.
    pub sha256: String,
}

/// Facts about a source, read without decoding audio (Principle I).
#[derive(Debug, Clone, PartialEq)]
pub struct SourceDescription {
    /// The kind of source.
    pub kind: SourceKind,
    /// The file's absolute path, or a short name for other sources.
    pub label: String,
    /// The container format name, `"memory"` or `"capture"`.
    pub container: String,
    /// Announced or estimated duration.
    pub duration_seconds: f64,
    /// The exact sample count at the seam, when the source knows it (research R8).
    pub exact_samples: Option<u64>,
    /// Whether the input has a video stream.
    pub has_video: bool,
    /// The number of audio tracks; `0` for sources without tracks.
    pub audio_track_count: usize,
    /// The track used and why.
    pub audio_track: Option<AudioTrack>,
    /// The kept copy, if any.
    pub stored: Option<StoredCopy>,
}

/// Why an audio stream was chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectionReason {
    /// The stream carries the `default` disposition.
    DefaultDisposition,
    /// The first audio stream in the file.
    FirstAudioStream,
}

/// The audio stream used for analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioTrack {
    /// Stream index in the container.
    pub stream_index: usize,
    /// Codec name.
    pub codec: String,
    /// Channel count.
    pub channels: u32,
    /// Sample rate in Hz.
    pub sample_rate: u32,
    /// Language tag, if any.
    pub language: Option<String>,
    /// Stream title, if any.
    pub title: Option<String>,
    /// Whether the stream is flagged default.
    pub is_default: bool,
    /// Why this stream was chosen.
    pub selection_reason: SelectionReason,
}

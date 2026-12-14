//! Public serialisable types. Their JSON form is specified in
//! `contracts/hindsight-types.schema.json`, under `$defs` with the same name.

use crate::error::{Error, ErrorKind, Result};
use crate::score::model::{
    Consistency, Measure, PartInfo, Provenance, ReviewEntry, ScoreNote, ScoreSource, Section,
    Unfolded, Warning,
};
use crate::score::notation::Notation;
use num_rational::Ratio;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

// ---------------------------------------------------------------------------------------------
// Identifiers
// ---------------------------------------------------------------------------------------------

/// The only source of randomness in the crate: identifiers never enter an analysis computation
/// (ADR 0007).
fn random_hex() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident, $prefix:literal, $what:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            /// A fresh random id.
            #[allow(dead_code)]
            pub(crate) fn generate() -> Self {
                $name(format!(concat!($prefix, "{}"), random_hex()))
            }

            /// The id as a string slice.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl FromStr for $name {
            type Err = Error;
            fn from_str(s: &str) -> Result<Self> {
                let ok = s.strip_prefix($prefix).is_some_and(|h| {
                    h.len() == 32 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                });
                if ok {
                    Ok($name(s.to_string()))
                } else {
                    Err(Error::with_detail(
                        ErrorKind::InvalidArgument,
                        format!(
                            concat!("malformed ", $what, " id `{}`: expected `", $prefix, "` followed by 32 lowercase hex digits"),
                            s
                        ),
                        serde_json::json!({ "argument": concat!($what, "_id"), "value": s }),
                    ))
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
                let s = String::deserialize(d)?;
                s.parse().map_err(serde::de::Error::custom)
            }
        }
    };
}

id_type!(
    /// Identifies an imported score (`scr_` + 32 hex digits).
    ScoreId,
    "scr_",
    "score"
);
id_type!(
    /// Identifies a take (`tak_` + 32 hex digits).
    TakeId,
    "tak_",
    "take"
);
id_type!(
    /// Identifies an analysis run (`ana_` + 32 hex digits).
    AnalysisId,
    "ana_",
    "analysis"
);
id_type!(
    /// Identifies a report (`rep_` + 32 hex digits).
    ReportId,
    "rep_",
    "report"
);

// ---------------------------------------------------------------------------------------------
// Shared value types
// ---------------------------------------------------------------------------------------------

/// A score's review status (Principle VI).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    /// Not checked against the printed score.
    Unreviewed,
    /// Checked and found correct.
    Checked,
    /// Checked and corrected.
    Corrected,
}

impl ReviewStatus {
    /// The snake_case name.
    pub fn as_str(self) -> &'static str {
        match self {
            ReviewStatus::Unreviewed => "unreviewed",
            ReviewStatus::Checked => "checked",
            ReviewStatus::Corrected => "corrected",
        }
    }
}

impl fmt::Display for ReviewStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ReviewStatus {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "unreviewed" => Ok(ReviewStatus::Unreviewed),
            "checked" => Ok(ReviewStatus::Checked),
            "corrected" => Ok(ReviewStatus::Corrected),
            other => Err(Error::invalid_argument(format!(
                "unknown review status `{other}`: use unreviewed, checked or corrected"
            ))),
        }
    }
}

/// An exact rational number of quarter notes, serialised as `"3/2"` (or `"3"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Rational(pub Ratio<i64>);

impl Rational {
    /// Build `n/d`.
    pub fn new(n: i64, d: i64) -> Rational {
        Rational(Ratio::new(n, d))
    }
    /// The value as a float.
    pub fn to_f64(self) -> f64 {
        *self.0.numer() as f64 / *self.0.denom() as f64
    }
}

impl From<Ratio<i64>> for Rational {
    fn from(r: Ratio<i64>) -> Self {
        Rational(r)
    }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if *self.0.denom() == 1 {
            write!(f, "{}", self.0.numer())
        } else {
            write!(f, "{}/{}", self.0.numer(), self.0.denom())
        }
    }
}

impl FromStr for Rational {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        let bad = || Error::invalid_argument(format!("`{s}` is not a rational like 3/2"));
        let (n, d) = match s.split_once('/') {
            Some((n, d)) => (n, d),
            None => (s, "1"),
        };
        let n: i64 = n.parse().map_err(|_| bad())?;
        let d: i64 = d.parse().map_err(|_| bad())?;
        if d == 0 {
            return Err(bad());
        }
        Ok(Rational::new(n, d))
    }
}

impl Serialize for Rational {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Rational {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// An RFC 3339 UTC timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(time::OffsetDateTime);

impl Timestamp {
    /// The current time, truncated to microseconds.
    pub fn now() -> Timestamp {
        let t = time::OffsetDateTime::now_utc();
        let t = t
            .replace_nanosecond(t.nanosecond() / 1000 * 1000)
            .unwrap_or(t);
        Timestamp(t)
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = self
            .0
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(|_| fmt::Error)?;
        f.write_str(&s)
    }
}

impl FromStr for Timestamp {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
            .map(|t| Timestamp(t.to_offset(time::UtcOffset::UTC)))
            .map_err(|e| {
                Error::invalid_argument(format!("`{s}` is not an RFC 3339 timestamp ({e})"))
            })
    }
}

impl Serialize for Timestamp {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// A machine-readable reason with a human-readable message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reason {
    /// Stable snake_case code.
    pub code: String,
    /// Specific message.
    pub message: String,
}

impl Reason {
    /// A reason with the given code and message.
    pub(crate) fn new(code: &str, message: impl Into<String>) -> Reason {
        Reason {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

/// The fixed intonation reference named in every report (ADR 0006).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reference {
    /// `melodic-pythagorean-a`.
    pub id: String,
    /// Reference version.
    pub version: u32,
    /// Display name.
    pub name: String,
}

impl Reference {
    /// The one reference this version of the engine measures against.
    pub fn melodic_pythagorean_a() -> Reference {
        Reference {
            id: "melodic-pythagorean-a".to_string(),
            version: 1,
            name: "Melodic intonation (Pythagorean, spelling-aware, anchored at A)".to_string(),
        }
    }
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

/// Versions of the engine and its parts (`engine.info`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemInfo {
    /// `hindsight_core::API_VERSION`.
    pub api_version: String,
    /// Version of the analysis algorithms and constants.
    pub analysis_version: String,
    /// The intonation reference.
    pub reference: Reference,
    /// FFmpeg library versions.
    pub decoder: DecoderVersions,
}

/// Engine settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Ear training: a rating is required before a take report is shown.
    pub ear_training_enabled: bool,
}

/// A partial settings change. Fields left as `None` are kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SettingsUpdate {
    /// The ear-training flag to set.
    pub ear_training_enabled: Option<bool>,
}

/// Serde helpers that round floats when serialising (ADR 0007), so the canonical JSON that
/// is hashed is stable across platforms.
pub(crate) mod round {
    use serde::Serializer;

    /// `x` rounded to a multiple of `1 / scale`, with non-finite values and negative zero as 0.
    fn r(x: f64, scale: f64) -> f64 {
        if !x.is_finite() {
            return 0.0;
        }
        let v = (x * scale).round() / scale;
        if v == 0.0 { 0.0 } else { v }
    }

    macro_rules! rounder {
        ($name:ident, $name_opt:ident, $scale:expr) => {
            #[allow(dead_code)]
            pub fn $name<S: Serializer>(x: &f64, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_f64(r(*x, $scale))
            }
            #[allow(dead_code)]
            pub fn $name_opt<S: Serializer>(x: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
                match x {
                    Some(v) => s.serialize_f64(r(*v, $scale)),
                    None => s.serialize_none(),
                }
            }
        };
    }

    // cents and generic statistics: 0.01
    rounder!(cents, cents_opt, 100.0);
    // milliseconds: 0.1
    rounder!(ms, ms_opt, 10.0);
    // seconds and ratios: 0.0001
    rounder!(sec, sec_opt, 10_000.0);

    /// Round to `scale` without serialising (used by digests and tests).
    #[allow(dead_code)]
    pub fn to(x: f64, scale: f64) -> f64 {
        r(x, scale)
    }
}

// ---------------------------------------------------------------------------------------------
// Scores (US1)
// ---------------------------------------------------------------------------------------------

/// A score without its structure (as returned by `import_score`, `scores` and `set_review_status`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoreSummary {
    /// Identifier.
    pub id: ScoreId,
    /// Title.
    pub title: String,
    /// Where the score came from on disk.
    pub source: ScoreSource,
    /// The part analysed.
    pub part: PartInfo,
    /// Provenance (Principle VI).
    pub provenance: Provenance,
    /// Current review status.
    pub review_status: ReviewStatus,
    /// Every review status, oldest first.
    pub review_history: Vec<ReviewEntry>,
    /// Result of the time-signature check.
    pub consistency: Consistency,
    /// Number of written measures.
    pub measure_count: usize,
    /// Number of written notes.
    pub note_count: usize,
    /// Number of sections.
    pub section_count: usize,
    /// Number of takes recorded against this score.
    pub take_count: usize,
    /// Import warnings.
    pub warnings: Vec<Warning>,
    /// When the score was imported.
    pub imported_at: Timestamp,
}

/// A score: its summary plus the structure that `include` asked for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Score {
    /// The summary fields.
    #[serde(flatten)]
    pub summary: ScoreSummary,
    /// Written measures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measures: Option<Vec<Measure>>,
    /// Written notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<ScoreNote>>,
    /// Playing order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unfolded: Option<Unfolded>,
    /// Sections.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sections: Option<Vec<Section>>,
}

/// Output of `hindsight score --notation`: the score and its written notation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoreWithNotation {
    /// The score, as `Engine::score` returns it.
    pub score: Score,
    /// Its written notation.
    pub notation: Notation,
}

/// Which parts of the structure `Engine::score` returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Include {
    /// Measures.
    pub measures: bool,
    /// Notes.
    pub notes: bool,
    /// Unfolded playing order.
    pub unfolded: bool,
    /// Sections.
    pub sections: bool,
}

impl Include {
    /// Everything.
    pub const ALL: Include = Include {
        measures: true,
        notes: true,
        unfolded: true,
        sections: true,
    };
    /// Nothing beyond the summary.
    pub const NONE: Include = Include {
        measures: false,
        notes: false,
        unfolded: false,
        sections: false,
    };
}

impl Default for Include {
    fn default() -> Self {
        Include::ALL
    }
}

/// Provenance a client declares for a score that has no OMR sidecar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeclaredProvenance {
    /// Written by hand (or exported by the user from a notation program).
    HandAuthored,
    /// MusicXML supplied by a publisher.
    PublisherMusicXml,
}

impl FromStr for DeclaredProvenance {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "hand_authored" => Ok(DeclaredProvenance::HandAuthored),
            "publisher_musicxml" => Ok(DeclaredProvenance::PublisherMusicXml),
            other => Err(Error::invalid_argument(format!(
                "unknown provenance `{other}`: use hand_authored or publisher_musicxml"
            ))),
        }
    }
}

/// Request for `Engine::import_score`.
#[derive(Debug, Clone)]
pub struct ImportScore {
    /// Absolute path to a `.musicxml`, `.xml` or `.mxl` file.
    pub path: PathBuf,
    /// Explicit OMR sidecar.
    pub sidecar_path: Option<PathBuf>,
    /// Use `<stem>.omr.json` next to the score when it exists (default true).
    pub detect_sidecar: bool,
    /// Required when no sidecar is used.
    pub provenance: Option<DeclaredProvenance>,
    /// Non-OMR scores only; default `Unreviewed`.
    pub review_status: Option<ReviewStatus>,
    /// The part to use when the cello part cannot be identified.
    pub part_id: Option<String>,
}

impl ImportScore {
    /// A request with defaults for everything but the path.
    pub fn new(path: impl Into<PathBuf>) -> ImportScore {
        ImportScore {
            path: path.into(),
            sidecar_path: None,
            detect_sidecar: true,
            provenance: None,
            review_status: None,
            part_id: None,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Takes (US2)
// ---------------------------------------------------------------------------------------------

/// A take's lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TakeState {
    /// Created, media not (yet) complete.
    Receiving,
    /// Media complete.
    Complete,
    /// At least one analysis succeeded.
    Analysed,
}

/// Why the last `attach_media` attempt failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaError {
    /// Reading failed part-way.
    Interrupted,
    /// The source changed during the copy.
    SourceChanged,
    /// No decoder could read the file.
    UndecodableMedia,
    /// No audio track.
    NoAudioTrack,
    /// Over the size limit.
    TooLarge,
    /// Over the duration limit.
    TooLong,
}

impl MediaError {
    /// The media failure that an error kind stands for, if it is one.
    pub(crate) fn from_kind(kind: ErrorKind) -> Option<MediaError> {
        Some(match kind {
            ErrorKind::Interrupted => MediaError::Interrupted,
            ErrorKind::SourceChanged => MediaError::SourceChanged,
            ErrorKind::UndecodableMedia => MediaError::UndecodableMedia,
            ErrorKind::NoAudioTrack => MediaError::NoAudioTrack,
            ErrorKind::TooLarge => MediaError::TooLarge,
            ErrorKind::TooLong => MediaError::TooLong,
            _ => return None,
        })
    }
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

/// Container facts only. Nothing here is derived from the performance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaInfo {
    /// The client's path.
    pub source_path: String,
    /// The engine's read-only copy.
    pub stored_path: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// SHA-256 of the file.
    pub sha256: String,
    /// FFmpeg container format name.
    pub container: String,
    /// Container duration.
    #[serde(serialize_with = "round::sec")]
    pub duration_seconds: f64,
    /// Whether the file has a video stream.
    pub has_video: bool,
    /// Number of audio streams.
    pub audio_track_count: usize,
    /// The audio stream used.
    pub audio_track: AudioTrack,
}

/// Rating values (Principle IV, ear training).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rating {
    /// Poor.
    Poor,
    /// Average.
    Average,
    /// Above average.
    AboveAverage,
}

impl Rating {
    /// The snake_case name.
    pub fn as_str(self) -> &'static str {
        match self {
            Rating::Poor => "poor",
            Rating::Average => "average",
            Rating::AboveAverage => "above_average",
        }
    }
}

impl FromStr for Rating {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "poor" => Ok(Rating::Poor),
            "average" => Ok(Rating::Average),
            "above_average" => Ok(Rating::AboveAverage),
            other => Err(Error::with_detail(
                ErrorKind::InvalidRating,
                format!("`{other}` is not a valid rating: use poor, average or above_average"),
                serde_json::json!({ "allowed": ["poor", "average", "above_average"] }),
            )),
        }
    }
}

/// A self-rating made before seeing the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfRating {
    /// The rating.
    pub value: Rating,
    /// When it was given.
    pub rated_at: Timestamp,
    /// True once the take's report has been returned.
    pub locked: bool,
}

/// A recording of one performance of a score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Take {
    /// Identifier.
    pub id: TakeId,
    /// The score played.
    pub score_id: ScoreId,
    /// Free-text label.
    pub label: Option<String>,
    /// Lifecycle state.
    pub state: TakeState,
    /// Creation time.
    pub created_at: Timestamp,
    /// When the media became complete.
    pub completed_at: Option<Timestamp>,
    /// True while a copy is running.
    pub media_in_progress: bool,
    /// Why the last attach attempt failed.
    pub last_media_error: Option<MediaError>,
    /// Media facts; `None` until complete.
    pub media: Option<MediaInfo>,
    /// Self-rating.
    pub rating: Option<SelfRating>,
    /// Analyses of this take, newest last.
    pub analysis_ids: Vec<AnalysisId>,
}

// ---------------------------------------------------------------------------------------------
// Analyses (US3)
// ---------------------------------------------------------------------------------------------

/// Analysis job state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisState {
    /// Waiting for the worker.
    Queued,
    /// Running.
    Running,
    /// Finished (see `outcome`).
    Succeeded,
    /// Internal failure.
    Failed,
}

/// Analysis stages. Progress carries nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Waiting in the queue.
    Queued,
    /// Decoding the audio.
    Decoding,
    /// Pitch tracking.
    Pitch,
    /// Onset detection and segmentation.
    Onsets,
    /// Aligning to the score.
    Aligning,
    /// Building the result.
    Reporting,
    /// Finished.
    Done,
}

/// Stage and fraction only; never performance data.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    /// Current stage.
    pub stage: Stage,
    /// Fraction of the whole job, 0 to 1.
    #[serde(serialize_with = "round::sec")]
    pub fraction: f64,
}

/// Versions an analysis ran with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Versions {
    /// `ANALYSIS_VERSION`.
    pub analysis_version: String,
    /// Reference id and version.
    pub reference: ReferenceVersion,
    /// The libavcodec version string.
    pub decoder: String,
}

/// Reference id and version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceVersion {
    /// Reference id.
    pub id: String,
    /// Reference version.
    pub version: u32,
}

/// Analysis outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Aligned with sufficient confidence.
    Analysed,
    /// The take does not follow the score well enough to measure.
    LowConfidence,
    /// Too short, silent, or without pitched notes.
    NotAnalysable,
}

/// Kind of alignment jump.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JumpKind {
    /// Back to an earlier measure start.
    Restart,
    /// Forward past unplayed material.
    SkipForward,
}

/// A jump in the performer's path through the score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Jump {
    /// Kind.
    pub kind: JumpKind,
    /// Time of the first note after the jump.
    #[serde(serialize_with = "round::sec")]
    pub at_seconds: f64,
    /// Unfolded event before the jump.
    pub from_event: usize,
    /// Unfolded event after the jump.
    pub to_event: usize,
}

/// Alignment summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlignmentInfo {
    /// Alignment confidence, 0 to 1.
    #[serde(serialize_with = "round::sec")]
    pub confidence: f64,
    /// The threshold below which the take is `low_confidence`.
    #[serde(serialize_with = "round::sec")]
    pub threshold: f64,
    /// Jumps found.
    pub jumps: Vec<Jump>,
}

/// Tempo of one pass through a section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionPassTempo {
    /// Section.
    pub section_id: String,
    /// 1-based pass.
    pub pass: usize,
    /// Mean tempo in quarter notes per minute.
    #[serde(serialize_with = "round::cents")]
    pub mean_qpm: f64,
    /// Mean tempo relative to the overall tempo.
    #[serde(serialize_with = "round::sec")]
    pub ratio_to_overall: f64,
    /// Tempo at the start of the pass.
    #[serde(serialize_with = "round::cents")]
    pub start_qpm: f64,
    /// Tempo at the end of the pass.
    #[serde(serialize_with = "round::cents")]
    pub end_qpm: f64,
    /// `(end/start - 1) * 100`.
    #[serde(serialize_with = "round::cents")]
    pub drift_percent: f64,
    /// Notes in the pass.
    pub n: usize,
}

/// Tempo summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tempo {
    /// Overall tempo in quarter notes per minute.
    #[serde(serialize_with = "round::cents_opt")]
    pub overall_qpm: Option<f64>,
    /// Per section pass.
    pub section_passes: Vec<SectionPassTempo>,
}

/// Score notes in the aligned range that were left out of measurement, by reason.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExcludedCounts {
    /// Chord and double-stop members.
    pub simultaneous: usize,
    /// Grace notes.
    pub grace: usize,
    /// Trills and tremolo.
    pub ornament: usize,
    /// Harmonics.
    pub harmonic: usize,
    /// Notes in runs too short to fit a tempo.
    pub rhythm_unfitted: usize,
}

/// Whether a matched note has the right pitch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchStatus {
    /// Right pitch.
    Correct,
    /// Too far from the written note to be the same pitch.
    WrongPitch,
}

/// A performed note matched to a score event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Match {
    /// Unfolded event index.
    pub event_index: usize,
    /// Score note id.
    pub note_id: String,
    /// Start of the performed note.
    #[serde(serialize_with = "round::sec")]
    pub onset_seconds: f64,
    /// End of the performed note.
    #[serde(serialize_with = "round::sec")]
    pub offset_seconds: f64,
    /// Measured pitch in absolute cents (MIDI x 100).
    #[serde(serialize_with = "round::cents")]
    pub measured_cents: f64,
    /// Reference pitch in absolute cents.
    #[serde(serialize_with = "round::cents")]
    pub reference_cents: f64,
    /// Deviation after removing the tuning offset; `None` when not measured.
    #[serde(serialize_with = "round::cents_opt")]
    pub deviation_cents: Option<f64>,
    /// Onset residual from the tempo fit; `None` when not fitted.
    #[serde(serialize_with = "round::ms_opt")]
    pub onset_deviation_ms: Option<f64>,
    /// Pitch status.
    pub status: MatchStatus,
    /// Whether the position differs from the previous measured note.
    pub after_shift: bool,
}

/// A performed note with no score note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtraNote {
    /// Start of the note.
    #[serde(serialize_with = "round::sec")]
    pub onset_seconds: f64,
    /// Measured pitch in absolute cents.
    #[serde(serialize_with = "round::cents")]
    pub measured_cents: f64,
}

/// The measured result of an analysis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalysisResult {
    /// Length of the decoded audio.
    #[serde(serialize_with = "round::sec")]
    pub duration_seconds: f64,
    /// The player's A relative to A4 = 440 Hz.
    #[serde(serialize_with = "round::cents")]
    pub tuning_offset_cents: f64,
    /// Alignment summary.
    pub alignment: AlignmentInfo,
    /// Tempo summary.
    pub tempo: Tempo,
    /// Matched notes.
    pub matches: Vec<Match>,
    /// Played notes with no score note.
    pub extra_notes: Vec<ExtraNote>,
    /// Score events in the aligned range that were not played.
    pub missed_event_indices: Vec<usize>,
    /// Exclusions by reason.
    pub excluded_counts: ExcludedCounts,
}

/// One analysis run of a take.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    /// Identifier.
    pub id: AnalysisId,
    /// The take analysed.
    pub take_id: TakeId,
    /// The score analysed against.
    pub score_id: ScoreId,
    /// Job state.
    pub state: AnalysisState,
    /// Stage and fraction only.
    pub progress: Progress,
    /// Versions recorded at the start.
    pub versions: Versions,
    /// The score's review status when the run started.
    pub score_review_status: ReviewStatus,
    /// Set when the state is `succeeded`.
    pub outcome: Option<Outcome>,
    /// Required for `low_confidence` and `not_analysable`.
    pub outcome_reason: Option<Reason>,
    /// Set when the state is `failed`.
    pub error: Option<Reason>,
    /// When queued.
    pub queued_at: Timestamp,
    /// When the worker started.
    pub started_at: Option<Timestamp>,
    /// When it finished.
    pub finished_at: Option<Timestamp>,
    /// The result; `None` in `analyses()` listings and for `not_analysable`.
    pub result: Option<AnalysisResult>,
    /// SHA-256 over the canonical JSON of outcome and result.
    pub result_digest: Option<String>,
}

// ---------------------------------------------------------------------------------------------
// Reports (US4)
// ---------------------------------------------------------------------------------------------

/// Summary statistics of one figure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stat {
    /// Sample count.
    pub n: usize,
    /// Mean (`None` when n = 0).
    #[serde(serialize_with = "round::cents_opt")]
    pub mean: Option<f64>,
    /// Median.
    #[serde(serialize_with = "round::cents_opt")]
    pub median: Option<f64>,
    /// Standard deviation (`None` when n < 2).
    #[serde(serialize_with = "round::cents_opt")]
    pub sd: Option<f64>,
    /// Standard error.
    #[serde(serialize_with = "round::cents_opt")]
    pub se: Option<f64>,
}

/// Intonation and rhythm statistics of one group.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupStat {
    /// Group key, for example `C#4`.
    pub key: String,
    /// Intonation deviations in cents.
    pub intonation_cents: Stat,
    /// Onset deviations in milliseconds.
    pub rhythm_ms: Stat,
    /// Number of takes contributing.
    pub takes: usize,
}

/// All groupings of a report.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Groups {
    /// By pitch spelling.
    pub by_pitch: Vec<GroupStat>,
    /// By string.
    pub by_string: Vec<GroupStat>,
    /// By position.
    pub by_position: Vec<GroupStat>,
    /// By section.
    pub by_section: Vec<GroupStat>,
    /// By subdivision.
    pub by_subdivision: Vec<GroupStat>,
}

/// Finding kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    /// Pitch tendency.
    Intonation,
    /// Timing tendency.
    Rhythm,
}

/// Unit of a finding's mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// Cents.
    Cents,
    /// Milliseconds.
    Ms,
}

/// The group a finding refers to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingGroup {
    /// `pitch`, `string`, `position`, `section` or `subdivision`.
    pub dimension: String,
    /// The key within the dimension.
    pub key: String,
}

/// A pattern the player can act on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    /// Kind.
    pub kind: FindingKind,
    /// Template text.
    pub text: String,
    /// The group.
    pub group: FindingGroup,
    /// The group's mean.
    #[serde(serialize_with = "round::cents")]
    pub mean: f64,
    /// Unit of `mean`.
    pub unit: Unit,
    /// Sample count.
    pub n: usize,
    /// Takes contributing.
    pub takes: usize,
    /// Qualifiers such as "mostly on the A string".
    pub qualifiers: Vec<String>,
}

/// Report kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportKind {
    /// One take.
    Take,
    /// All takes of one score.
    Aggregate,
}

/// Counts of notes left out of the string and position groups.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupingExclusions {
    /// Notes without a string marking.
    pub no_string_marking: usize,
    /// Notes without a derivable position.
    pub no_position: usize,
}

/// Thresholds used for findings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FindingThresholds {
    /// Minimum samples.
    pub min_n: usize,
    /// Minimum takes for aggregates.
    pub min_takes_aggregate: usize,
    /// Minimum |mean| for intonation findings.
    pub intonation_cents: f64,
    /// Minimum |mean| for rhythm findings.
    pub rhythm_ms: f64,
}

/// How the report was computed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Methods {
    /// Analysis versions used.
    pub analysis_versions: Vec<String>,
    /// Alignment confidence threshold.
    pub confidence_threshold: f64,
    /// Finding thresholds.
    pub finding_thresholds: FindingThresholds,
    /// `closed-hand approximation`.
    pub position_derivation: String,
    /// `qpm`.
    pub tempo_unit: String,
}

/// Fields shared by every report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportCommon {
    /// Identifier.
    pub id: ReportId,
    /// Kind.
    pub kind: ReportKind,
    /// The score.
    pub score_id: ScoreId,
    /// Creation time.
    pub created_at: Timestamp,
    /// The intonation reference.
    pub reference: Reference,
    /// The score's review status when the report was built.
    pub score_review_status: ReviewStatus,
    /// Non-null whenever the status is `unreviewed`.
    pub unreviewed_notice: Option<String>,
    /// Groupings.
    pub groups: Groups,
    /// Notes left out of string and position groups.
    pub grouping_exclusions: GroupingExclusions,
    /// Findings.
    pub findings: Vec<Finding>,
    /// True when too few samples support any finding.
    pub low_sample: bool,
    /// Methods block.
    pub methods: Methods,
}

/// One performed note in a take report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportNote {
    /// Score note id.
    pub note_id: String,
    /// Written pitch, for example `C#4`.
    pub pitch: String,
    /// MusicXML measure number.
    pub measure_number: String,
    /// Beat from the start of the unfolded piece.
    pub beat: Rational,
    /// Section.
    pub section_id: String,
    /// Section pass, 1-based.
    pub pass: usize,
    /// String 1 to 4.
    pub string: Option<u8>,
    /// Position name.
    pub position: Option<String>,
    /// Subdivision.
    pub subdivision: String,
    /// Pitch status.
    pub status: MatchStatus,
    /// Deviation in cents.
    #[serde(serialize_with = "round::cents_opt")]
    pub deviation_cents: Option<f64>,
    /// Onset deviation in ms.
    #[serde(serialize_with = "round::ms_opt")]
    pub onset_deviation_ms: Option<f64>,
    /// After a shift.
    pub after_shift: bool,
    /// Play-through of this note's unfolded event: 1 the first time, higher after a restart.
    pub attempt: usize,
}

/// A score event in the aligned range that was not played.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportMissed {
    /// First note of the event.
    pub note_id: String,
    /// MusicXML measure number.
    pub measure_number: String,
    /// Beat from the start of the unfolded piece.
    pub beat: Rational,
    /// Section.
    pub section_id: String,
    /// Section pass, 1-based.
    pub pass: usize,
}

/// A played note with no score note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportExtra {
    /// Start of the note.
    #[serde(serialize_with = "round::sec")]
    pub onset_seconds: f64,
    /// Nearest pitch name after removing the tuning offset, sharps only.
    pub pitch: String,
    /// The matched note with the latest onset before this one; `None` before the first match.
    pub after_note_id: Option<String>,
}

/// A jump in the player's path, in score terms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportJump {
    /// Kind.
    pub kind: JumpKind,
    /// Time of the first note after the jump.
    #[serde(serialize_with = "round::sec")]
    pub at_seconds: f64,
    /// First note of the event before the jump.
    pub from_note_id: Option<String>,
    /// First note of the event after the jump.
    pub to_note_id: Option<String>,
    /// Measure number of the event before the jump.
    pub from_measure_number: String,
    /// Measure number of the event after the jump.
    pub to_measure_number: String,
}

/// Alignment confidence in a take report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportAlignment {
    /// Confidence.
    #[serde(serialize_with = "round::sec")]
    pub confidence: f64,
    /// Threshold.
    #[serde(serialize_with = "round::sec")]
    pub threshold: f64,
    /// Below threshold.
    pub low_confidence: bool,
}

/// Note counts in a take report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportCounts {
    /// Matched notes.
    pub matched: usize,
    /// Correct pitch.
    pub correct: usize,
    /// Wrong pitch.
    pub wrong_pitch: usize,
    /// Extra notes.
    pub extra: usize,
    /// Missed events.
    pub missed: usize,
    /// Exclusions by reason.
    pub excluded: ExcludedCounts,
}

/// A report on one take.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TakeReport {
    /// Shared fields.
    #[serde(flatten)]
    pub common: ReportCommon,
    /// The take.
    pub take_id: TakeId,
    /// The analysis reported.
    pub analysis_id: AnalysisId,
    /// Outcome.
    pub outcome: Outcome,
    /// Reason for `low_confidence` and `not_analysable`.
    pub outcome_reason: Option<Reason>,
    /// Tuning offset.
    #[serde(serialize_with = "round::cents_opt")]
    pub tuning_offset_cents: Option<f64>,
    /// Alignment summary.
    pub alignment: Option<ReportAlignment>,
    /// Tempo summary.
    pub tempo: Option<Tempo>,
    /// Per-note list; empty for `low_confidence`.
    pub notes: Vec<ReportNote>,
    /// Counts.
    pub counts: ReportCounts,
    /// Present only when ear training was on.
    pub rating: Option<SelfRating>,
    /// Missed events; empty unless `analysed`, and as long as `counts.missed`.
    pub missed: Vec<ReportMissed>,
    /// Extra notes; empty unless `analysed`, and as long as `counts.extra`.
    pub extra: Vec<ReportExtra>,
    /// Jumps in analysis order; empty unless `analysed`.
    pub jumps: Vec<ReportJump>,
}

/// A take included in an aggregate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncludedTake {
    /// The take.
    pub take_id: TakeId,
    /// Its latest successful analysis.
    pub analysis_id: AnalysisId,
    /// The version that analysis ran with.
    pub analysis_version: String,
}

/// Takes left out of an aggregate, by reason.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AggregateExcluded {
    /// Different piece or poor alignment.
    pub low_confidence: usize,
    /// Silent, too short, or no pitched notes.
    pub not_analysable: usize,
    /// No successful analysis yet.
    pub not_analysed: usize,
    /// Ear training on and no rating.
    pub unrated: usize,
}

/// Tempo drift of one section across takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionTempoStat {
    /// Section.
    pub section_id: String,
    /// Section label.
    pub label: String,
    /// Mean tempo relative to overall.
    pub mean_ratio_to_overall: Stat,
    /// Drift in percent.
    pub drift_percent: Stat,
}

/// A report over all usable takes of one score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AggregateReport {
    /// Shared fields.
    #[serde(flatten)]
    pub common: ReportCommon,
    /// Takes used.
    pub included: Vec<IncludedTake>,
    /// Takes left out.
    pub excluded: AggregateExcluded,
    /// All takes of the score.
    pub takes_total: usize,
    /// Per-section tempo figures.
    pub section_tempo: Vec<SectionTempoStat>,
}

/// Any report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Report {
    /// A take report.
    Take(Box<TakeReport>),
    /// An aggregate report.
    Aggregate(Box<AggregateReport>),
}

impl Report {
    /// The shared fields.
    pub fn common(&self) -> &ReportCommon {
        match self {
            Report::Take(r) => &r.common,
            Report::Aggregate(r) => &r.common,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_and_reject_garbage() {
        let id = ScoreId::generate();
        assert!(id.as_str().starts_with("scr_") && id.as_str().len() == 36);
        let json = serde_json::to_string(&id).unwrap();
        let back: ScoreId = serde_json::from_str(&json).unwrap();
        assert_eq!(id, back);
        assert_eq!(
            "tak_zz".parse::<TakeId>().unwrap_err().kind,
            ErrorKind::InvalidArgument
        );
        assert!(
            id.as_str().parse::<TakeId>().is_err(),
            "prefix must match the type"
        );
        assert!(TakeId::generate() != TakeId::generate());
    }

    #[test]
    fn rationals_serialise_as_strings() {
        assert_eq!(
            serde_json::to_string(&Rational::new(6, 4)).unwrap(),
            "\"3/2\""
        );
        assert_eq!(
            serde_json::to_string(&Rational::new(4, 2)).unwrap(),
            "\"2\""
        );
        let r: Rational = serde_json::from_str("\"-3/2\"").unwrap();
        assert_eq!(r, Rational::new(-3, 2));
        assert!("1/0".parse::<Rational>().is_err());
    }

    #[test]
    fn timestamps_are_rfc3339_utc() {
        let t = Timestamp::now();
        let s = t.to_string();
        assert!(s.ends_with('Z'), "{s}");
        assert_eq!(s.parse::<Timestamp>().unwrap(), t);
    }

    #[test]
    fn rounding_is_applied_when_serialising() {
        /// Fields rounded by each rounder.
        #[derive(Serialize)]
        struct R {
            #[serde(serialize_with = "round::cents")]
            c: f64,
            #[serde(serialize_with = "round::ms")]
            m: f64,
            #[serde(serialize_with = "round::sec")]
            s: f64,
            #[serde(serialize_with = "round::cents_opt")]
            n: Option<f64>,
        }
        let v = serde_json::to_value(R {
            c: 12.3456,
            m: 7.777,
            s: 1.234_567,
            n: Some(-0.0001),
        })
        .unwrap();
        assert_eq!(v["c"], 12.35);
        assert_eq!(v["m"], 7.8);
        assert_eq!(v["s"], 1.2346);
        assert_eq!(v["n"], 0.0);
    }

    /// Validate `value` against `hindsight-types.schema.json#/$defs/<def>`.
    fn assert_schema_valid<T: Serialize>(def: &str, value: &T) {
        let root: serde_json::Value = serde_json::from_str(include_str!(
            "../../../specs/001-headless-backend/contracts/hindsight-types.schema.json"
        ))
        .unwrap();
        let wrapped = serde_json::json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$defs": root["$defs"],
            "$ref": format!("#/$defs/{def}"),
        });
        let validator = jsonschema::options()
            .should_validate_formats(true)
            .build(&wrapped)
            .unwrap();
        let json = serde_json::to_value(value).unwrap();
        let errors: Vec<String> = validator
            .iter_errors(&json)
            .map(|e| format!("{e} at {}", e.instance_path))
            .collect();
        assert!(errors.is_empty(), "{def}: {errors:?}\n{json}");
    }

    /// A succeeded analysis result with unrounded numbers.
    fn sample_result() -> AnalysisResult {
        AnalysisResult {
            duration_seconds: 12.345_678,
            tuning_offset_cents: -35.004,
            alignment: AlignmentInfo {
                confidence: 0.9,
                threshold: 0.6,
                jumps: vec![
                    Jump {
                        kind: JumpKind::Restart,
                        at_seconds: 4.2,
                        from_event: 9,
                        to_event: 0,
                    },
                    Jump {
                        kind: JumpKind::SkipForward,
                        at_seconds: 8.0,
                        from_event: 3,
                        to_event: 12,
                    },
                ],
            },
            tempo: Tempo {
                overall_qpm: Some(92.5),
                section_passes: vec![SectionPassTempo {
                    section_id: "sec1".into(),
                    pass: 1,
                    mean_qpm: 93.0,
                    ratio_to_overall: 1.005,
                    start_qpm: 90.0,
                    end_qpm: 99.0,
                    drift_percent: 10.0,
                    n: 14,
                }],
            },
            matches: vec![
                Match {
                    event_index: 3,
                    note_id: "m1-v1-n4".into(),
                    onset_seconds: 1.0,
                    offset_seconds: 1.4,
                    measured_cents: 6_207.8,
                    reference_cents: 6_200.0,
                    deviation_cents: Some(7.8),
                    onset_deviation_ms: Some(-3.0),
                    status: MatchStatus::Correct,
                    after_shift: true,
                },
                Match {
                    event_index: 4,
                    note_id: "m1-v1-n5".into(),
                    onset_seconds: 1.5,
                    offset_seconds: 1.9,
                    measured_cents: 6_400.0,
                    reference_cents: 6_300.0,
                    deviation_cents: None,
                    onset_deviation_ms: None,
                    status: MatchStatus::WrongPitch,
                    after_shift: false,
                },
            ],
            extra_notes: vec![ExtraNote {
                onset_seconds: 2.0,
                measured_cents: 5_000.0,
            }],
            missed_event_indices: vec![5, 6],
            excluded_counts: ExcludedCounts {
                simultaneous: 2,
                ..ExcludedCounts::default()
            },
        }
    }

    #[test]
    fn analysis_types_validate_against_the_schema() {
        let result = sample_result();
        assert_schema_valid("AnalysisResult", &result);
        assert_schema_valid("Match", &result.matches[0]);
        assert_schema_valid("Jump", &result.alignment.jumps[0]);
        assert_schema_valid("Tempo", &result.tempo);
        assert_schema_valid("SectionPassTempo", &result.tempo.section_passes[0]);
        assert_schema_valid("ExcludedCounts", &result.excluded_counts);

        let analysis = Analysis {
            id: AnalysisId::generate(),
            take_id: TakeId::generate(),
            score_id: ScoreId::generate(),
            state: AnalysisState::Succeeded,
            progress: Progress {
                stage: Stage::Done,
                fraction: 1.0,
            },
            versions: Versions {
                analysis_version: "1.0.0".into(),
                reference: ReferenceVersion {
                    id: "melodic-pythagorean-a".into(),
                    version: 1,
                },
                decoder: "61.3.100".into(),
            },
            score_review_status: ReviewStatus::Unreviewed,
            outcome: Some(Outcome::Analysed),
            outcome_reason: None,
            error: None,
            queued_at: Timestamp::now(),
            started_at: Some(Timestamp::now()),
            finished_at: Some(Timestamp::now()),
            result: Some(result),
            result_digest: Some("0".repeat(64)),
        };
        assert_schema_valid("Analysis", &analysis);
        assert_schema_valid("Versions", &analysis.versions);

        // Queued, failed and not-analysable shapes.
        let mut queued = analysis.clone();
        queued.state = AnalysisState::Queued;
        queued.progress = Progress {
            stage: Stage::Queued,
            fraction: 0.0,
        };
        queued.outcome = None;
        queued.started_at = None;
        queued.finished_at = None;
        queued.result = None;
        queued.result_digest = None;
        assert_schema_valid("Analysis", &queued);

        let mut failed = queued.clone();
        failed.state = AnalysisState::Failed;
        failed.error = Some(Reason::new("internal", "boom"));
        assert_schema_valid("Analysis", &failed);

        let mut silent = analysis;
        silent.outcome = Some(Outcome::NotAnalysable);
        silent.outcome_reason = Some(Reason::new("silent", "the take is silent"));
        silent.result = None;
        assert_schema_valid("Analysis", &silent);
    }

    #[test]
    fn analysis_json_round_trips_and_is_rounded() {
        let result = sample_result();
        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json["duration_seconds"], 12.3457);
        assert_eq!(json["tuning_offset_cents"], -35.0);
        assert_eq!(json["matches"][0]["onset_deviation_ms"], -3.0);
        assert!(json["matches"][1]["deviation_cents"].is_null());
        assert_eq!(json["alignment"]["jumps"][0]["kind"], "restart");
        assert_eq!(json["alignment"]["jumps"][1]["kind"], "skip_forward");
        assert_eq!(json["matches"][1]["status"], "wrong_pitch");
        let back: AnalysisResult = serde_json::from_value(json).unwrap();
        assert_eq!(back.matches.len(), 2);
        assert_eq!(back.excluded_counts.simultaneous, 2);
    }

    #[test]
    fn rating_names_the_allowed_values() {
        let e = "great".parse::<Rating>().unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidRating);
        for w in ["poor", "average", "above_average"] {
            assert!(e.message.contains(w));
        }
    }
}

//! The score model: serialisable types named as in the schema (spec.md, Key entities).

use crate::types::{Rational, ReviewStatus, Timestamp};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A warning produced at import (for example `name_conflict`, `unfold_fallback`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warning {
    /// Stable code.
    pub code: String,
    /// Specific message.
    pub message: String,
    /// Structured detail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<serde_json::Value>,
}

impl Warning {
    /// A warning without detail.
    pub(crate) fn new(code: &str, message: impl Into<String>) -> Warning {
        Warning {
            code: code.to_string(),
            message: message.into(),
            detail: None,
        }
    }
}

/// The part analysed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartInfo {
    /// MusicXML part id.
    pub id: String,
    /// Part name.
    pub name: String,
}

/// One entry of a score's review history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewEntry {
    /// Status set.
    pub status: ReviewStatus,
    /// When it was set.
    pub changed_at: Timestamp,
}

/// Score file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceFormat {
    /// Uncompressed MusicXML.
    Musicxml,
    /// Compressed MusicXML.
    Mxl,
}

/// Where a score came from on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreSource {
    /// The client's path at import time.
    pub path: String,
    /// File format.
    pub format: SourceFormat,
    /// Size in bytes.
    pub size_bytes: u64,
    /// SHA-256 of the file bytes.
    pub sha256: String,
    /// The sidecar used, if any.
    pub sidecar_path: Option<String>,
    /// Whether the sidecar was found automatically.
    pub sidecar_detected: bool,
}

/// How a score was produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProvenanceKind {
    /// Written by the user.
    HandAuthored,
    /// Publisher MusicXML.
    PublisherMusicxml,
    /// Optical music recognition.
    Omr,
}

/// An opted-in off-machine use (always empty in this version).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OffMachineUse {
    /// Service.
    pub service: String,
    /// Purpose.
    pub purpose: String,
    /// When the user opted in.
    pub opted_in_at: Timestamp,
}

/// Provenance of a score (Principle VI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    /// Kind.
    pub kind: ProvenanceKind,
    /// OMR tool (OMR only).
    pub omr_tool: Option<String>,
    /// OMR tool version (OMR only).
    pub omr_tool_version: Option<String>,
    /// Source PDF file name, informational.
    pub source_pdf: Option<String>,
    /// Conversion time.
    pub converted_at: Option<Timestamp>,
    /// Review status recorded in the sidecar, informational.
    pub sidecar_review_status: Option<ReviewStatus>,
    /// Always empty in this version.
    pub off_machine_uses: Vec<OffMachineUse>,
}

/// Whether a measure is too long or too short.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueKind {
    /// Longer than the time signature allows.
    Overfull,
    /// Shorter than the time signature allows.
    Underfull,
}

/// One measure that does not add up (FR-006).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsistencyIssue {
    /// Written index.
    pub measure_index: usize,
    /// MusicXML number.
    pub measure_number: String,
    /// Voice.
    pub voice: String,
    /// Length the time signature requires.
    pub expected_length: Rational,
    /// Length found.
    pub actual_length: Rational,
    /// Overfull or underfull.
    pub kind: IssueKind,
}

/// Result of the time-signature check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Consistency {
    /// True when no measure has an issue.
    pub consistent: bool,
    /// The issues.
    pub issues: Vec<ConsistencyIssue>,
}

/// A time signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeSignature {
    /// Beats per measure.
    pub beats: u32,
    /// Note value of the beat.
    pub beat_type: u32,
}

impl TimeSignature {
    /// The length of one measure in quarter notes.
    pub fn measure_length(self) -> Rational {
        Rational::new(4 * self.beats as i64, self.beat_type.max(1) as i64)
    }
    /// The length of one beat in quarter notes.
    pub fn beat_length(self) -> Rational {
        Rational::new(4, self.beat_type.max(1) as i64)
    }
}

/// A repeat sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepeatMark {
    /// `forward` or `backward`.
    pub direction: RepeatDirection,
    /// Number of times, when given.
    pub times: Option<u32>,
}

/// Repeat direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatDirection {
    /// Start of a repeated passage.
    Forward,
    /// End of a repeated passage.
    Backward,
}

/// Type of an ending bracket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndingType {
    /// Bracket starts.
    Start,
    /// Bracket stops.
    Stop,
    /// Bracket is open at the right.
    Discontinue,
}

/// A numbered ending.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndingMark {
    /// Pass numbers it applies to.
    pub numbers: Vec<u32>,
    /// Start, stop or discontinue.
    #[serde(rename = "type")]
    pub kind: EndingType,
}

/// A barline.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Barline {
    /// Bar style (`light-light`, `light-heavy`, ...).
    pub style: Option<String>,
    /// Repeat sign.
    pub repeat: Option<RepeatMark>,
    /// Ending bracket.
    pub ending: Option<EndingMark>,
}

/// Kind of a navigation mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NavigationKind {
    /// Segno sign.
    Segno,
    /// Coda sign.
    Coda,
    /// Da capo.
    Dacapo,
    /// Dal segno.
    Dalsegno,
    /// Fine.
    Fine,
    /// To coda.
    Tocoda,
}

/// A navigation mark on a measure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JumpMark {
    /// Kind.
    pub kind: NavigationKind,
    /// Target label (segno or coda name), if any.
    pub target: Option<String>,
}

/// A written measure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    /// 0-based written index.
    pub index: usize,
    /// MusicXML measure number.
    pub number: String,
    /// Active time signature.
    pub time_signature: TimeSignature,
    /// Length the time signature requires.
    pub expected_length: Rational,
    /// Length found.
    pub actual_length: Rational,
    /// Implicit (pickup) measure.
    pub implicit: bool,
    /// Left barline.
    pub barline_left: Option<Barline>,
    /// Right barline.
    pub barline_right: Option<Barline>,
    /// Navigation marks.
    pub jumps: Vec<JumpMark>,
    /// Section.
    pub section_id: String,
}

/// Note name letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Step {
    /// C.
    C,
    /// D.
    D,
    /// E.
    E,
    /// F.
    F,
    /// G.
    G,
    /// A.
    A,
    /// B.
    B,
}

impl Step {
    /// Semitones above C.
    pub fn semitone(self) -> i32 {
        match self {
            Step::C => 0,
            Step::D => 2,
            Step::E => 4,
            Step::F => 5,
            Step::G => 7,
            Step::A => 9,
            Step::B => 11,
        }
    }

    /// Letter.
    pub fn letter(self) -> char {
        match self {
            Step::C => 'C',
            Step::D => 'D',
            Step::E => 'E',
            Step::F => 'F',
            Step::G => 'G',
            Step::A => 'A',
            Step::B => 'B',
        }
    }

    /// The step named by a letter `A` to `G`.
    pub(crate) fn parse(s: &str) -> Option<Step> {
        Some(match s {
            "C" => Step::C,
            "D" => Step::D,
            "E" => Step::E,
            "F" => Step::F,
            "G" => Step::G,
            "A" => Step::A,
            "B" => Step::B,
            _ => return None,
        })
    }
}

/// A written pitch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pitch {
    /// Letter.
    pub step: Step,
    /// Accidental in semitones (sharp +1, flat -1).
    pub alter: i32,
    /// Octave (middle C is C4).
    pub octave: i32,
    /// MIDI note number after transposition.
    pub midi: i32,
    /// Written name such as `C#4`.
    pub name: String,
}

impl Pitch {
    /// Build a pitch and its name; `midi` is computed from the spelling.
    pub fn new(step: Step, alter: i32, octave: i32) -> Pitch {
        let midi = 12 * (octave + 1) + step.semitone() + alter;
        Pitch {
            step,
            alter,
            octave,
            midi,
            name: Pitch::spell(step, alter, octave),
        }
    }

    /// The written name of a pitch, such as `C#4` or `Bb2`.
    pub(crate) fn spell(step: Step, alter: i32, octave: i32) -> String {
        let acc = if alter > 0 {
            "#".repeat(alter as usize)
        } else {
            "b".repeat((-alter) as usize)
        };
        format!("{}{}{}", step.letter(), acc, octave)
    }
}

/// How a note takes part in the alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    /// A single sounding note.
    Single,
    /// A chord or double-stop member.
    Simultaneous,
    /// A grace note.
    Grace,
}

/// Why a note is aligned but never measured for intonation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExcludedReason {
    /// Trill or tremolo.
    Ornament,
    /// Harmonic.
    Harmonic,
}

/// A fingering marking: a finger 0-4 (0 is an open string) or the thumb.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fingering {
    /// Finger 0 to 4.
    Finger(u8),
    /// Thumb position.
    Thumb,
}

impl Serialize for Fingering {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Fingering::Finger(n) => s.serialize_u8(*n),
            Fingering::Thumb => s.serialize_str("thumb"),
        }
    }
}

impl<'de> Deserialize<'de> for Fingering {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        match v {
            serde_json::Value::String(s) if s == "thumb" => Ok(Fingering::Thumb),
            serde_json::Value::Number(n) => match n.as_u64() {
                Some(k) if k <= 4 => Ok(Fingering::Finger(k as u8)),
                _ => Err(serde::de::Error::custom(
                    "fingering must be 0-4 or \"thumb\"",
                )),
            },
            _ => Err(serde::de::Error::custom(
                "fingering must be 0-4 or \"thumb\"",
            )),
        }
    }
}

/// Where a note falls within the beat (ADR 0009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Subdivision {
    /// On the beat.
    #[serde(rename = "beat")]
    Beat,
    /// Halfway through the beat.
    #[serde(rename = "1/2")]
    Half,
    /// A quarter of the way through the beat.
    #[serde(rename = "1/4")]
    Quarter,
    /// Three quarters of the way through.
    #[serde(rename = "3/4")]
    ThreeQuarters,
    /// A third of the way through (triplet).
    #[serde(rename = "1/3")]
    Third,
    /// Two thirds of the way through (triplet).
    #[serde(rename = "2/3")]
    TwoThirds,
    /// Anything else.
    #[serde(rename = "other")]
    Other,
}

impl Subdivision {
    /// The serialised name.
    pub fn as_str(self) -> &'static str {
        match self {
            Subdivision::Beat => "beat",
            Subdivision::Half => "1/2",
            Subdivision::Quarter => "1/4",
            Subdivision::ThreeQuarters => "3/4",
            Subdivision::Third => "1/3",
            Subdivision::TwoThirds => "2/3",
            Subdivision::Other => "other",
        }
    }
}

/// A written note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoreNote {
    /// Stable within the score, for example `m12-v1-n3`.
    pub id: String,
    /// Written measure index.
    pub measure_index: usize,
    /// Voice.
    pub voice: String,
    /// Offset within the measure.
    pub offset: Rational,
    /// Sounding duration after merging ties.
    pub duration: Rational,
    /// Written pitch.
    pub pitch: Pitch,
    /// Single, simultaneous or grace.
    pub kind: NoteKind,
    /// Why the note is not measured, if so.
    pub measure_excluded_reason: Option<ExcludedReason>,
    /// String 1 (A) to 4 (C), from the markings only.
    pub string: Option<u8>,
    /// Fingering, from the markings only.
    pub fingering: Option<Fingering>,
    /// Position, derived only when string and fingering are both marked.
    pub position: Option<String>,
    /// Subdivision of the beat.
    pub subdivision: Subdivision,
    /// Section.
    pub section_id: String,
}

/// A section pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionPass {
    /// Section.
    pub section_id: String,
    /// 1-based pass.
    pub pass: usize,
}

/// An event in the unfolded playing order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnfoldedEvent {
    /// 0-based index in playing order.
    pub index: usize,
    /// Index into `measure_order`.
    pub occurrence: usize,
    /// One id for a single or grace note, several for a simultaneous event.
    pub note_ids: Vec<String>,
    /// Quarter notes from the start of the unfolded piece.
    pub beat: Rational,
    /// Section pass.
    pub section_pass: SectionPass,
    /// A legal jump target for alignment.
    pub is_measure_start: bool,
}

/// One measure occurrence in the playing order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeasureOccurrence {
    /// Index in the playing order.
    pub occurrence: usize,
    /// Written measure.
    pub measure_index: usize,
}

/// The unfolded playing order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Unfolded {
    /// Written measures in playing order.
    pub measure_order: Vec<MeasureOccurrence>,
    /// Events in playing order.
    pub events: Vec<UnfoldedEvent>,
    /// True when the written order is used because the structure could not be unfolded.
    pub fallback: bool,
}

/// Where a section boundary came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionSource {
    /// Rehearsal mark.
    RehearsalMark,
    /// Double or final barline.
    DoubleBarline,
    /// Bold title word.
    Title,
    /// No marks at all.
    WholePiece,
}

/// A section of the piece.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    /// Identifier.
    pub id: String,
    /// Label.
    pub label: String,
    /// Source of the boundary.
    pub source: SectionSource,
    /// First measure.
    pub first_measure_index: usize,
    /// Last measure.
    pub last_measure_index: usize,
}

/// The structure of a score that analysis needs.
#[derive(Debug, Clone, PartialEq)]
pub struct ScoreStructure {
    /// Written measures.
    pub measures: Vec<Measure>,
    /// Written notes.
    pub notes: Vec<ScoreNote>,
    /// Playing order.
    pub unfolded: Unfolded,
    /// Sections.
    pub sections: Vec<Section>,
}

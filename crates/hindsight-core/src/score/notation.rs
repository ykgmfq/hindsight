//! The written cello part, for drawing (FR-027). JSON form: `$defs/Notation` of the types schema.
//!
//! The parser builds it in the same pass as the score's structure, so both agree by construction.
//! Barlines, time signatures, fingerings and exact times are the structure's own types.

use super::model::{Barline, Fingering, Step, TimeSignature};
use crate::types::{Rational, ScoreId};
use serde::{Deserialize, Serialize};

/// The written part of a score. `measures` has the length, order, `index` and `number` of
/// `Score.measures`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notation {
    /// API version that produced it.
    pub api_version: String,
    /// The score it belongs to.
    pub score_id: ScoreId,
    /// MusicXML part id.
    pub part_id: String,
    /// One entry per written measure.
    pub measures: Vec<NotationMeasure>,
}

/// One written measure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotationMeasure {
    /// 0-based written index, as in `Score.measures`.
    pub index: usize,
    /// MusicXML measure number.
    pub number: String,
    /// Changes taking effect at the measure start; never `None` for index 0.
    pub attributes: Option<Attributes>,
    /// Changes inside the measure.
    pub mid_attributes: Vec<MidAttributes>,
    /// Left barline, equal to the structure's.
    pub barline_left: Option<Barline>,
    /// Right barline, equal to the structure's.
    pub barline_right: Option<Barline>,
    /// Elements by offset, then voice (first appearance), then document order.
    pub elements: Vec<NotationElement>,
}

/// Clef, key and time signature taking effect; a field is `None` when it does not change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attributes {
    /// Clef.
    pub clef: Option<Clef>,
    /// Key signature.
    pub key: Option<KeySignature>,
    /// Time signature.
    pub time: Option<TimeSignature>,
}

/// Clef sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClefSign {
    /// G clef.
    G,
    /// F clef.
    F,
    /// C clef.
    C,
}

/// A clef: bass is F on line 4, tenor C on line 4, treble 8vb G on line 2 with -1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clef {
    /// Sign.
    pub sign: ClefSign,
    /// Staff line, counted from the bottom.
    pub line: i32,
    /// Octave transposition of the clef.
    pub octave_change: i32,
}

/// A key signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeySignature {
    /// Sharps positive, flats negative.
    pub fifths: i32,
    /// Mode, when the file gives one.
    pub mode: Option<String>,
}

/// A change inside a measure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidAttributes {
    /// Quarter notes from the measure start.
    pub offset: Rational,
    /// What changes.
    pub attributes: Attributes,
}

/// Rest or notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElementKind {
    /// A rest, without heads.
    Rest,
    /// One or more heads sounding together.
    Chord,
}

/// Written note value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteType {
    /// Double whole note.
    #[serde(rename = "breve")]
    Breve,
    /// Whole note.
    #[serde(rename = "whole")]
    Whole,
    /// Half note.
    #[serde(rename = "half")]
    Half,
    /// Quarter note.
    #[serde(rename = "quarter")]
    Quarter,
    /// Eighth note.
    #[serde(rename = "eighth")]
    Eighth,
    /// Sixteenth note.
    #[serde(rename = "16th")]
    N16th,
    /// 32nd note.
    #[serde(rename = "32nd")]
    N32nd,
    /// 64th note.
    #[serde(rename = "64th")]
    N64th,
    /// 128th note.
    #[serde(rename = "128th")]
    N128th,
}

impl NoteType {
    /// The value of a MusicXML `<type>`; `None` for values the schema does not list.
    pub(crate) fn parse(s: &str) -> Option<NoteType> {
        Some(match s {
            "breve" => NoteType::Breve,
            "whole" => NoteType::Whole,
            "half" => NoteType::Half,
            "quarter" => NoteType::Quarter,
            "eighth" => NoteType::Eighth,
            "16th" => NoteType::N16th,
            "32nd" => NoteType::N32nd,
            "64th" => NoteType::N64th,
            "128th" => NoteType::N128th,
            _ => return None,
        })
    }
}

/// Stem direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stem {
    /// Up.
    Up,
    /// Down.
    Down,
    /// No stem.
    None,
}

/// A tuplet bracket's ratio and ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tuplet {
    /// Notes played.
    pub actual: u32,
    /// Notes they replace.
    pub normal: u32,
    /// A bracket starts here.
    pub bracket_start: bool,
    /// A bracket ends here.
    pub bracket_stop: bool,
}

/// A grace note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grace {
    /// Slashed stem.
    pub slash: bool,
}

/// How a beam level relates to the neighbouring notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeamKind {
    /// Beam starts.
    Begin,
    /// Beam continues.
    Continue,
    /// Beam ends.
    End,
    /// Short stub to the right.
    ForwardHook,
    /// Short stub to the left.
    BackwardHook,
}

/// One beam level on an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Beam {
    /// 1 for the eighth beam, 2 for the sixteenth beam, and so on.
    pub level: u32,
    /// Role at this level.
    pub kind: BeamKind,
}

/// A printed accidental.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accidental {
    /// Sharp.
    Sharp,
    /// Flat.
    Flat,
    /// Natural.
    Natural,
    /// Double sharp.
    DoubleSharp,
    /// Double flat.
    FlatFlat,
    /// Natural and sharp.
    NaturalSharp,
    /// Natural and flat.
    NaturalFlat,
    /// Any other sign (quarter tones and so on).
    Other,
}

impl Accidental {
    /// The value of a MusicXML `<accidental>`.
    pub(crate) fn parse(s: &str) -> Accidental {
        match s {
            "sharp" => Accidental::Sharp,
            "flat" => Accidental::Flat,
            "natural" => Accidental::Natural,
            "double-sharp" => Accidental::DoubleSharp,
            "flat-flat" => Accidental::FlatFlat,
            "natural-sharp" => Accidental::NaturalSharp,
            "natural-flat" => Accidental::NaturalFlat,
            _ => Accidental::Other,
        }
    }
}

/// The pitch as written in the file, before `<transpose>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrittenPitch {
    /// Letter.
    pub step: Step,
    /// Semitones from the letter.
    pub alter: i32,
    /// Octave (middle C is C4).
    pub octave: i32,
}

/// One written notehead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteHead {
    /// Written pitch.
    pub written: WrittenPitch,
    /// Set only when the file prints an accidental.
    pub accidental: Option<Accidental>,
    /// A tie leaves this head.
    pub tie_start: bool,
    /// A tie arrives at this head.
    pub tie_stop: bool,
    /// The score note this head belongs to (a tied chain shares one note).
    pub note_id: String,
    /// True for a tied head after the first, which belongs to the note that starts earlier.
    pub continuation: bool,
    /// String 1 to 4, equal to the linked note's.
    pub string: Option<u8>,
    /// Fingering, equal to the linked note's.
    pub fingering: Option<Fingering>,
}

/// A rest, or a note of one or more heads. Times are exact quarter notes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotationElement {
    /// Voice.
    pub voice: String,
    /// From the measure start.
    pub offset: Rational,
    /// Zero for a grace note.
    pub duration: Rational,
    /// Rest or chord (one or more heads).
    pub kind: ElementKind,
    /// True only for a rest that fills its measure.
    pub whole_measure: bool,
    /// `None` when the file gives none or an unlisted one.
    pub note_type: Option<NoteType>,
    /// Number of dots.
    pub dots: u32,
    /// Tuplet, if the element is inside one.
    pub tuplet: Option<Tuplet>,
    /// Grace note marker.
    pub grace: Option<Grace>,
    /// Stem direction, when the file gives one.
    pub stem: Option<Stem>,
    /// Beam levels.
    pub beams: Vec<Beam>,
    /// Heads in document order; empty exactly for a rest.
    pub heads: Vec<NoteHead>,
}

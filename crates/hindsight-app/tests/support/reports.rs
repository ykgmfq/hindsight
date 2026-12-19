//! Hand-built reports and notations: the tests state every field themselves.
#![allow(dead_code)]

use hindsight_core::{
    ExcludedCounts, FindingThresholds, GroupingExclusions, Groups, JumpKind, MatchStatus, Methods,
    Notation, NotationMeasure, Outcome, Rational, Reason, Reference, ReportCommon, ReportCounts,
    ReportExtra, ReportJump, ReportKind, ReportMissed, ReportNote, ReviewStatus, TakeReport,
};

const SCORE: &str = "scr_00000000000000000000000000000001";
const TAKE: &str = "tak_00000000000000000000000000000001";
const ANALYSIS: &str = "ana_00000000000000000000000000000001";
const REPORT: &str = "rep_00000000000000000000000000000001";

/// Milliseconds in one quarter note of the tempo the helpers assume, 120 qpm.
pub const MS_PER_BEAT: f64 = 500.0;

/// A played note with the given figures and fixed values for the rest. The onset in beats is the
/// milliseconds at 120 qpm, and absent exactly when they are, as the engine gives them.
pub fn note(
    id: &str,
    measure: &str,
    pass: usize,
    attempt: usize,
    status: MatchStatus,
    cents: Option<f64>,
    ms: Option<f64>,
) -> ReportNote {
    ReportNote {
        note_id: id.into(),
        pitch: "A4".into(),
        measure_number: measure.into(),
        beat: Rational::new(0, 1),
        section_id: "sec1".into(),
        pass,
        string: Some(1),
        position: None,
        subdivision: "quarter".into(),
        status,
        deviation_cents: cents,
        onset_deviation_ms: ms,
        onset_deviation_beats: ms.map(|ms| ms / MS_PER_BEAT),
        after_shift: false,
        attempt,
    }
}

/// A correct note whose onset is `beats` quarter notes off, first pass and attempt.
pub fn correct_beats(id: &str, cents: f64, beats: f64) -> ReportNote {
    correct(id, cents, beats * MS_PER_BEAT)
}

/// A correct note, first pass and attempt.
pub fn correct(id: &str, cents: f64, ms: f64) -> ReportNote {
    note(id, "1", 1, 1, MatchStatus::Correct, Some(cents), Some(ms))
}

/// A note the player skipped in `pass`.
pub fn missed(id: &str, measure: &str, pass: usize) -> ReportMissed {
    ReportMissed {
        note_id: id.into(),
        measure_number: measure.into(),
        beat: Rational::new(0, 1),
        section_id: "sec1".into(),
        pass,
    }
}

/// A note the score does not have, placed after `after`.
pub fn extra(after: Option<&str>) -> ReportExtra {
    ReportExtra {
        onset_seconds: 1.0,
        pitch: "A#4".into(),
        after_note_id: after.map(Into::into),
    }
}

/// A jump between the given notes, or measures where a note is `None`.
pub fn jump(
    kind: JumpKind,
    from_note: Option<&str>,
    to_note: Option<&str>,
    from_measure: &str,
    to_measure: &str,
) -> ReportJump {
    ReportJump {
        kind,
        at_seconds: 2.0,
        from_note_id: from_note.map(Into::into),
        to_note_id: to_note.map(Into::into),
        from_measure_number: from_measure.into(),
        to_measure_number: to_measure.into(),
    }
}

/// An analysed report; the counts follow the lists.
pub fn analysed(
    notes: Vec<ReportNote>,
    missed: Vec<ReportMissed>,
    extra: Vec<ReportExtra>,
    jumps: Vec<ReportJump>,
) -> TakeReport {
    let wrong_pitch = notes
        .iter()
        .filter(|n| n.status == MatchStatus::WrongPitch)
        .count();
    let counts = ReportCounts {
        matched: notes.len(),
        correct: notes.len() - wrong_pitch,
        wrong_pitch,
        extra: extra.len(),
        missed: missed.len(),
        excluded: ExcludedCounts::default(),
    };
    TakeReport {
        common: ReportCommon {
            id: REPORT.parse().expect("id"),
            kind: ReportKind::Take,
            score_id: SCORE.parse().expect("id"),
            created_at: "2026-01-01T00:00:00Z".parse().expect("time"),
            reference: Reference::melodic_pythagorean_a(),
            score_review_status: ReviewStatus::Checked,
            unreviewed_notice: None,
            groups: Groups::default(),
            grouping_exclusions: GroupingExclusions::default(),
            findings: Vec::new(),
            low_sample: false,
            methods: Methods {
                analysis_versions: vec!["1".into()],
                confidence_threshold: 0.5,
                finding_thresholds: FindingThresholds {
                    min_n: 5,
                    min_takes_aggregate: 3,
                    intonation_cents: 5.0,
                    rhythm_ms: 20.0,
                },
                position_derivation: "closed-hand approximation".into(),
                tempo_unit: "qpm".into(),
            },
        },
        take_id: TAKE.parse().expect("id"),
        analysis_id: ANALYSIS.parse().expect("id"),
        outcome: Outcome::Analysed,
        outcome_reason: None,
        tuning_offset_cents: Some(0.0),
        alignment: None,
        tempo: None,
        notes,
        counts,
        rating: None,
        missed,
        extra,
        jumps,
    }
}

/// A report that carries no notes, as the engine gives for `low_confidence`.
pub fn low_confidence() -> TakeReport {
    let mut report = analysed(Vec::new(), Vec::new(), Vec::new(), Vec::new());
    report.outcome = Outcome::LowConfidence;
    report.outcome_reason = Some(Reason {
        code: "low_confidence".into(),
        message: "the take does not follow the score".into(),
    });
    report.tuning_offset_cents = None;
    report
}

/// A notation whose measure `i` has the number `numbers[i]`.
pub fn notation(numbers: &[&str]) -> Notation {
    Notation {
        api_version: "2.1.0".into(),
        score_id: SCORE.parse().expect("id"),
        part_id: "P1".into(),
        measures: numbers
            .iter()
            .enumerate()
            .map(|(index, number)| NotationMeasure {
                index,
                number: (*number).into(),
                attributes: None,
                mid_attributes: Vec::new(),
                barline_left: None,
                barline_right: None,
                elements: Vec::new(),
            })
            .collect(),
    }
}

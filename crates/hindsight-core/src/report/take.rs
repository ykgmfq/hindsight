//! The take report (FR-011a, FR-013 to FR-017).
//!
//! [`build`] is a pure function of one finished [`Analysis`], the score's structure and its
//! current review status. It generates the report id and creation time, nothing else is random.
//! Returning an existing record when nothing changed is the caller's job (FR-025).

use super::findings::{self, Scope};
use super::groups::{self, Sample};
use super::{methods, reference, unreviewed_notice};
use crate::analysis::confidence::THRESHOLD;
use crate::error::{Error, Result};
use crate::score::model::ScoreStructure;
use crate::types::{
    Analysis, AnalysisResult, AnalysisState, ExcludedCounts, GroupingExclusions, Groups,
    MatchStatus, Outcome, Reason, ReportAlignment, ReportCommon, ReportCounts, ReportId,
    ReportKind, ReportNote, ReviewStatus, SelfRating, TakeReport, Timestamp,
};
use std::collections::HashMap;

/// Build the report of a finished analysis.
///
/// - `analysis` must be `succeeded` with an outcome; anything else is an internal error (the
///   engine answers `analysis_not_ready` before it gets here).
/// - `score` is the structure of the analysis's score (it supplies pitch names, measure numbers,
///   beats, sections, strings, positions and subdivisions for the notes).
/// - `review_status` is the score's status now, not the one the analysis ran with.
/// - `rating` goes into `Report.rating`. Pass `Some` only when ear training was on when the
///   report is returned.
///
/// By outcome:
///
/// - `analysed`: notes, groups, findings, tempo, tuning offset and counts.
/// - `low_confidence`: no notes, groups or findings (FR-011a, `low_sample` is true), no tempo;
///   the tuning offset, the alignment summary and the counts are still given, and
///   `outcome_reason` explains why.
/// - `not_analysable`: only the common fields, `outcome` and `outcome_reason`; counts are zero.
pub(crate) fn build(
    analysis: &Analysis,
    score: &ScoreStructure,
    review_status: ReviewStatus,
    rating: Option<SelfRating>,
) -> Result<TakeReport> {
    let outcome = match (analysis.state, analysis.outcome) {
        (AnalysisState::Succeeded, Some(o)) => o,
        _ => {
            return Err(Error::internal(format!(
                "analysis {} has not finished, so it has no report",
                analysis.id
            )));
        }
    };
    let result = match (outcome, &analysis.result) {
        (Outcome::NotAnalysable, _) => None,
        (_, Some(r)) => Some(r),
        (_, None) => {
            return Err(Error::internal(format!(
                "analysis {} has an outcome but no result",
                analysis.id
            )));
        }
    };
    let threshold = result.map_or(THRESHOLD, |r| r.alignment.threshold);

    let mut notes = Vec::new();
    let mut groups = Groups::default();
    let mut exclusions = GroupingExclusions::default();
    let mut found = findings::Found {
        findings: Vec::new(),
        low_sample: true,
    };
    if let (Outcome::Analysed, Some(r)) = (outcome, result) {
        notes = report_notes(r, score)?;
        let samples: Vec<Sample<'_>> = notes.iter().map(|note| Sample { take: 0, note }).collect();
        let grouped = groups::compute(&samples);
        found = findings::derive(&grouped, Scope::Take, &section_labels(score));
        groups = grouped.groups;
        exclusions = grouped.exclusions;
    }

    let outcome_reason =
        match outcome {
            Outcome::Analysed => None,
            Outcome::LowConfidence => Some(analysis.outcome_reason.clone().unwrap_or_else(|| {
                let confidence = result.map_or(0.0, |r| r.alignment.confidence);
                Reason::new(
                    "low_alignment_confidence",
                    format!(
                        "The alignment confidence {confidence:.2} is below the threshold \
                     {threshold:.2}, so the take does not match the score well enough to give \
                     per-note deviations."
                    ),
                )
            })),
            Outcome::NotAnalysable => Some(analysis.outcome_reason.clone().unwrap_or_else(|| {
                Reason::new("not_analysable", "The take could not be analysed.")
            })),
        };

    let common = ReportCommon {
        id: ReportId::generate(),
        kind: ReportKind::Take,
        score_id: analysis.score_id.clone(),
        created_at: Timestamp::now(),
        reference: reference::reference(),
        score_review_status: review_status,
        unreviewed_notice: unreviewed_notice(review_status),
        groups,
        grouping_exclusions: exclusions,
        findings: found.findings,
        low_sample: found.low_sample,
        methods: methods(
            vec![analysis.versions.analysis_version.clone()],
            threshold,
            findings::THRESHOLDS,
        ),
    };

    Ok(TakeReport {
        common,
        take_id: analysis.take_id.clone(),
        analysis_id: analysis.id.clone(),
        outcome,
        outcome_reason,
        tuning_offset_cents: result.map(|r| r.tuning_offset_cents),
        alignment: result.map(|r| ReportAlignment {
            confidence: r.alignment.confidence,
            threshold: r.alignment.threshold,
            low_confidence: outcome == Outcome::LowConfidence
                || r.alignment.confidence < r.alignment.threshold,
        }),
        tempo: result
            .filter(|_| outcome == Outcome::Analysed)
            .map(|r| r.tempo.clone()),
        notes,
        counts: result.map_or_else(zero_counts, counts_of),
        rating,
    })
}

/// Counts for a report without per-note data.
fn zero_counts() -> ReportCounts {
    ReportCounts {
        matched: 0,
        correct: 0,
        wrong_pitch: 0,
        extra: 0,
        missed: 0,
        excluded: ExcludedCounts::default(),
    }
}

/// Counts of the matched, extra, missed and excluded notes of a result.
fn counts_of(r: &AnalysisResult) -> ReportCounts {
    let correct = r
        .matches
        .iter()
        .filter(|m| m.status == MatchStatus::Correct)
        .count();
    ReportCounts {
        matched: r.matches.len(),
        correct,
        wrong_pitch: r.matches.len() - correct,
        extra: r.extra_notes.len(),
        missed: r.missed_event_indices.len(),
        excluded: r.excluded_counts,
    }
}

/// Section ids to labels, for the wording of findings.
pub(crate) fn section_labels(score: &ScoreStructure) -> HashMap<String, String> {
    score
        .sections
        .iter()
        .map(|s| (s.id.clone(), s.label.clone()))
        .collect()
}

/// The per-note list of an analysed result, in performed order: each match joined with the
/// score's own data for its note (pitch spelling, measure number, beat, section pass, string,
/// position and subdivision). A match whose note or event is missing from `score` means the
/// analysis belongs to another score and is an internal error.
pub(crate) fn report_notes(
    result: &AnalysisResult,
    score: &ScoreStructure,
) -> Result<Vec<ReportNote>> {
    let by_id: HashMap<&str, &crate::score::model::ScoreNote> =
        score.notes.iter().map(|n| (n.id.as_str(), n)).collect();
    result
        .matches
        .iter()
        .map(|m| {
            let note = by_id.get(m.note_id.as_str()).copied().ok_or_else(|| {
                Error::internal(format!(
                    "analysis refers to unknown score note {}",
                    m.note_id
                ))
            })?;
            let event = score.unfolded.events.get(m.event_index).ok_or_else(|| {
                Error::internal(format!(
                    "analysis refers to unknown event {}",
                    m.event_index
                ))
            })?;
            let measure = score
                .measures
                .get(note.measure_index)
                .ok_or_else(|| Error::internal(format!("score note {} has no measure", note.id)))?;
            Ok(ReportNote {
                note_id: note.id.clone(),
                pitch: note.pitch.name.clone(),
                measure_number: measure.number.clone(),
                beat: event.beat,
                section_id: event.section_pass.section_id.clone(),
                pass: event.section_pass.pass,
                string: note.string,
                position: note.position.clone(),
                subdivision: note.subdivision.as_str().to_string(),
                status: m.status,
                deviation_cents: m.deviation_cents,
                onset_deviation_ms: m.onset_deviation_ms,
                after_shift: m.after_shift,
            })
        })
        .collect()
}

/// Hand-built scores and analyses for the report tests.
#[cfg(test)]
pub(crate) mod fixtures {
    use crate::score::model::*;
    use crate::types::*;

    /// A score of `notes.len()` quarter notes in 4/4, one note per event, in sections of the
    /// given ids. `notes`: (pitch, string, fingering, section id).
    pub fn score(notes: &[(Pitch, Option<u8>, Option<Fingering>, &str)]) -> ScoreStructure {
        let ts = TimeSignature {
            beats: 4,
            beat_type: 4,
        };
        let measures_n = notes.len().div_ceil(4).max(1);
        let mut section_ids: Vec<String> = Vec::new();
        for (_, _, _, s) in notes {
            if !section_ids.iter().any(|x| x == s) {
                section_ids.push((*s).to_string());
            }
        }
        let measures: Vec<Measure> = (0..measures_n)
            .map(|i| Measure {
                index: i,
                number: (i + 1).to_string(),
                time_signature: ts,
                expected_length: Rational::new(4, 1),
                actual_length: Rational::new(4, 1),
                implicit: false,
                barline_left: None,
                barline_right: None,
                jumps: vec![],
                section_id: notes.get(i * 4).map_or("s1", |n| n.3).to_string(),
            })
            .collect();
        let score_notes: Vec<ScoreNote> = notes
            .iter()
            .enumerate()
            .map(|(i, (pitch, string, fingering, section))| ScoreNote {
                id: format!("n{i}"),
                measure_index: i / 4,
                voice: "1".into(),
                offset: Rational::new((i % 4) as i64, 1),
                duration: Rational::new(1, 1),
                pitch: pitch.clone(),
                kind: NoteKind::Single,
                measure_excluded_reason: None,
                string: *string,
                fingering: *fingering,
                position: crate::score::markings::derive_position(*string, *fingering, pitch.midi),
                subdivision: Subdivision::Beat,
                section_id: (*section).to_string(),
            })
            .collect();
        let mut passes: std::collections::HashMap<String, usize> = Default::default();
        let events = score_notes
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let pass = passes.entry(n.section_id.clone()).or_insert(1);
                UnfoldedEvent {
                    index: i,
                    occurrence: i / 4,
                    note_ids: vec![n.id.clone()],
                    beat: Rational::new(i as i64, 1),
                    section_pass: SectionPass {
                        section_id: n.section_id.clone(),
                        pass: *pass,
                    },
                    is_measure_start: i % 4 == 0,
                }
            })
            .collect();
        ScoreStructure {
            unfolded: Unfolded {
                measure_order: (0..measures_n)
                    .map(|i| MeasureOccurrence {
                        occurrence: i,
                        measure_index: i,
                    })
                    .collect(),
                events,
                fallback: false,
            },
            sections: section_ids
                .iter()
                .map(|id| Section {
                    id: id.clone(),
                    label: format!("Section {id}"),
                    source: SectionSource::RehearsalMark,
                    first_measure_index: 0,
                    last_measure_index: measures_n - 1,
                })
                .collect(),
            measures,
            notes: score_notes,
        }
    }

    /// A correct match of event `i` with the given deviations.
    pub fn matched(i: usize, dev: Option<f64>, ms: Option<f64>, shift: bool) -> Match {
        Match {
            event_index: i,
            note_id: format!("n{i}"),
            onset_seconds: i as f64 * 0.5,
            offset_seconds: i as f64 * 0.5 + 0.4,
            measured_cents: 6000.0,
            reference_cents: 6000.0,
            deviation_cents: dev,
            onset_deviation_ms: ms,
            status: if dev.is_some() {
                MatchStatus::Correct
            } else {
                MatchStatus::WrongPitch
            },
            after_shift: shift,
        }
    }

    /// An analysed result with the given matches and confidence.
    pub fn result(matches: Vec<Match>, confidence: f64) -> AnalysisResult {
        AnalysisResult {
            duration_seconds: 30.0,
            tuning_offset_cents: -12.5,
            alignment: AlignmentInfo {
                confidence,
                threshold: 0.60,
                jumps: vec![],
            },
            tempo: Tempo {
                overall_qpm: Some(90.0),
                section_passes: vec![SectionPassTempo {
                    section_id: "s1".into(),
                    pass: 1,
                    mean_qpm: 90.0,
                    ratio_to_overall: 1.0,
                    start_qpm: 88.0,
                    end_qpm: 92.0,
                    drift_percent: 4.5,
                    n: 8,
                }],
            },
            matches,
            extra_notes: vec![ExtraNote {
                onset_seconds: 1.0,
                measured_cents: 6100.0,
            }],
            missed_event_indices: vec![40, 41],
            excluded_counts: ExcludedCounts {
                simultaneous: 3,
                ..Default::default()
            },
        }
    }

    /// A succeeded analysis of `take` with the given outcome, result and reason.
    pub fn analysis(
        take: &TakeId,
        score: &ScoreId,
        outcome: Outcome,
        result: Option<AnalysisResult>,
        reason: Option<Reason>,
    ) -> Analysis {
        Analysis {
            id: AnalysisId::generate(),
            take_id: take.clone(),
            score_id: score.clone(),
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
                decoder: "test".into(),
            },
            score_review_status: ReviewStatus::Unreviewed,
            outcome: Some(outcome),
            outcome_reason: reason,
            error: None,
            queued_at: Timestamp::now(),
            started_at: Some(Timestamp::now()),
            finished_at: Some(Timestamp::now()),
            result,
            result_digest: None,
        }
    }

    /// Validate a serialisable value against `$defs/<def>` of the contract schema.
    pub fn assert_schema_valid<T: serde::Serialize>(def: &str, value: &T) {
        let root: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../specs/001-headless-backend/contracts/hindsight-types.schema.json"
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
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;
    use crate::score::model::{Fingering, Pitch, Step};
    use crate::types::{Rating, ScoreId, TakeId};

    /// The pitch C#4.
    fn cs4() -> Pitch {
        Pitch::new(Step::C, 1, 4)
    }

    /// 12 notes: C#4 on the A string with finger 1 after a shift (every note marked), then
    /// two unmarked D4s.
    fn setup() -> (ScoreStructure, Vec<crate::types::Match>) {
        let mut notes = Vec::new();
        for _ in 0..10 {
            notes.push((cs4(), Some(1u8), Some(Fingering::Finger(1)), "s1"));
        }
        for _ in 0..2 {
            notes.push((Pitch::new(Step::D, 0, 4), None, None, "s1"));
        }
        let devs = [
            -20.0, -16.0, -18.0, -18.0, -20.0, -16.0, -18.0, -18.0, -20.0, -16.0,
        ];
        let mut m: Vec<_> = devs
            .iter()
            .enumerate()
            .map(|(i, d)| matched(i, Some(*d), Some(5.0), true))
            .collect();
        m.push(matched(10, Some(4.0), Some(-3.0), false));
        // A wrong-pitch note: rhythm only.
        m.push(matched(11, None, Some(-5.0), false));
        (score(&notes), m)
    }

    /// A fresh take and score id.
    fn ids() -> (TakeId, ScoreId) {
        (TakeId::generate(), ScoreId::generate())
    }

    #[test]
    fn an_analysed_take_report() {
        let (sc, matches) = setup();
        let (take, score_id) = ids();
        let a = analysis(
            &take,
            &score_id,
            Outcome::Analysed,
            Some(result(matches, 0.95)),
            None,
        );
        let r = build(&a, &sc, ReviewStatus::Checked, None).unwrap();
        assert_eq!(r.common.kind, ReportKind::Take);
        assert_eq!(
            (r.take_id.clone(), r.analysis_id.clone()),
            (take, a.id.clone())
        );
        assert_eq!(r.common.reference.id, "melodic-pythagorean-a");
        assert_eq!(r.outcome, Outcome::Analysed);
        assert!(r.outcome_reason.is_none());
        assert_eq!(r.tuning_offset_cents, Some(-12.5));
        let al = r.alignment.as_ref().unwrap();
        assert_eq!(
            (al.confidence, al.threshold, al.low_confidence),
            (0.95, 0.60, false)
        );
        assert!(r.tempo.is_some());
        assert_eq!(r.notes.len(), 12);
        let n = &r.notes[0];
        assert_eq!(
            (n.pitch.as_str(), n.measure_number.as_str(), n.string),
            ("C#4", "1", Some(1))
        );
        assert_eq!(n.position.as_deref(), Some("II-ext"));
        assert!(n.after_shift);
        assert_eq!(r.notes[5].measure_number, "2");
        assert_eq!(r.notes[3].beat.to_f64(), 3.0);
        assert_eq!((r.notes[0].section_id.as_str(), r.notes[0].pass), ("s1", 1));
        assert_eq!(r.notes[11].status, MatchStatus::WrongPitch);
        assert_eq!(r.notes[11].deviation_cents, None);
        // Counts come from the result.
        let c = r.counts;
        assert_eq!(
            (c.matched, c.correct, c.wrong_pitch, c.extra, c.missed),
            (12, 11, 1, 1, 2)
        );
        assert_eq!(c.excluded.simultaneous, 3);
        // Groups: C#4 has n = 10 and a mean of -18; the wrong-pitch D4 counts for rhythm only.
        let g = &r.common.groups;
        let c = g.by_pitch.iter().find(|s| s.key == "C#4").unwrap();
        assert_eq!(c.intonation_cents.n, 10);
        assert!((c.intonation_cents.mean.unwrap() + 18.0).abs() < 1e-9);
        let d = g.by_pitch.iter().find(|s| s.key == "D4").unwrap();
        assert_eq!((d.intonation_cents.n, d.rhythm_ms.n), (1, 2));
        // The two D4s have no string or position.
        assert_eq!(r.common.grouping_exclusions.no_string_marking, 2);
        assert_eq!(r.common.grouping_exclusions.no_position, 2);
        assert!(!r.common.low_sample);
        assert_eq!(
            r.common.findings[0].text,
            "C#4 averages -18 cents, n=10, mostly on the A string after a shift."
        );
        assert_eq!(r.common.methods.analysis_versions, ["1.0.0"]);
        assert_eq!(r.common.methods.confidence_threshold, 0.60);
        assert_eq!(r.common.methods.tempo_unit, "qpm");
        assert!(r.rating.is_none());
        assert_schema_valid("TakeReport", &r);
    }

    #[test]
    fn the_unreviewed_notice_is_present_exactly_when_unreviewed() {
        let (sc, matches) = setup();
        let (take, score_id) = ids();
        let a = analysis(
            &take,
            &score_id,
            Outcome::Analysed,
            Some(result(matches, 0.95)),
            None,
        );
        for status in [
            ReviewStatus::Unreviewed,
            ReviewStatus::Checked,
            ReviewStatus::Corrected,
        ] {
            let r = build(&a, &sc, status, None).unwrap();
            assert_eq!(r.common.score_review_status, status);
            assert_eq!(
                r.common.unreviewed_notice.is_some(),
                status == ReviewStatus::Unreviewed,
                "{status}"
            );
            assert_schema_valid("TakeReport", &r);
        }
        let r = build(&a, &sc, ReviewStatus::Unreviewed, None).unwrap();
        assert!(r.common.unreviewed_notice.unwrap().contains("unreviewed"));
    }

    #[test]
    fn the_analysis_snapshot_status_does_not_decide_the_notice() {
        // The analysis ran while the score was unreviewed; the report uses the status passed in.
        let (sc, matches) = setup();
        let (take, score_id) = ids();
        let a = analysis(
            &take,
            &score_id,
            Outcome::Analysed,
            Some(result(matches, 0.95)),
            None,
        );
        assert_eq!(a.score_review_status, ReviewStatus::Unreviewed);
        let r = build(&a, &sc, ReviewStatus::Checked, None).unwrap();
        assert!(r.common.unreviewed_notice.is_none());
    }

    #[test]
    fn a_low_confidence_report_gives_no_deviations() {
        let (sc, matches) = setup();
        let (take, score_id) = ids();
        let mut res = result(matches, 0.31);
        for m in &mut res.matches {
            m.deviation_cents = None;
            m.onset_deviation_ms = None;
        }
        let reason = Reason::new("low_alignment_confidence", "does not match");
        let a = analysis(
            &take,
            &score_id,
            Outcome::LowConfidence,
            Some(res),
            Some(reason.clone()),
        );
        let r = build(&a, &sc, ReviewStatus::Unreviewed, None).unwrap();
        assert_eq!(r.outcome, Outcome::LowConfidence);
        assert_eq!(r.outcome_reason, Some(reason));
        assert!(r.notes.is_empty());
        assert_eq!(r.common.groups, Groups::default());
        assert!(r.common.findings.is_empty());
        assert!(r.common.low_sample);
        assert_eq!(r.common.grouping_exclusions, GroupingExclusions::default());
        assert_eq!(r.tuning_offset_cents, Some(-12.5));
        assert!(r.tempo.is_none());
        let al = r.alignment.as_ref().unwrap();
        assert!(al.low_confidence && al.confidence < al.threshold);
        assert!(r.common.unreviewed_notice.is_some());
        assert_eq!(r.common.reference.id, "melodic-pythagorean-a");
        assert_schema_valid("TakeReport", &r);
        // Without a reason from the analysis one is written.
        let a = analysis(
            &take,
            &score_id,
            Outcome::LowConfidence,
            a.result.clone(),
            None,
        );
        let r = build(&a, &sc, ReviewStatus::Checked, None).unwrap();
        let reason = r.outcome_reason.unwrap();
        assert_eq!(reason.code, "low_alignment_confidence");
        assert!(reason.message.contains("0.31") && reason.message.contains("0.60"));
    }

    #[test]
    fn a_not_analysable_report_has_only_the_common_fields() {
        let (sc, _) = setup();
        let (take, score_id) = ids();
        let reason = Reason::new("silent", "The take is silent.");
        let a = analysis(
            &take,
            &score_id,
            Outcome::NotAnalysable,
            None,
            Some(reason.clone()),
        );
        let r = build(&a, &sc, ReviewStatus::Unreviewed, None).unwrap();
        assert_eq!(r.outcome, Outcome::NotAnalysable);
        assert_eq!(r.outcome_reason, Some(reason));
        assert!(r.notes.is_empty() && r.common.findings.is_empty());
        assert_eq!(r.common.groups, Groups::default());
        assert!(r.tuning_offset_cents.is_none() && r.alignment.is_none() && r.tempo.is_none());
        assert_eq!(r.counts, zero_counts());
        assert!(r.common.low_sample);
        assert!(r.common.unreviewed_notice.is_some());
        assert_eq!(r.common.methods.confidence_threshold, 0.60);
        assert_schema_valid("TakeReport", &r);
    }

    #[test]
    fn the_rating_is_passed_through() {
        let (sc, matches) = setup();
        let (take, score_id) = ids();
        let a = analysis(
            &take,
            &score_id,
            Outcome::Analysed,
            Some(result(matches, 0.95)),
            None,
        );
        let rating = SelfRating {
            value: Rating::Average,
            rated_at: Timestamp::now(),
            locked: true,
        };
        let r = build(&a, &sc, ReviewStatus::Checked, Some(rating)).unwrap();
        assert_eq!(r.rating, Some(rating));
        assert_schema_valid("TakeReport", &r);
    }

    #[test]
    fn unfinished_analyses_and_foreign_scores_are_internal_errors() {
        let (sc, matches) = setup();
        let (take, score_id) = ids();
        let mut a = analysis(
            &take,
            &score_id,
            Outcome::Analysed,
            Some(result(matches.clone(), 0.9)),
            None,
        );
        a.state = AnalysisState::Running;
        assert!(build(&a, &sc, ReviewStatus::Checked, None).is_err());
        let mut a = analysis(&take, &score_id, Outcome::Analysed, None, None);
        assert!(build(&a, &sc, ReviewStatus::Checked, None).is_err());
        a.result = Some(result(vec![matched(99, Some(0.0), None, false)], 0.9));
        assert!(build(&a, &sc, ReviewStatus::Checked, None).is_err());
    }

    #[test]
    fn building_twice_gives_the_same_figures_and_new_ids() {
        let (sc, matches) = setup();
        let (take, score_id) = ids();
        let a = analysis(
            &take,
            &score_id,
            Outcome::Analysed,
            Some(result(matches, 0.95)),
            None,
        );
        let r1 = build(&a, &sc, ReviewStatus::Checked, None).unwrap();
        let r2 = build(&a, &sc, ReviewStatus::Checked, None).unwrap();
        assert_ne!(r1.common.id, r2.common.id);
        assert_eq!(r1.common.groups, r2.common.groups);
        assert_eq!(r1.common.findings, r2.common.findings);
        assert_eq!(r1.notes, r2.notes);
    }
}

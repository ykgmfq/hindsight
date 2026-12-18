//! Helpers shared by the US3 analysis tests. A test file declares
//! `mod support; mod analysis_common;`.
//!
//! Every expectation here is computed from the planner's ground truth (`Truth`) and from the
//! public result types, never from library code. Absolute pitches in an `AnalysisResult` are
//! MIDI x 100 (A4 = 6 900); the truth uses cents from A4 = 440 Hz, so subtract
//! [`A4_ABSOLUTE_CENTS`] to compare.
#![allow(dead_code)]

use crate::support::performance::{Performance, Truth};
use crate::support::*;
use hindsight_core::*;
use std::collections::HashSet;
use std::sync::Arc;

/// A4 in absolute cents (MIDI 69 x 100).
pub const A4_ABSOLUTE_CENTS: f64 = 6900.0;
/// SC-005: pitch tolerance.
pub const PITCH_TOLERANCE_CENTS: f64 = 5.0;
/// SC-005: onset tolerance.
pub const ONSET_TOLERANCE_S: f64 = 0.020;
/// SC-005: tuning offset tolerance.
pub const TUNING_TOLERANCE_CENTS: f64 = 3.0;
/// SC-004: share of correctly played notes that must be matched.
pub const MIN_MATCHED: f64 = 0.95;
/// A match this close in time to a played note, with its note id, is "the" match of that note.
const IDENTIFY_WINDOW_S: f64 = 0.10;

/// Create a take for `score` and attach the performance as an in-memory source.
pub fn take_with(engine: &Engine, score: &ScoreId, perf: &Performance, name: &str) -> TakeId {
    let take = engine
        .create_take(score, Some(name.to_string()))
        .expect("create_take");
    let done = engine
        .attach_source(&take.id, Arc::new(perf.to_source(name)))
        .unwrap_or_else(|e| panic!("attach_source({name}): {e}"));
    assert_eq!(done.state, TakeState::Complete, "{name}");
    take.id
}

/// Start an analysis of `take`, wait for it and require that the job itself did not fail.
pub fn run_analysis(engine: &Engine, take: &TakeId) -> Analysis {
    let queued = engine
        .start_analysis(take)
        .unwrap_or_else(|e| panic!("start_analysis: {e}"));
    let done = wait_for_analysis(engine, &queued.id);
    assert_eq!(
        done.state,
        AnalysisState::Succeeded,
        "job failed: {:?}",
        done.error
    );
    done
}

/// Attach `perf` to a new take of `score` and analyse it.
pub fn analyse(engine: &Engine, score: &ScoreId, perf: &Performance, name: &str) -> Analysis {
    let take = take_with(engine, score, perf, name);
    run_analysis(engine, &take)
}

/// The result of an analysis that must have one.
pub fn result_of(analysis: &Analysis) -> &AnalysisResult {
    analysis
        .result
        .as_ref()
        .unwrap_or_else(|| panic!("analysis {} has no result: {analysis:?}", analysis.id))
}

/// Require `outcome = analysed` with a result and a digest, and a confidence of at least `min`.
pub fn assert_analysed(analysis: &Analysis, min_confidence: f64) {
    assert_eq!(
        analysis.outcome,
        Some(Outcome::Analysed),
        "reason: {:?}",
        analysis.outcome_reason
    );
    assert!(analysis.error.is_none());
    assert!(analysis.result_digest.is_some(), "no digest");
    let r = result_of(analysis);
    assert!(
        r.alignment.confidence >= min_confidence,
        "confidence {} < {min_confidence}",
        r.alignment.confidence
    );
}

/// Match counts of [`assert_notes`].
#[derive(Debug, Clone, Copy)]
pub struct NoteCounts {
    /// Correctly played notes that should be matched.
    pub expected: usize,
    /// Of those, matched to the right score note with status `correct`.
    pub matched: usize,
}

/// Compare every correctly played note of `truth` with the result (SC-004, SC-005).
///
/// A played note counts as matched when a result match with its note id starts within
/// [`IDENTIFY_WINDOW_S`] of it and has status `correct`. For each matched note the onset, the
/// measured pitch and, for measured notes, the deviation must be within the tolerances. Notes the
/// analysis must not measure (double stops) must have no deviation. At least `min_fraction` of the
/// notes must be matched. Wrong notes are ignored here; see [`assert_wrong_notes`].
pub fn assert_notes(truth: &Truth, analysis: &Analysis, min_fraction: f64) -> NoteCounts {
    let result = result_of(analysis);
    let mut used = vec![false; result.matches.len()];
    let mut expected = 0usize;
    let mut matched = 0usize;
    let mut problems: Vec<String> = Vec::new();

    for t in truth.notes.iter().filter(|n| !n.wrong_pitch) {
        let note_id = t.note_id.as_deref().expect("truth note id");
        // Double stops are never measured, so they are not part of the fraction.
        let counts = t.excluded.as_deref() != Some("simultaneous");
        if counts {
            expected += 1;
        }
        let best = result
            .matches
            .iter()
            .enumerate()
            .filter(|(i, m)| {
                !used[*i]
                    && m.note_id == note_id
                    && (m.onset_seconds - t.onset_s).abs() <= IDENTIFY_WINDOW_S
            })
            .min_by(|a, b| {
                let da = (a.1.onset_seconds - t.onset_s).abs();
                let db = (b.1.onset_seconds - t.onset_s).abs();
                da.total_cmp(&db)
            });
        let Some((i, m)) = best else {
            if counts {
                problems.push(format!(
                    "{} (event {:?}, true onset {:.3} s) not matched",
                    t.pitch, t.event_index, t.onset_s
                ));
            }
            continue;
        };
        used[i] = true;
        let who = format!("{} event {} at {:.3} s", t.pitch, m.event_index, t.onset_s);
        assert_eq!(Some(m.event_index), t.event_index, "{who}: wrong event");

        if !t.measured {
            // Left out of measurement: no deviation, whatever the status.
            if m.deviation_cents.is_some() {
                problems.push(format!(
                    "{who}: excluded as {:?} but has a deviation",
                    t.excluded
                ));
            }
            continue;
        }
        if m.status != MatchStatus::Correct {
            problems.push(format!("{who}: status {:?}, not correct", m.status));
            continue;
        }
        matched += 1;

        let onset_err = (m.onset_seconds - t.onset_s).abs();
        if onset_err > ONSET_TOLERANCE_S {
            problems.push(format!("{who}: onset off by {:.1} ms", onset_err * 1000.0));
        }
        let pitch_err = m.measured_cents - A4_ABSOLUTE_CENTS - t.true_cents;
        if pitch_err.abs() > PITCH_TOLERANCE_CENTS {
            problems.push(format!(
                "{who}: measured pitch off by {pitch_err:+.2} cents"
            ));
        }
        let ref_err = m.reference_cents - A4_ABSOLUTE_CENTS - t.reference_cents;
        if ref_err.abs() > 0.05 {
            problems.push(format!("{who}: reference off by {ref_err:+.3} cents"));
        }
        match (m.deviation_cents, t.true_deviation_cents) {
            (Some(d), Some(true_d)) if (d - true_d).abs() <= PITCH_TOLERANCE_CENTS => {}
            (Some(d), Some(true_d)) => {
                problems.push(format!("{who}: deviation {d:+.2}, true {true_d:+.2} cents"))
            }
            (None, _) => problems.push(format!("{who}: no deviation")),
            (_, None) => unreachable!("a correct note has a true deviation"),
        }
    }

    let fraction = matched as f64 / expected.max(1) as f64;
    assert!(
        fraction >= min_fraction,
        "only {matched} of {expected} notes matched ({:.1} %, need {:.0} %):\n{}",
        100.0 * fraction,
        100.0 * min_fraction,
        problems.join("\n")
    );
    // Whatever was matched must be right (SC-005 holds for every measured note).
    assert!(
        problems.iter().all(|p| p.ends_with("not matched")),
        "matched notes out of tolerance:\n{}",
        problems.join("\n")
    );
    NoteCounts { expected, matched }
}

/// The jumps must be exactly the truth's: same kind, same events, time within the onset tolerance.
pub fn assert_jumps(truth: &Truth, analysis: &Analysis) {
    let found = &result_of(analysis).alignment.jumps;
    assert_eq!(
        found.len(),
        truth.jumps.len(),
        "jumps found {found:?}, truth {:?}",
        truth.jumps
    );
    for (f, t) in found.iter().zip(&truth.jumps) {
        assert_eq!(f.kind, t.kind, "{f:?} vs {t:?}");
        assert_eq!(f.to_event, t.to_event, "{f:?} vs {t:?}");
        assert_eq!(f.from_event, t.from_event, "{f:?} vs {t:?}");
        assert!(
            (f.at_seconds - t.at_s).abs() <= ONSET_TOLERANCE_S,
            "jump at {:.3} s, truth {:.3} s",
            f.at_seconds,
            t.at_s
        );
    }
}

/// `missed_event_indices` must be the truth's unplayed events.
pub fn assert_missed(truth: &Truth, analysis: &Analysis) {
    let mut missed = result_of(analysis).missed_event_indices.clone();
    missed.sort_unstable();
    assert_eq!(missed, truth.missed_event_indices);
}

/// The tuning offset must be within the tuning tolerance of the truth.
pub fn assert_tuning(truth: &Truth, analysis: &Analysis) {
    let got = result_of(analysis).tuning_offset_cents;
    assert!(
        (got - truth.tuning_offset_cents).abs() <= TUNING_TOLERANCE_CENTS,
        "tuning offset {got:+.2}, truth {:+.2} cents",
        truth.tuning_offset_cents
    );
}

/// Exactly the wrong notes of `truth` are marked: each shows up as a `wrong_pitch` match or as an
/// extra note near its true onset, and nothing else is marked (no other `wrong_pitch` match, no
/// other extra note, no other event left missed). Returns how many wrong notes were marked.
pub fn assert_wrong_notes(truth: &Truth, analysis: &Analysis) -> usize {
    let result = result_of(analysis);
    let wrong: Vec<_> = truth.wrong_notes().collect();
    let near = |onset: f64| {
        wrong
            .iter()
            .any(|w| (w.onset_s - onset).abs() <= IDENTIFY_WINDOW_S)
    };
    let mut marked = 0;
    for w in &wrong {
        let as_match = result.matches.iter().any(|m| {
            m.status == MatchStatus::WrongPitch
                && (m.onset_seconds - w.onset_s).abs() <= IDENTIFY_WINDOW_S
        });
        let as_extra = result
            .extra_notes
            .iter()
            .any(|e| (e.onset_seconds - w.onset_s).abs() <= IDENTIFY_WINDOW_S);
        assert!(
            as_match || as_extra,
            "wrong note {} (event {:?}) at {:.3} s is not marked",
            w.pitch,
            w.event_index,
            w.onset_s
        );
        marked += 1;
    }
    for m in result
        .matches
        .iter()
        .filter(|m| m.status == MatchStatus::WrongPitch)
    {
        assert!(
            near(m.onset_seconds),
            "event {} at {:.3} s is marked wrong_pitch but was played right",
            m.event_index,
            m.onset_seconds
        );
        assert!(
            m.deviation_cents.is_none(),
            "a wrong note must not carry a deviation"
        );
    }
    for e in &result.extra_notes {
        assert!(
            near(e.onset_seconds),
            "extra note at {:.3} s was not a wrong note",
            e.onset_seconds
        );
    }
    let wrong_events: HashSet<usize> = wrong.iter().filter_map(|w| w.event_index).collect();
    for ev in &result.missed_event_indices {
        assert!(
            wrong_events.contains(ev),
            "event {ev} reported missed but was played"
        );
    }
    marked
}

/// A low-confidence result carries no per-note deviations (FR-011a, SC-011).
pub fn assert_no_deviations(analysis: &Analysis) {
    let r = result_of(analysis);
    for m in &r.matches {
        assert!(
            m.deviation_cents.is_none()
                && m.onset_deviation_ms.is_none()
                && m.onset_deviation_beats.is_none(),
            "low confidence result carries a deviation: {m:?}"
        );
    }
}

/// Import a score fixture into `engine` (hand-authored) and return its id and full model.
pub fn import(engine: &Engine, name: &str) -> (ScoreId, Score) {
    let score = import_full(engine, name);
    (score.summary.id.clone(), score)
}

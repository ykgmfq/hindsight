//! End-to-end smoke test of the analysis pipeline: a synthetic take of the G major
//! scale goes through `start_analysis` and is checked against the ground truth. The full
//! accuracy, tuning, determinism, confidence and edge-case suites live in their own files.
mod support;

use hindsight_core::*;
use std::sync::Arc;
use support::performance::{Performance, presets};
use support::*;

/// Hand a performance to the engine as a complete take and analyse it against `score`.
fn analyse(engine: &Engine, score: &ScoreId, perf: &Performance, name: &str) -> (TakeId, Analysis) {
    let take = engine.create_take(score, Some(name.into())).unwrap();
    engine
        .attach_source(&take.id, Arc::new(perf.to_source(name)))
        .unwrap();
    let queued = engine.start_analysis(&take.id).unwrap();
    assert_eq!(queued.state, AnalysisState::Queued);
    let done = wait_for_analysis(engine, &queued.id);
    (take.id, done)
}

#[test]
fn clean_take_is_matched_and_measured_within_tolerance() {
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");
    let perf = presets::clean(11).with_offset(-20.0).perform(&score);
    let (take_id, a) = analyse(&engine, &score.summary.id, &perf, "clean");

    assert_eq!(a.state, AnalysisState::Succeeded, "{:?}", a.error);
    assert_eq!(a.outcome, Some(Outcome::Analysed), "{:?}", a.outcome_reason);
    assert!(a.outcome_reason.is_none() && a.error.is_none());
    assert_eq!(a.progress.stage, Stage::Done);
    assert_eq!(a.progress.fraction, 1.0);
    assert_eq!(a.score_review_status, ReviewStatus::Unreviewed);
    assert_eq!(a.versions.reference.id, "melodic-pythagorean-a");
    assert_eq!(
        a.versions.decoder, "none",
        "the memory source reports no decoder"
    );
    assert_eq!(
        a.versions.analysis_version,
        hindsight_core::analysis::pipeline::ANALYSIS_VERSION
    );
    assert!(a.started_at.is_some() && a.finished_at.is_some());
    assert_eq!(a.result_digest.as_deref().map(str::len), Some(64));
    assert_serialises_valid("Analysis", &a);

    let r = a.result.as_ref().expect("result");
    let truth = &perf.truth;
    let measured: Vec<_> = truth.measured_notes().collect();
    eprintln!(
        "confidence {:.3}, tuning {:.2} (truth {:.2}), matches {} of {} notes",
        r.alignment.confidence,
        r.tuning_offset_cents,
        truth.tuning_offset_cents,
        r.matches.len(),
        measured.len()
    );
    assert!(r.alignment.confidence >= 0.80);
    assert!((r.tuning_offset_cents - truth.tuning_offset_cents).abs() <= 3.0);
    assert!(r.alignment.jumps.is_empty() && r.extra_notes.is_empty());

    let (mut ok, mut worst_c, mut worst_ms) = (0, 0.0f64, 0.0f64);
    for t in &measured {
        let Some(m) = r
            .matches
            .iter()
            .find(|m| m.event_index == t.event_index.unwrap())
        else {
            continue;
        };
        assert_eq!(m.note_id, *t.note_id.as_ref().unwrap());
        assert_eq!(m.status, MatchStatus::Correct);
        let dc = (m.measured_cents - 6900.0 - t.true_cents).abs();
        let dm = (m.onset_seconds - t.onset_s).abs() * 1000.0;
        let dev = m.deviation_cents.expect("deviation").abs();
        assert!(dev < 50.0);
        worst_c = worst_c.max(dc);
        worst_ms = worst_ms.max(dm);
        if dc <= 5.0 && dm <= 20.0 {
            ok += 1;
        }
    }
    eprintln!(
        "worst pitch error {worst_c:.2} cents, worst onset error {worst_ms:.1} ms, {ok}/{} within 5 cents / 20 ms",
        measured.len()
    );
    assert!(r.matches.len() * 100 >= measured.len() * 95);
    assert!(ok * 100 >= measured.len() * 95);
    assert!(r.tempo.overall_qpm.is_some());
    assert!(r.matches.iter().any(|m| m.onset_deviation_ms.is_some()));

    // The take has moved on, listings omit the result, and a re-run gives the same digest.
    assert_eq!(engine.take(&take_id).unwrap().state, TakeState::Analysed);
    let listed = engine.analyses(&take_id).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].result.is_none());
    let again = engine.start_analysis(&take_id).unwrap();
    let again = wait_for_analysis(&engine, &again.id);
    assert_ne!(again.id, a.id);
    assert_eq!(again.result_digest, a.result_digest);
    assert_eq!(engine.analyses(&take_id).unwrap().len(), 2);
}

#[test]
fn take_of_a_different_piece_is_low_confidence_without_deviations() {
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");
    let other = import_full(&engine, "other_piece.musicxml");
    let perf = presets::different_piece(2).perform(&other);
    let (_, a) = analyse(&engine, &score.summary.id, &perf, "other");

    assert_eq!(a.state, AnalysisState::Succeeded, "{:?}", a.error);
    let r = a.result.as_ref().expect("result");
    eprintln!("different piece: confidence {:.3}", r.alignment.confidence);
    assert_eq!(a.outcome, Some(Outcome::LowConfidence));
    assert!(a.outcome_reason.is_some());
    assert!(r.alignment.confidence <= 0.40);
    assert!(
        r.matches
            .iter()
            .all(|m| m.deviation_cents.is_none() && m.onset_deviation_ms.is_none())
    );
}

#[test]
fn silent_and_short_takes_are_not_analysable() {
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");

    let (take, a) = analyse(&engine, &score.summary.id, &presets::silence(3.0), "silent");
    assert_eq!(a.state, AnalysisState::Succeeded);
    assert_eq!(a.outcome, Some(Outcome::NotAnalysable));
    assert_eq!(a.outcome_reason.unwrap().code, "silent");
    assert!(a.result.is_none() && a.result_digest.is_some());
    assert!(engine.take(&take).unwrap().media.is_some());

    let short = presets::too_short(1).perform(&score);
    let (_, a) = analyse(&engine, &score.summary.id, &short, "short");
    assert_eq!(a.outcome, Some(Outcome::NotAnalysable));
    assert_eq!(a.outcome_reason.unwrap().code, "too_short");
}

#[test]
fn analysis_needs_a_complete_take() {
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    let err = engine.start_analysis(&take.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::TakeNotComplete);
    assert!(engine.analyses(&take.id).unwrap().is_empty());
}

#[test]
fn an_inconsistent_score_is_refused() {
    let engine = test_engine();
    let score = import_hand(&engine, "bad_measure.musicxml");
    assert!(!score.consistency.consistent);
    let full = engine.score(&score.id, Include::ALL).unwrap();
    let perf = presets::perfect(1).perform(&import_full(&engine, "scale_g_major.musicxml"));
    drop(full);
    let take = engine.create_take(&score.id, None).unwrap();
    engine
        .attach_source(&take.id, Arc::new(perf.to_source("bad")))
        .unwrap();
    let err = engine.start_analysis(&take.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::ScoreInconsistent);
    assert!(engine.analyses(&take.id).unwrap().is_empty());
}

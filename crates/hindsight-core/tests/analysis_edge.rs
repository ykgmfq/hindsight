//! US3: edge cases: silent, too short and unpitched takes are
//! `not_analysable` and kept; an inconsistent score refuses analysis. The video-container cases
//! need real files and live in `hindsight-io`.
mod analysis_common;
mod support;

use analysis_common::*;
use hindsight_audio::MemorySource;
use hindsight_core::*;
use std::sync::Arc;
use support::performance::{Performance, presets};
use support::*;

/// The take must be kept: complete or analysed, with its media, and still listed.
fn assert_take_kept(engine: &Engine, score: &ScoreId, analysis: &Analysis) {
    let take = engine.take(&analysis.take_id).expect("take kept");
    assert_ne!(take.state, TakeState::Receiving);
    assert!(take.media.is_some(), "the media stays");
    assert!(take.analysis_ids.contains(&analysis.id));
    assert!(
        engine
            .takes(score)
            .unwrap()
            .iter()
            .any(|t| t.id == analysis.take_id)
    );
    // A source that keeps a copy still has it; the memory sources of these tests keep none.
    if let Some(stored) = take.media.unwrap().stored_path {
        assert!(
            std::path::Path::new(&stored).is_file(),
            "the stored copy stays"
        );
    }
}

/// `not_analysable` with this reason code, no result, and no failure.
fn assert_not_analysable(analysis: &Analysis, code: &str) {
    assert_eq!(
        analysis.state,
        AnalysisState::Succeeded,
        "{:?}",
        analysis.error
    );
    assert_eq!(analysis.outcome, Some(Outcome::NotAnalysable));
    let reason = analysis.outcome_reason.as_ref().expect("a reason");
    assert_eq!(reason.code, code, "{reason:?}");
    assert!(!reason.message.is_empty());
    assert!(analysis.result.is_none(), "no result for not_analysable");
    assert!(analysis.error.is_none());
    assert!(analysis.started_at.is_some() && analysis.finished_at.is_some());
}

#[test]
fn scenario_3_8_a_silent_take_is_not_analysable_and_kept() {
    let engine = test_engine();
    let (id, _) = import(&engine, "scale_g_major.musicxml");
    // Exact zeros, and noise far below the silence threshold.
    for (name, perf) in [
        ("silence", presets::silence(5.0)),
        ("hiss", Performance::silent(5.0, 0.00005, 7)),
    ] {
        let analysis = analyse(&engine, &id, &perf, name);
        assert_not_analysable(&analysis, "silent");
        assert_take_kept(&engine, &id, &analysis);
    }
}

#[test]
fn scenario_3_8_a_take_of_0_4_seconds_is_not_analysable_and_kept() {
    let engine = test_engine();
    let (id, score) = import(&engine, "scale_g_major.musicxml");
    let perf = presets::too_short(1).perform(&score);
    assert!((perf.duration_s() - 0.4).abs() < 0.001);
    assert_eq!(perf.truth.notes.len(), 1, "one real note, still too short");
    let analysis = analyse(&engine, &id, &perf, "too-short");
    assert_not_analysable(&analysis, "too_short");
    assert_take_kept(&engine, &id, &analysis);

    // A short silent take is reported as too short (nothing to measure either way): the reason
    // is one of the two documented codes, and the take is kept.
    let both = analyse(
        &engine,
        &id,
        &Performance::silent(0.4, 0.0, 0),
        "short-silence",
    );
    assert_eq!(both.outcome, Some(Outcome::NotAnalysable));
    let code = both.outcome_reason.as_ref().unwrap().code.clone();
    assert!(code == "too_short" || code == "silent", "{code}");
    assert_take_kept(&engine, &id, &both);
}

#[test]
fn a_take_with_no_pitched_notes_is_not_analysable_and_kept() {
    let engine = test_engine();
    let (id, _) = import(&engine, "scale_g_major.musicxml");

    // Loud, long enough, and unpitched: white noise at about -26 dBFS RMS.
    let noise = Performance::silent(6.0, 0.05, 3);
    let analysis = analyse(&engine, &id, &noise, "noise");
    assert_not_analysable(&analysis, "no_pitched_notes");
    assert_take_kept(&engine, &id, &analysis);

    // One steady tone is a single note: fewer than three pitched notes (a 2 s tone).
    let take = engine.create_take(&id, None).unwrap();
    engine
        .attach_source(&take.id, Arc::new(MemorySource::tone(220.0, 2.0)))
        .unwrap();
    let analysis = run_analysis(&engine, &take.id);
    assert_not_analysable(&analysis, "no_pitched_notes");
    assert_take_kept(&engine, &id, &analysis);
}

#[test]
fn a_not_analysable_take_can_be_analysed_again() {
    let engine = test_engine();
    let (id, _) = import(&engine, "scale_g_major.musicxml");
    let take = take_with(&engine, &id, &presets::silence(3.0), "again");
    let a = run_analysis(&engine, &take);
    let b = run_analysis(&engine, &take);
    assert_ne!(a.id, b.id);
    assert_eq!(engine.analyses(&take).unwrap().len(), 2);
    assert_not_analysable(&b, "silent");
}

#[test]
fn scenario_1_2_an_inconsistent_score_refuses_analysis() {
    let engine = test_engine();
    let summary = import_hand(&engine, "bad_measure.musicxml");
    assert!(!summary.consistency.consistent);
    let take = engine.create_take(&summary.id, None).unwrap();
    engine
        .attach_source(&take.id, Arc::new(MemorySource::tone(220.0, 2.0)))
        .unwrap();

    let err = engine
        .start_analysis(&take.id)
        .expect_err("must be refused");
    assert_eq!(err.kind, ErrorKind::ScoreInconsistent, "{err}");
    assert!(!err.message.is_empty());
    assert_serialises_valid("Error", &err);
    // Nothing was queued and the take is untouched.
    assert!(engine.analyses(&take.id).unwrap().is_empty());
    let kept = engine.take(&take.id).unwrap();
    assert_eq!(kept.state, TakeState::Complete);
    assert!(kept.media.is_some() && kept.analysis_ids.is_empty());
}

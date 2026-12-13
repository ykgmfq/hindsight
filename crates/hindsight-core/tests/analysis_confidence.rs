//! US3: alignment confidence (quickstart scenario 3.7; SC-011, research R15).
//!
//! Calibration criteria: every take of the right piece, including restarts, skips and wrong notes,
//! scores at least 0.80, and every take of a different piece at most 0.40. The threshold is 0.60.
//! A different piece is `low_confidence`, carries no per-note deviations, and has a reason.
mod analysis_common;
mod support;

use analysis_common::*;
use hindsight_core::*;
use support::performance::{Anchor, Run, presets};
use support::*;

const RIGHT_PIECE_MIN: f64 = 0.80;
const DIFFERENT_PIECE_MAX: f64 = 0.40;
const THRESHOLD: f64 = 0.60;

fn confidence(a: &Analysis) -> f64 {
    result_of(a).alignment.confidence
}

#[test]
fn right_piece_takes_with_restarts_skips_and_wrong_notes_score_at_least_080() {
    let engine = test_engine();
    let (id, score) = import(&engine, "scale_g_major.musicxml");
    let wrong = [6, 17, 29, 41, 55];
    let cases = [
        ("clean", presets::clean(1)),
        ("slow", presets::clean(2).with_qpm(60.0)),
        ("fast", presets::clean(3).with_qpm(132.0)),
        ("noisy", presets::clean(4).with_noise(0.01)),
        ("restart", presets::restart_at_bar(5, 9, 2)),
        ("late restart", presets::restart_at_bar(6, 14, 3)),
        ("skip", presets::skip_bars(7, 6, 8)),
        ("wrong notes", presets::wrong_notes(8, &wrong)),
        (
            "restart, skip and wrong notes",
            presets::wrong_notes(9, &[3, 20, 52]).with_runs(vec![
                Run::new(Anchor::Start, Anchor::InMeasure(5, 2)),
                Run::new(Anchor::Measure(4), Anchor::Measure(9)),
                Run::new(Anchor::Measure(12), Anchor::End),
            ]),
        ),
        ("out of tune", presets::tuned(10, -35.0)),
    ];
    let mut lowest = (f64::MAX, "");
    for (name, spec) in cases {
        let perf = spec.perform(&score);
        let analysis = analyse(&engine, &id, &perf, name);
        let c = confidence(&analysis);
        assert!(
            c >= RIGHT_PIECE_MIN,
            "{name}: confidence {c} is below {RIGHT_PIECE_MIN}"
        );
        assert_eq!(
            analysis.outcome,
            Some(Outcome::Analysed),
            "{name}: {:?}",
            analysis.outcome_reason
        );
        assert_eq!(
            result_of(&analysis).alignment.threshold,
            THRESHOLD,
            "{name}"
        );
        if c < lowest.0 {
            lowest = (c, name);
        }
    }
    eprintln!("lowest right-piece confidence: {} ({})", lowest.0, lowest.1);
}

#[test]
fn right_piece_takes_of_the_other_fixtures_score_at_least_080() {
    let engine = test_engine();
    for file in ["double_stops.musicxml", "other_piece.musicxml"] {
        let (id, score) = import(&engine, file);
        // A clean take, and one that goes back to bar 6 after two notes of bar 7 and skips bar 10.
        let clean = presets::clean(12);
        let restart_and_skip = presets::clean(11).with_runs(vec![
            Run::new(Anchor::Start, Anchor::InMeasure(6, 1)),
            Run::new(Anchor::Measure(5), Anchor::Measure(9)),
            Run::new(Anchor::Measure(10), Anchor::End),
        ]);
        for (name, spec) in [("clean", clean), ("restart and skip", restart_and_skip)] {
            let perf = spec.perform(&score);
            let analysis = analyse(&engine, &id, &perf, name);
            let c = confidence(&analysis);
            assert!(c >= RIGHT_PIECE_MIN, "{file} ({name}): confidence {c}");
            assert_eq!(analysis.outcome, Some(Outcome::Analysed), "{file} ({name})");
        }
    }
}

#[test]
fn scenario_3_7_takes_of_a_different_piece_are_low_confidence_with_no_deviations() {
    let engine = test_engine();
    let (scale_id, scale) = import(&engine, "scale_g_major.musicxml");
    let (other_id, other) = import(&engine, "other_piece.musicxml");
    let (ds_id, ds) = import(&engine, "double_stops.musicxml");

    // (what was played, score it is analysed against)
    let cases = [
        ("Wandering Song against the scale", &other, &scale_id, 1),
        ("the scale against Wandering Song", &scale, &other_id, 2),
        ("Double Stops Study against the scale", &ds, &scale_id, 3),
        ("the scale against Double Stops Study", &scale, &ds_id, 4),
        (
            "Wandering Song against Double Stops Study",
            &other,
            &ds_id,
            5,
        ),
        (
            "Double Stops Study against Wandering Song",
            &ds,
            &other_id,
            6,
        ),
    ];
    for (name, played, against, seed) in cases {
        let perf = presets::different_piece(seed).perform(played);
        let analysis = analyse(&engine, against, &perf, name);
        let c = confidence(&analysis);
        eprintln!("different piece: {c:.3} ({name})");
        assert!(
            c <= DIFFERENT_PIECE_MAX,
            "{name}: confidence {c} is above {DIFFERENT_PIECE_MAX}"
        );
        assert_eq!(analysis.outcome, Some(Outcome::LowConfidence), "{name}");
        let reason = analysis.outcome_reason.as_ref().expect("a reason");
        assert!(
            !reason.code.is_empty() && !reason.message.is_empty(),
            "{name}"
        );
        assert!(analysis.error.is_none());
        assert!(analysis.result_digest.is_some(), "{name}");
        let r = result_of(&analysis);
        assert!(r.alignment.confidence < r.alignment.threshold, "{name}");
        assert_eq!(r.alignment.threshold, THRESHOLD);
        // FR-011a: no per-note deviations. The tuning offset is still reported.
        assert_no_deviations(&analysis);
        // The take is kept.
        let take = engine.take(&analysis.take_id).unwrap();
        assert!(take.media.is_some());
        assert_ne!(take.state, TakeState::Receiving);
    }
    // Leaving these takes out of the aggregate (SC-011) is checked with the reports (US4).
}

#[test]
fn a_take_of_the_right_piece_is_not_low_confidence_after_a_different_one() {
    // The verdict belongs to the analysis, not to the engine or the score: a wrong take first,
    // then a right one on the same score.
    let engine = test_engine();
    let (scale_id, scale) = import(&engine, "scale_g_major.musicxml");
    let (_other_id, other) = import(&engine, "other_piece.musicxml");
    let wrong = analyse(
        &engine,
        &scale_id,
        &presets::different_piece(1).perform(&other),
        "wrong",
    );
    let right = analyse(
        &engine,
        &scale_id,
        &presets::clean(2).perform(&scale),
        "right",
    );
    assert_eq!(wrong.outcome, Some(Outcome::LowConfidence));
    assert_eq!(right.outcome, Some(Outcome::Analysed));
    assert!(confidence(&right) >= RIGHT_PIECE_MIN);
}

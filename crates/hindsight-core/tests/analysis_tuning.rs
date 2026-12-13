//! US3: a take that is tuned away from A4 = 440 Hz (quickstart scenario 3.4; SC-005).
//!
//! The reported `tuning_offset_cents` must be within 3 cents of the offset the take was made with,
//! and the per-note deviations, which have the offset removed, must still be within 5 cents of the
//! true deviations.
mod analysis_common;
mod support;

use analysis_common::*;
use support::performance::presets;
use support::*;

/// Analyse a take that is `offset` cents out of tune and check everything against its truth.
fn check_offset(offset: f64, seed: u64) {
    let engine = test_engine();
    let (id, score) = import(&engine, "scale_g_major.musicxml");
    let perf = presets::tuned(seed, offset).perform(&score);
    assert_eq!(perf.truth.tuning_offset_cents, offset);

    let analysis = analyse(&engine, &id, &perf, &format!("tuned-{offset}"));
    assert_analysed(&analysis, 0.80);
    assert_tuning(&perf.truth, &analysis);
    // `assert_notes` checks the measured pitch against the sounding pitch (offset included) and
    // the deviation against the true deviation (offset removed), each within 5 cents.
    let counts = assert_notes(&perf.truth, &analysis, MIN_MATCHED);
    assert_eq!(counts.expected, 64);
    assert_jumps(&perf.truth, &analysis);
    assert_missed(&perf.truth, &analysis);
    // A tuning offset alone must not turn right notes into wrong ones.
    assert_eq!(
        result_of(&analysis)
            .matches
            .iter()
            .filter(|m| m.status == hindsight_core::MatchStatus::WrongPitch)
            .count(),
        0
    );
}

#[test]
fn scenario_3_4_an_offset_of_minus_35_cents() {
    check_offset(-35.0, 1);
}

#[test]
fn scenario_3_4_an_offset_of_plus_140_cents() {
    check_offset(140.0, 2);
}

#[test]
fn scenario_3_4_an_offset_beyond_a_semitone_in_the_other_direction() {
    check_offset(-140.0, 3);
}

#[test]
fn scenario_3_4_an_in_tune_take_reports_no_offset() {
    check_offset(0.0, 4);
}

//! A take that never came from a file goes through the seam and the whole analysis.
//!
//! `MemorySource` needs no codec, so these tests are what proves the engine analyses audio from
//! any source that speaks the seam format.
mod analysis_common;
mod support;

use analysis_common::*;
use hindsight_audio::MemorySource;
use hindsight_core::*;
use std::sync::Arc;
use support::performance::presets;
use support::*;

#[test]
fn a_synthetic_tone_is_a_complete_take_with_no_stored_copy_and_is_analysed() {
    let engine = test_engine();
    let (score_id, _) = import(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score_id, Some("tone".into())).unwrap();
    let attached = engine
        .attach_source(&take.id, Arc::new(MemorySource::tone(220.0, 3.0)))
        .unwrap();
    assert_eq!(attached.state, TakeState::Complete);

    let media = attached.media.as_ref().expect("media record");
    assert_eq!(media.container, "memory");
    assert_eq!(media.stored_path, None);
    assert_eq!(media.sha256, None);
    assert_eq!(media.size_bytes, None);
    assert!((media.duration_seconds - 3.0).abs() < 1e-9);
    assert!(!media.has_video && media.audio_track.is_none());

    let analysis = run_analysis(&engine, &take.id);
    assert_eq!(analysis.versions.decoder, "none");
    assert_eq!(analysis.progress.stage, Stage::Done);
    assert!(analysis.error.is_none());
    assert_eq!(engine.take(&take.id).unwrap().state, TakeState::Analysed);
    // A steady tone is no performance of the scale: the verdict says so and carries no result.
    assert_eq!(analysis.outcome, Some(Outcome::NotAnalysable));
    assert_eq!(analysis.outcome_reason.unwrap().code, "no_pitched_notes");
    assert!(analysis.result.is_none());
}

#[test]
fn a_performance_at_the_seam_rate_is_analysed_within_the_ground_truth_tolerances() {
    let engine = test_engine();
    let (score_id, score) = import(&engine, "scale_g_major.musicxml");
    let perf = presets::clean(31).with_offset(-15.0).perform(&score);
    assert_eq!(perf.sample_rate, hindsight_audio::SAMPLE_RATE);
    let take = take_with(&engine, &score_id, &perf, "memory");
    let analysis = run_analysis(&engine, &take);

    assert_eq!(analysis.versions.decoder, "none");
    assert_analysed(&analysis, 0.80);
    assert_eq!(engine.take(&take).unwrap().state, TakeState::Analysed);
    let counts = assert_notes(&perf.truth, &analysis, MIN_MATCHED);
    assert_eq!(counts.expected, 64);
    assert_jumps(&perf.truth, &analysis);
    assert_missed(&perf.truth, &analysis);
    assert_tuning(&perf.truth, &analysis);

    let media = engine.take(&take).unwrap().media.unwrap();
    assert_eq!(media.container, "memory");
    assert!(media.stored_path.is_none() && media.sha256.is_none());
}

#[test]
fn the_same_samples_give_the_same_digest_every_time() {
    let engine = test_engine();
    let (score_id, score) = import(&engine, "scale_g_major.musicxml");
    let perf = presets::clean(32).perform(&score);
    let first = analyse(&engine, &score_id, &perf, "first");
    let second = analyse(&engine, &score_id, &perf, "second");
    assert_eq!(first.result_digest, second.result_digest);
}

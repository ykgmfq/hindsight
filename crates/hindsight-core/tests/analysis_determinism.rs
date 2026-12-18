//! US3: determinism and re-runs (FR-012, SC-006, ADR 0007).
//!
//! The digest covers the outcome and the result and nothing else, and the result is a pure
//! function of the media bytes, the score model and the versions. With the versions fixed, equal
//! inputs must give equal digests, whatever the take, analysis or engine.
mod analysis_common;
mod support;

use analysis_common::*;
use hindsight_core::*;
use sha2::{Digest, Sha256};
use support::performance::{Anchor, Performance, Run, presets};
use support::*;

/// The first eight bars with vibrato, noise and onset jitter: realistic, but short (20 s).
fn take_audio(score: &Score) -> Performance {
    presets::clean(3)
        .with_runs(vec![Run::new(Anchor::Start, Anchor::Measure(8))])
        .perform(score)
}

/// Canonical JSON: keys sorted, no whitespace.
fn canonical(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .into_iter()
                .map(|k| {
                    format!(
                        "{}:{}",
                        serde_json::Value::String(k.clone()),
                        canonical(&map[k])
                    )
                })
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        serde_json::Value::Array(items) => {
            format!(
                "[{}]",
                items.iter().map(canonical).collect::<Vec<_>>().join(",")
            )
        }
        other => other.to_string(),
    }
}

/// SHA-256 of the canonical JSON of the outcome and the result, written again here from ADR 0007.
fn expected_digest(a: &Analysis) -> String {
    let value = serde_json::json!({ "outcome": a.outcome, "result": a.result });
    Sha256::digest(canonical(&value).as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn scenario_3_6_two_runs_on_one_take_give_identical_digests() {
    let engine = test_engine();
    let (id, score) = import(&engine, "scale_g_major.musicxml");
    let perf = take_audio(&score);
    let take = take_with(&engine, &id, &perf, "twice");

    // start_analysis returns at once with a queued job and nothing derived from the take.
    let queued = engine.start_analysis(&take).unwrap();
    assert_eq!(queued.state, AnalysisState::Queued);
    assert!(queued.outcome.is_none() && queued.result.is_none() && queued.result_digest.is_none());
    assert_eq!(queued.take_id, take);
    assert_eq!(queued.score_id, id);
    let first = wait_for_analysis(&engine, &queued.id);
    assert_analysed(&first, 0.80);
    assert_notes(&perf.truth, &first, MIN_MATCHED);
    let first_snapshot = engine.analysis(&first.id).unwrap();

    let second = run_analysis(&engine, &take);

    // A re-run creates a new Analysis...
    assert_ne!(first.id, second.id);
    let listed = engine.analyses(&take).unwrap();
    assert_eq!(
        listed.iter().map(|a| a.id.clone()).collect::<Vec<_>>(),
        [first.id.clone(), second.id.clone()],
        "oldest first"
    );
    assert!(
        listed.iter().all(|a| a.result.is_none()),
        "listings carry no result"
    );
    assert_eq!(
        engine.take(&take).unwrap().analysis_ids,
        [first.id.clone(), second.id.clone()]
    );
    // ...and leaves the earlier one untouched.
    assert_eq!(engine.analysis(&first.id).unwrap(), first_snapshot);

    // Identical digests and identical results (SC-006).
    let d1 = first.result_digest.as_deref().expect("digest");
    let d2 = second.result_digest.as_deref().expect("digest");
    assert_eq!(d1.len(), 64);
    assert!(d1.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(d1, d2);
    assert_eq!(first.result, second.result);
    assert_eq!(first.outcome, second.outcome);
    // The beats figures are in the result the digest covers, and they repeat exactly.
    let beats = |a: &Analysis| -> Vec<Option<f64>> {
        result_of(a)
            .matches
            .iter()
            .map(|m| m.onset_deviation_beats)
            .collect()
    };
    assert!(beats(&first).iter().any(Option::is_some));
    assert_eq!(beats(&first), beats(&second));
    // The digest is the SHA-256 of the canonical JSON of outcome and result, and of nothing else:
    // ids, times and the review status are not in it.
    assert_eq!(d1, expected_digest(&first));
    assert_ne!(first.queued_at, second.queued_at);

    // The versions are recorded and are the engine's.
    let info = engine.info();
    assert_eq!(first.versions, second.versions);
    assert_eq!(first.versions.analysis_version, info.analysis_version);
    assert!(!first.versions.decoder.is_empty());
}

#[test]
fn scenario_3_6_the_digest_ignores_everything_but_outcome_and_result() {
    let engine = test_engine();
    let (id, score) = import(&engine, "scale_g_major.musicxml");
    let perf = take_audio(&score);
    let take_a = take_with(&engine, &id, &perf, "a");
    let take_b = take_with(&engine, &id, &perf, "b");

    let a = run_analysis(&engine, &take_a);
    // Another take with the same media bytes, after the score's review status changed.
    engine
        .set_review_status(&id, ReviewStatus::Checked)
        .unwrap();
    let b = run_analysis(&engine, &take_b);
    assert_ne!(a.score_review_status, b.score_review_status);
    assert_ne!(a.take_id, b.take_id);
    assert_eq!(a.result_digest, b.result_digest);
    assert_eq!(a.result, b.result);

    // A completely separate engine (own worker, own ids) agrees too.
    let other = test_engine();
    let (other_id, _) = import(&other, "scale_g_major.musicxml");
    let c = analyse(&other, &other_id, &perf, "c");
    assert_ne!(c.score_id, a.score_id);
    assert_eq!(c.result_digest, a.result_digest);
    assert_eq!(c.result, a.result);
}

#[test]
fn scenario_3_6_different_audio_gives_a_different_digest() {
    let engine = test_engine();
    let (id, score) = import(&engine, "scale_g_major.musicxml");
    let one = analyse(&engine, &id, &take_audio(&score), "one");
    let other = presets::clean(9)
        .with_runs(vec![Run::new(Anchor::Start, Anchor::Measure(8))])
        .perform(&score);
    let two = analyse(&engine, &id, &other, "two");
    assert_ne!(one.result_digest, two.result_digest);
}

#[test]
fn scenario_3_6_repeated_runs_stay_identical_for_a_not_analysable_take() {
    let engine = test_engine();
    let (id, _score) = import(&engine, "scale_g_major.musicxml");
    let take = take_with(&engine, &id, &presets::silence(3.0), "silence");
    let a = run_analysis(&engine, &take);
    let b = run_analysis(&engine, &take);
    assert_ne!(a.id, b.id);
    assert_eq!(a.outcome, Some(Outcome::NotAnalysable));
    assert_eq!(a.outcome, b.outcome);
    assert_eq!(a.outcome_reason, b.outcome_reason);
    assert_eq!(a.result_digest, b.result_digest);
}

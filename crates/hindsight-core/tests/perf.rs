//! Timing checks (T087). They are `#[ignore]`d because they are slow and only meaningful with
//! optimisation. Run them with
//!
//! ```sh
//! cargo test -p hindsight-core --release -- --ignored perf
//! ```
//!
//! * SC-002: importing `suite_prelude.musicxml` takes less than 5 s.
//! * SC-003: analysing a synthetic 5-minute take takes no longer than 5 minutes (the design target
//!   is under 30 s). The actual times are printed (`--nocapture` is not needed for a failing test,
//!   but add it to see them on success).
mod support;

use hindsight_core::*;
use std::time::{Duration, Instant};
use support::performance::presets;
use support::*;

/// SC-002 limit.
const IMPORT_LIMIT: Duration = Duration::from_secs(5);
/// SC-003 limit.
const ANALYSIS_LIMIT: Duration = Duration::from_secs(5 * 60);
/// The design target for SC-003, reported but not enforced.
const ANALYSIS_TARGET: Duration = Duration::from_secs(30);
/// Length of the synthetic take.
const TAKE_SECONDS: f64 = 300.0;

#[test]
#[ignore = "perf: run with --release -- --ignored perf"]
fn perf_import_suite_prelude_under_5_seconds() {
    let engine = test_engine();
    let mut req = ImportScore::new(score_fixture("suite_prelude.musicxml"));
    req.detect_sidecar = false;
    req.provenance = Some(DeclaredProvenance::HandAuthored);

    let start = Instant::now();
    let summary = engine.import_score(req).expect("import suite_prelude");
    let elapsed = start.elapsed();

    println!(
        "perf: import of suite_prelude.musicxml ({} measures) took {:.3} s (limit {} s)",
        summary.measure_count,
        elapsed.as_secs_f64(),
        IMPORT_LIMIT.as_secs()
    );
    assert!(
        elapsed < IMPORT_LIMIT,
        "import took {:.3} s, SC-002 allows {} s",
        elapsed.as_secs_f64(),
        IMPORT_LIMIT.as_secs()
    );
}

#[test]
#[ignore = "perf: run with --release -- --ignored perf"]
fn perf_analysis_of_a_five_minute_take_within_five_minutes() {
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");

    let gen_start = Instant::now();
    let performance = presets::long_take(3, TAKE_SECONDS).perform(&score);
    assert!(
        performance.duration_s() >= TAKE_SECONDS,
        "the synthetic take is {:.1} s long",
        performance.duration_s()
    );
    let wav = performance.to_temp_wav("long_take");
    println!(
        "perf: synthesised a {:.1} s take in {:.3} s",
        performance.duration_s(),
        gen_start.elapsed().as_secs_f64()
    );

    let take = engine
        .create_take(&score.summary.id, Some("perf".into()))
        .expect("create take");
    let attach_start = Instant::now();
    let take = engine.attach_media(&take.id, &wav.path).expect("attach");
    println!(
        "perf: attach_media took {:.3} s",
        attach_start.elapsed().as_secs_f64()
    );

    let start = Instant::now();
    let queued = engine.start_analysis(&take.id).expect("start analysis");
    let done = wait_for_analysis_timeout(
        &engine,
        &queued.id,
        ANALYSIS_LIMIT + Duration::from_secs(30),
    );
    let elapsed = start.elapsed();

    println!(
        "perf: analysis of a {:.1} s take took {:.3} s (limit {} s, design target {} s), state {:?}, outcome {:?}",
        performance.duration_s(),
        elapsed.as_secs_f64(),
        ANALYSIS_LIMIT.as_secs(),
        ANALYSIS_TARGET.as_secs(),
        done.state,
        done.outcome
    );
    assert_eq!(
        done.state,
        AnalysisState::Succeeded,
        "analysis: {:?}",
        done.error
    );
    assert!(
        elapsed <= ANALYSIS_LIMIT,
        "analysis took {:.1} s, SC-003 allows {} s",
        elapsed.as_secs_f64(),
        ANALYSIS_LIMIT.as_secs()
    );
    if elapsed > ANALYSIS_TARGET {
        println!(
            "perf: note: above the {} s design target (still within SC-003)",
            ANALYSIS_TARGET.as_secs()
        );
    }
}

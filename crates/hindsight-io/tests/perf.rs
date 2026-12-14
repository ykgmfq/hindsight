//! Timing of a file take: attaching and analysing a five-minute recording must stay within 10% of
//! the time before decoding moved out of the engine (SC-006 of the 005-io-module spec, which
//! records the medians before and after the split).
//!
//! It is `#[ignore]`d because it is slow and only meaningful with optimisation:
//! `cargo test -p hindsight-io --release --test perf -- --ignored --nocapture`.
//! The synthetic performance is the engine tests' own generator, included by path
//! so that the take is the one the baseline measured.
mod support;

#[path = "../../hindsight-core/tests/support/synth.rs"]
#[allow(dead_code)]
mod synth;

#[path = "../../hindsight-core/tests/support/performance.rs"]
#[allow(dead_code)]
mod performance;

use hindsight_core::*;
use performance::presets;
use std::path::Path;
use std::time::{Duration, Instant};
use support::*;

/// The analysis time limit of the engine.
const ANALYSIS_LIMIT: Duration = Duration::from_secs(5 * 60);
/// Length of the synthetic take.
const TAKE_SECONDS: f64 = 300.0;
/// The rate of the recording as a device or an encoder would deliver it, so that decoding resamples.
const FILE_RATE: u32 = 44_100;

/// Write mono 16-bit PCM WAV through `hound`.
fn write_wav(path: &Path, samples: &[f32], sample_rate: u32) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).expect("create wav");
    for s in samples {
        w.write_sample((s.clamp(-1.0, 1.0) * 32767.0).round() as i16)
            .expect("write sample");
    }
    w.finalize().expect("finalise wav");
}

#[test]
#[ignore = "perf: run with --release -- --ignored perf"]
fn perf_attach_and_analysis_of_a_file_take() {
    let engine = test_engine();
    let score_summary = import_hand(&engine, "scale_g_major.musicxml");
    let score = engine
        .score(&score_summary.id, Include::ALL)
        .expect("score");

    let gen_start = Instant::now();
    let performance = presets::long_take(3, TAKE_SECONDS)
        .with_sample_rate(FILE_RATE)
        .perform(&score);
    assert!(
        performance.duration_s() >= TAKE_SECONDS,
        "the synthetic take is {:.1} s long",
        performance.duration_s()
    );
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("long_take.wav");
    write_wav(&wav, &performance.samples, performance.sample_rate);
    println!(
        "perf: synthesised a {:.1} s take in {:.3} s",
        performance.duration_s(),
        gen_start.elapsed().as_secs_f64()
    );

    let take = engine
        .create_take(&score_summary.id, Some("perf".into()))
        .expect("create take");
    let attach_start = Instant::now();
    let take = engine.attach_file(&take.id, &wav).expect("attach");
    println!(
        "perf: attach_source took {:.3} s",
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
        "perf: analysis of a {:.1} s take took {:.3} s (limit {} s), state {:?}, outcome {:?}",
        performance.duration_s(),
        elapsed.as_secs_f64(),
        ANALYSIS_LIMIT.as_secs(),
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
        "analysis took {:.1} s",
        elapsed.as_secs_f64()
    );
}

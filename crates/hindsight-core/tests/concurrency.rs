//! US3: the engine stays responsive while a long analysis runs (FR-022),
//! the job belongs to the engine and not to the thread that started it, and `shutdown` or dropping
//! the last handle in the middle of a job stops cleanly (ADR 0008).
//!
//! The take is about two minutes of music, long enough to outlast the calls. The 5-minute timing
//! case lives in `perf.rs`.
mod analysis_common;
mod support;

use analysis_common::*;
use hindsight_core::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};
use support::performance::presets;
use support::*;

const CALLS: usize = 100;
const LIMIT: Duration = Duration::from_millis(50);
const LONG_TAKE_SECONDS: f64 = 120.0;

/// A take of about two minutes: the 16-bar scale, played again and again.
fn long_take(engine: &Engine) -> (ScoreId, TakeId) {
    let (id, score) = import(engine, "scale_g_major.musicxml");
    let perf = presets::long_take(1, LONG_TAKE_SECONDS).perform(&score);
    assert!(perf.duration_s() >= LONG_TAKE_SECONDS);
    let take = take_with(engine, &id, &perf, "long");
    (id, take)
}

/// True for a state that no longer changes.
fn is_finished(state: AnalysisState) -> bool {
    matches!(state, AnalysisState::Succeeded | AnalysisState::Failed)
}

/// An engine whose work directory is created inside `parent`.
fn engine_in(parent: &std::path::Path) -> Engine {
    Engine::new(EngineConfig {
        work_dir: Some(parent.to_path_buf()),
        ..EngineConfig::default()
    })
    .expect("engine")
}

#[test]
fn scenario_3_10_calls_return_in_under_50_ms_while_a_long_analysis_runs() {
    let engine = test_engine();
    let (_score, take) = long_take(&engine);

    // The job is started by a thread that ends straight away (FR-022).
    let starter = {
        let (engine, take) = (engine.clone(), take.clone());
        std::thread::spawn(move || {
            let t = Instant::now();
            let queued = engine.start_analysis(&take).expect("start_analysis");
            (queued, t.elapsed())
        })
    };
    let (queued, start_time) = starter.join().expect("starter thread");
    assert_eq!(queued.state, AnalysisState::Queued);
    assert!(start_time < LIMIT, "start_analysis took {start_time:?}");

    // Another thread asks for scores and takes while the job runs.
    let ready = Arc::new(Barrier::new(2));
    let asker = {
        let (engine, take, analysis, ready) = (
            engine.clone(),
            take.clone(),
            queued.id.clone(),
            Arc::clone(&ready),
        );
        std::thread::spawn(move || {
            ready.wait();
            let mut slowest = Duration::ZERO;
            let mut running_seen = 0;
            let mut first_state = None;
            for _ in 0..CALLS {
                let t = Instant::now();
                let scores = engine.scores().expect("scores");
                slowest = slowest.max(t.elapsed());
                assert_eq!(scores.len(), 1);

                let t = Instant::now();
                let taken = engine.take(&take).expect("take");
                slowest = slowest.max(t.elapsed());
                assert_eq!(taken.state, TakeState::Complete);
                assert!(taken.media.is_some());

                // Polling the job is a call too, and must not wait for it either.
                let t = Instant::now();
                let a = engine.analysis(&analysis).expect("analysis");
                slowest = slowest.max(t.elapsed());
                first_state.get_or_insert(a.state);
                if !is_finished(a.state) {
                    running_seen += 1;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            (slowest, running_seen, first_state.unwrap())
        })
    };
    ready.wait();
    let (slowest, running_seen, first_state) = asker.join().expect("asker thread");

    assert!(
        slowest < LIMIT,
        "the slowest call took {slowest:?} (limit {LIMIT:?})"
    );
    assert!(
        !is_finished(first_state) && running_seen > 0,
        "the analysis was over before the calls began ({first_state:?}); the take is too short"
    );

    // The job was not tied to the thread that started it: it finishes on its own.
    let done = wait_for_analysis(&engine, &queued.id);
    assert_eq!(done.state, AnalysisState::Succeeded, "{:?}", done.error);
    assert_eq!(
        done.outcome,
        Some(Outcome::Analysed),
        "{:?}",
        done.outcome_reason
    );
    assert!(result_of(&done).duration_seconds >= LONG_TAKE_SECONDS - 1.0);
    assert_eq!(engine.take(&take).unwrap().state, TakeState::Analysed);
}

#[test]
fn scenario_3_10_a_job_survives_every_handle_the_caller_started_it_with() {
    // The starting thread owns a clone of the engine and drops it with the thread; the original
    // handle stays, so the job must carry on (the engine, not the handle, owns the worker).
    let engine = test_engine();
    let (id, score) = import(&engine, "scale_g_major.musicxml");
    let perf = presets::clean(1).perform(&score);
    let take = take_with(&engine, &id, &perf, "survivor");
    let analysis = {
        let (engine, take) = (engine.clone(), take.clone());
        std::thread::spawn(move || engine.start_analysis(&take).unwrap().id)
            .join()
            .unwrap()
    };
    let done = wait_for_analysis(&engine, &analysis);
    assert_eq!(done.state, AnalysisState::Succeeded);
    assert_eq!(done.outcome, Some(Outcome::Analysed));
}

#[test]
fn scenario_3_10_a_second_job_queues_behind_the_first_without_blocking_calls() {
    let engine = test_engine();
    let (id, score) = import(&engine, "scale_g_major.musicxml");
    let take = take_with(&engine, &id, &presets::clean(1).perform(&score), "pair");
    let first = engine.start_analysis(&take).unwrap();

    let t = Instant::now();
    let second = engine.start_analysis(&take).unwrap();
    assert!(
        t.elapsed() < LIMIT,
        "start_analysis blocked on the running job"
    );
    assert_ne!(first.id, second.id);
    let listed = engine.analyses(&take).unwrap();
    assert_eq!(listed.len(), 2);

    // Progress is a stage and a fraction, nothing else, and the fraction never goes backwards.
    let mut last = 0.0;
    let stop = Arc::new(AtomicBool::new(false));
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) && !stop.load(Ordering::Relaxed) {
        let a = engine.analysis(&first.id).unwrap();
        assert!(a.progress.fraction >= last, "progress went backwards");
        assert!((0.0..=1.0).contains(&a.progress.fraction));
        last = a.progress.fraction;
        if is_finished(a.state) {
            stop.store(true, Ordering::Relaxed);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // Let both finish so the engine shuts down in a quiet state (the second may wait its turn).
    let a = wait_for_analysis(&engine, &first.id);
    let b = wait_for_analysis(&engine, &second.id);
    assert_eq!(a.state, AnalysisState::Succeeded);
    assert_eq!(b.state, AnalysisState::Succeeded);
    assert_eq!(a.result_digest, b.result_digest);
}

/// Wait until the job has left the queue.
fn wait_until_running(engine: &Engine, id: &AnalysisId) {
    let start = Instant::now();
    loop {
        let a = engine.analysis(id).unwrap();
        if a.state == AnalysisState::Running {
            return;
        }
        assert!(
            !is_finished(a.state),
            "the job finished before it could be interrupted"
        );
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "job never started"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn scenario_3_10_shutdown_in_the_middle_of_a_job_stops_cleanly() {
    let parent = tempfile::tempdir().unwrap();
    let engine = engine_in(parent.path());
    let (_id, take) = long_take(&engine);
    let running = engine.start_analysis(&take).unwrap();
    let queued = engine.start_analysis(&take).unwrap();
    wait_until_running(&engine, &running.id);
    std::thread::sleep(Duration::from_millis(100));

    // shutdown cancels the queued job, stops the running one at its next stage boundary,
    // joins the worker and removes the work directory. It must not wait for the whole job.
    let handle = engine.clone();
    let t = Instant::now();
    let joined = std::thread::spawn(move || handle.shutdown());
    let deadline = Instant::now() + Duration::from_secs(120);
    while !joined.is_finished() {
        assert!(Instant::now() < deadline, "shutdown hangs");
        std::thread::sleep(Duration::from_millis(5));
    }
    joined.join().expect("shutdown thread");
    eprintln!("shutdown took {:?}", t.elapsed());

    // Nothing is left behind and every call now says the engine is shut down.
    assert_eq!(
        std::fs::read_dir(parent.path()).unwrap().count(),
        0,
        "the work directory must be gone"
    );
    for err in [
        engine.analysis(&running.id).unwrap_err(),
        engine.analysis(&queued.id).unwrap_err(),
        engine.take(&take).unwrap_err(),
        engine.scores().unwrap_err(),
        engine.start_analysis(&take).unwrap_err(),
    ] {
        assert_eq!(err.kind, ErrorKind::Internal, "{err}");
    }
    // A second shutdown is harmless.
    engine.shutdown();
}

#[test]
fn scenario_3_10_dropping_the_last_handle_in_the_middle_of_a_job_stops_cleanly() {
    let parent = tempfile::tempdir().unwrap();
    let engine = engine_in(parent.path());
    let (_id, take) = long_take(&engine);
    let running = engine.start_analysis(&take).unwrap();
    wait_until_running(&engine, &running.id);

    let other_handle = engine.clone();
    drop(engine);
    // One handle is left: the job carries on and calls work.
    assert!(other_handle.analysis(&running.id).is_ok());

    let t = Instant::now();
    let joined = std::thread::spawn(move || drop(other_handle));
    let deadline = Instant::now() + Duration::from_secs(120);
    while !joined.is_finished() {
        assert!(Instant::now() < deadline, "dropping the last handle hangs");
        std::thread::sleep(Duration::from_millis(5));
    }
    joined.join().expect("drop thread");
    eprintln!("drop took {:?}", t.elapsed());
    assert_eq!(
        std::fs::read_dir(parent.path()).unwrap().count(),
        0,
        "the work directory must be gone"
    );
}

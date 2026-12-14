//! Timing checks for SC-002 (import), SC-003 (analysis) and the notation lookup. They are `#[ignore]`d because they are
//! slow and only meaningful with optimisation; the README has the command.
mod support;

use hindsight_core::*;
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::performance::presets;
use support::*;

/// SC-002 limit.
const IMPORT_LIMIT: Duration = Duration::from_secs(5);
/// SC-003 limit.
const ANALYSIS_LIMIT: Duration = Duration::from_secs(5 * 60);
/// The design target for SC-003, reported but not enforced.
const ANALYSIS_TARGET: Duration = Duration::from_secs(30);
/// Design target for `Engine::notation` on a 3,000-note score, so a GUI can call it on its UI thread.
const NOTATION_LIMIT: Duration = Duration::from_millis(10);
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

/// A MusicXML score of `measures` 4/4 measures of sixteenths (sixteen notes each).
fn long_score(measures: usize) -> String {
    let steps = ["C", "D", "E", "F", "G", "A", "B", "C"];
    let mut body = String::new();
    for m in 1..=measures {
        body.push_str(&format!("<measure number=\"{m}\">"));
        if m == 1 {
            body.push_str("<attributes><divisions>4</divisions><key><fifths>0</fifths></key><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>F</sign><line>4</line></clef></attributes>");
        }
        for i in 0..16 {
            body.push_str(&format!(
                "<note><pitch><step>{}</step><octave>3</octave></pitch><duration>1</duration><voice>1</voice><type>16th</type></note>",
                steps[(m + i) % 8]
            ));
        }
        body.push_str("</measure>");
    }
    format!(
        "<?xml version=\"1.0\"?><score-partwise version=\"4.0\"><part-list><score-part id=\"P1\"><part-name>Cello</part-name></score-part></part-list><part id=\"P1\">{body}</part></score-partwise>"
    )
}

#[test]
#[ignore = "perf: run with --release -- --ignored perf"]
fn perf_notation_of_a_3000_note_score_under_10_ms_and_import_under_5_seconds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.musicxml");
    std::fs::write(&path, long_score(188)).unwrap();
    let engine = test_engine();
    let mut req = ImportScore::new(path);
    req.detect_sidecar = false;
    req.provenance = Some(DeclaredProvenance::HandAuthored);

    let start = Instant::now();
    let summary = engine.import_score(req).expect("import");
    let import = start.elapsed();
    assert!(summary.note_count >= 3000, "{} notes", summary.note_count);
    assert!(
        import < IMPORT_LIMIT,
        "import took {:.3} s, SC-002 allows {} s",
        import.as_secs_f64(),
        IMPORT_LIMIT.as_secs()
    );

    let start = Instant::now();
    let notation = engine.notation(&summary.id).expect("notation");
    let elapsed = start.elapsed();
    println!(
        "perf: import of {} notes took {:.3} s, notation took {:.3} ms (limit {} ms)",
        summary.note_count,
        import.as_secs_f64(),
        elapsed.as_secs_f64() * 1000.0,
        NOTATION_LIMIT.as_millis()
    );
    assert_eq!(notation.measures.len(), 188);
    assert!(
        elapsed < NOTATION_LIMIT,
        "notation took {:.3} ms, the target is {} ms",
        elapsed.as_secs_f64() * 1000.0,
        NOTATION_LIMIT.as_millis()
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
    let source = performance.to_source("long_take");
    println!(
        "perf: synthesised a {:.1} s take in {:.3} s",
        performance.duration_s(),
        gen_start.elapsed().as_secs_f64()
    );

    let take = engine
        .create_take(&score.summary.id, Some("perf".into()))
        .expect("create take");
    let attach_start = Instant::now();
    let take = engine
        .attach_source(&take.id, Arc::new(source))
        .expect("attach");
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

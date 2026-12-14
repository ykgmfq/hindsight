//! From a score and recordings to reports, through the public API only, the way a GUI would
//! (SC-001): import, create a take, attach its finished recording as a file source, analyse,
//! report.
//!
//! ```sh
//! cargo run -p hindsight-io --example score_to_report -- SCORE.musicxml TAKE.m4a [TAKE2.webm]
//! ```
//!
//! Without arguments it uses the committed fixtures. A real GUI would call `import_score` and
//! `attach_source` on a worker thread, because they block while a file is read; here the main
//! thread is all there is.

use hindsight_core::{
    AnalysisState, DeclaredProvenance, Engine, EngineConfig, ImportScore, Include, Outcome,
};
use hindsight_io::FileSource;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Run the workflow on the given score and takes, or on the committed fixtures.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let scores =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hindsight-core/tests/fixtures/scores");
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let score_path = args
        .next()
        .unwrap_or_else(|| scores.join("scale_g_major.musicxml"));
    let mut takes: Vec<PathBuf> = args.collect();
    if takes.is_empty() {
        takes.push(fixtures.join("media/scale_g_major.m4a"));
        takes.push(fixtures.join("media/scale_g_major_restart.webm"));
    }

    let engine = Engine::new(EngineConfig::default())?;

    // 1. Import the score. Paths must be absolute.
    let mut request = ImportScore::new(std::path::absolute(&score_path)?);
    request.provenance = Some(DeclaredProvenance::HandAuthored);
    let summary = engine.import_score(request)?;
    let score = engine.score(&summary.id, Include::ALL)?;
    println!(
        "{}: {} measures, review status {}",
        summary.title,
        score.measures.as_ref().map_or(0, Vec::len),
        summary.review_status
    );

    for path in &takes {
        // 2. Create the take, then hand over the finished recording. Until `attach_source`
        //    succeeds, the take is `receiving` and nothing derived from it is available.
        let take = engine.create_take(
            &summary.id,
            path.file_name().and_then(|n| n.to_str()).map(String::from),
        )?;
        engine.attach_source(
            &take.id,
            Arc::new(FileSource::new(std::path::absolute(path)?)),
        )?;

        // 3. Queue the analysis and poll it. It runs on the engine's own thread.
        let queued = engine.start_analysis(&take.id)?;
        let analysis = loop {
            let a = engine.analysis(&queued.id)?;
            if matches!(a.state, AnalysisState::Succeeded | AnalysisState::Failed) {
                break a;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        if analysis.state == AnalysisState::Failed {
            let why = analysis.error.map(|e| e.message).unwrap_or_default();
            return Err(format!("analysis of {} failed: {why}", path.display()).into());
        }

        // 4. The report. It names its reference and the score's review status.
        let report = engine.take_report(&take.id)?;
        println!("\n{}", path.display());
        println!(
            "  outcome {:?}, tuning offset {:.1} cents against A4 = 440 Hz",
            report.outcome,
            report.tuning_offset_cents.unwrap_or(0.0)
        );
        println!(
            "  reference: {} (v{})",
            report.common.reference.name, report.common.reference.version
        );
        if let Some(notice) = &report.common.unreviewed_notice {
            println!("  notice: {notice}");
        }
        if report.outcome == Outcome::Analysed {
            println!(
                "  {} notes measured, {} correct",
                report.counts.matched, report.counts.correct
            );
            for f in &report.common.findings {
                println!("  finding: {}", f.text);
            }
        } else if let Some(reason) = &report.outcome_reason {
            println!("  no per-note figures: {}", reason.message);
        }
    }

    // 5. The aggregate over every take of the score.
    let aggregate = engine.aggregate_report(&summary.id)?;
    println!(
        "\naggregate: {} of {} takes included, low_sample = {}",
        aggregate.included.len(),
        aggregate.takes_total,
        aggregate.common.low_sample
    );
    for f in &aggregate.common.findings {
        println!("  finding: {}", f.text);
    }
    Ok(())
}

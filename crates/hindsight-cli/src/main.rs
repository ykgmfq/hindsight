//! `hindsight`: a thin command-line layer over `hindsight-core` for scripts.
//!
//! Output and exit codes are described in the engine API contract.

#[cfg(feature = "shared")]
use hindsight as _;

use clap::{Args, CommandFactory, Parser, Subcommand};
use hindsight_core::{
    API_VERSION, AggregateReport, Analysis, AnalysisState, ConsistencyIssue, DeclaredProvenance,
    Engine, EngineConfig, Error, ErrorKind, ImportScore, Include, IssueKind, Progress, Rating,
    Rational, ReviewStatus, ScoreSummary, ScoreWithNotation, SystemInfo, Take, TakeReport,
};
use hindsight_io::{DecoderVersions, FileSource};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

#[derive(Parser)]
#[command(
    name = "hindsight",
    version,
    about = "Hindsight practice analysis engine"
)]
/// The command line.
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// The subcommands.
#[derive(Subcommand)]
enum Command {
    /// Import a score, analyse one or more takes against it and print the reports.
    Run(RunArgs),
    /// Check a score file without analysing anything; exit 1 if it is unreadable or inconsistent.
    Verify(VerifyArgs),
    /// Import a score and print its structure, status and consistency.
    Score(ScoreArgs),
    /// Print the engine, analysis, reference and decoder versions.
    Info(InfoArgs),
}

/// Arguments of `verify`.
#[derive(Args)]
struct VerifyArgs {
    /// MusicXML (`.musicxml`, `.xml`) or compressed (`.mxl`) score.
    path: PathBuf,
    /// Part id, when the cello part cannot be identified.
    #[arg(long)]
    part: Option<String>,
    /// Indent the JSON.
    #[arg(long)]
    pretty: bool,
}

/// Arguments of `score`.
#[derive(Args)]
struct ScoreArgs {
    /// MusicXML (`.musicxml`, `.xml`) or compressed (`.mxl`) score.
    path: PathBuf,
    /// Provenance for a score that names no OMR tool.
    #[arg(long, value_parser = parse_provenance, default_value = "hand_authored")]
    provenance: DeclaredProvenance,
    /// Review status for a score that records none.
    #[arg(long, value_parser = parse_review_status)]
    review_status: Option<ReviewStatus>,
    /// Part id, when the cello part cannot be identified.
    #[arg(long)]
    part: Option<String>,
    /// Also print the written notation, as `{"score": ..., "notation": ...}`.
    #[arg(long)]
    notation: bool,
    /// Indent the JSON.
    #[arg(long)]
    pretty: bool,
}

/// Arguments of `run`.
#[derive(Args)]
struct RunArgs {
    /// MusicXML (`.musicxml`, `.xml`) or compressed (`.mxl`) score.
    #[arg(long, value_name = "PATH")]
    score: PathBuf,
    /// Provenance for a score that names no OMR tool.
    #[arg(long, value_parser = parse_provenance, default_value = "hand_authored")]
    provenance: DeclaredProvenance,
    /// Review status for a score that records none.
    #[arg(long, value_parser = parse_review_status)]
    review_status: Option<ReviewStatus>,
    /// Part id, when the cello part cannot be identified.
    #[arg(long)]
    part: Option<String>,
    /// A finished recording (audio or video) of the score; repeat for more takes.
    #[arg(long = "take", value_name = "PATH", required = true)]
    takes: Vec<PathBuf>,
    /// Label of a take; the n-th `--label` belongs to the n-th `--take`.
    #[arg(long = "label", value_name = "TEXT")]
    labels: Vec<String>,
    /// Ear training: withhold a take's report until the take is rated (`--rating`).
    #[arg(long)]
    ear_training: bool,
    /// Rating of a take (poor, average or above_average); the n-th `--rating` belongs to the
    /// n-th `--take`. With `--ear-training`, a take without one gets no report.
    #[arg(long = "rating", value_name = "RATING", value_parser = parse_rating)]
    ratings: Vec<Rating>,
    /// Do not build the aggregate report.
    #[arg(long)]
    no_aggregate: bool,
    /// Indent the JSON.
    #[arg(long)]
    pretty: bool,
}

/// Arguments of `info`.
#[derive(Args)]
struct InfoArgs {
    /// Indent the JSON.
    #[arg(long)]
    pretty: bool,
}

/// Parse a `--provenance` value, reporting the engine's message on failure.
fn parse_provenance(s: &str) -> Result<DeclaredProvenance, String> {
    s.parse::<DeclaredProvenance>().map_err(|e| e.message)
}

/// Parse a `--review-status` value, reporting the engine's message on failure.
fn parse_review_status(s: &str) -> Result<ReviewStatus, String> {
    s.parse::<ReviewStatus>().map_err(|e| e.message)
}

/// Parse a `--rating` value, reporting the engine's message on failure.
fn parse_rating(s: &str) -> Result<Rating, String> {
    s.parse::<Rating>().map_err(|e| e.message)
}

/// The engine requires absolute paths; scripts commonly pass relative ones.
fn absolute(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Print `value` as one JSON document on stdout.
fn print<T: Serialize>(value: &T, pretty: bool) {
    let text = if pretty {
        serde_json::to_string_pretty(value)
    } else {
        serde_json::to_string(value)
    };
    println!("{}", text.expect("types serialise"));
}

/// Print `error` as the output and give the exit code for a score-level failure.
fn fail(error: &Error, pretty: bool) -> ExitCode {
    print(error, pretty);
    ExitCode::from(1)
}

/// The import request shared by `score` and `run`.
fn import_request(
    path: &Path,
    provenance: DeclaredProvenance,
    review_status: Option<ReviewStatus>,
    part: Option<String>,
) -> ImportScore {
    let mut req = ImportScore::new(absolute(path));
    req.provenance = Some(provenance);
    req.review_status = review_status;
    req.part_id = part;
    req
}

/// The `verify` subcommand: print the summary and fail on measures that do not add up.
fn verify(args: VerifyArgs) -> ExitCode {
    let engine = match Engine::new(EngineConfig::default()) {
        Ok(e) => e,
        Err(e) => return fail(&e, args.pretty),
    };
    let req = import_request(
        &args.path,
        DeclaredProvenance::HandAuthored,
        None,
        args.part,
    );
    match engine.import_score(req) {
        Ok(summary) => {
            print(&summary, args.pretty);
            for warning in &summary.warnings {
                eprintln!("warning: {}", warning.message);
            }
            for issue in &summary.consistency.issues {
                eprintln!("{}", describe(issue));
            }
            if summary.consistency.consistent {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(e) => {
            eprintln!("{}", e.message);
            fail(&e, args.pretty)
        }
    }
}

/// One measure that does not add up, in words. Lengths are in quarter notes.
fn describe(issue: &ConsistencyIssue) -> String {
    let problem = match issue.kind {
        IssueKind::Overfull => "too long",
        IssueKind::Underfull => "too short",
    };
    let quarters = |r: Rational| r.0.to_string();
    format!(
        "measure {} (voice {}) is {problem}: {} quarter notes, the time signature asks for {}",
        issue.measure_number,
        issue.voice,
        quarters(issue.actual_length),
        quarters(issue.expected_length),
    )
}

/// The `score` subcommand: import only and print the score, with its notation on request.
fn score(args: ScoreArgs) -> ExitCode {
    let engine = match Engine::new(EngineConfig::default()) {
        Ok(e) => e,
        Err(e) => return fail(&e, args.pretty),
    };
    let req = import_request(&args.path, args.provenance, args.review_status, args.part);
    let imported = engine.import_score(req).and_then(|s| {
        let score = engine.score(&s.id, Include::ALL)?;
        let notation = args.notation.then(|| engine.notation(&s.id)).transpose()?;
        Ok((score, notation))
    });
    match imported {
        // Without the flag the bare `$defs/Score` is printed.
        Ok((score, None)) => {
            print(&score, args.pretty);
            ExitCode::SUCCESS
        }
        Ok((score, Some(notation))) => {
            print(&ScoreWithNotation { score, notation }, args.pretty);
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, args.pretty),
    }
}

/// `$defs/CliSystemInfo`: the engine's versions plus the decoder's, which only this layer knows.
#[derive(Serialize)]
struct CliSystemInfo {
    #[serde(flatten)]
    engine: SystemInfo,
    decoder: DecoderVersions,
}

impl CliSystemInfo {
    /// The versions of `engine` and of the FFmpeg libraries in use.
    fn of(engine: &Engine) -> CliSystemInfo {
        CliSystemInfo {
            engine: engine.info(),
            decoder: hindsight_io::decoder_versions(),
        }
    }
}

/// `$defs/RunOutput`.
#[derive(Serialize)]
struct RunOutput {
    api_version: &'static str,
    system: CliSystemInfo,
    /// Null only when the score could not be imported.
    score: Option<ScoreSummary>,
    takes: Vec<TakeRun>,
    aggregate: Option<AggregateReport>,
    error: Option<Error>,
}

/// One entry of `RunOutput.takes`.
#[derive(Serialize)]
struct TakeRun {
    take: Take,
    analysis: Option<Analysis>,
    report: Option<TakeReport>,
    error: Option<Error>,
}

/// How often the analysis is polled.
const POLL: Duration = Duration::from_millis(20);

/// A progress line: stage and fraction only (never anything about the performance).
fn progress_line(n: usize, p: &Progress) -> String {
    let stage = serde_json::to_value(p.stage)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    format!("take {n} {stage} {:.2}", p.fraction)
}

/// Wait for the analysis, writing a progress line to stderr whenever stage or fraction change.
/// Only called once the take's media is complete, so no progress line reveals anything early.
fn wait_for(engine: &Engine, n: usize, analysis: Analysis) -> Result<Analysis, Error> {
    let mut shown = String::new();
    let mut current = analysis;
    loop {
        let line = progress_line(n, &current.progress);
        if line != shown {
            eprintln!("{line}");
            shown = line;
        }
        if matches!(
            current.state,
            AnalysisState::Succeeded | AnalysisState::Failed
        ) {
            return Ok(current);
        }
        std::thread::sleep(POLL);
        current = engine.analysis(&current.id)?;
    }
}

/// Create, attach, analyse and report one take. The take that results is always returned; the
/// failure, if any, is in its `error`.
fn run_take(
    engine: &Engine,
    score: &ScoreSummary,
    n: usize,
    path: &Path,
    label: Option<String>,
    rating: Option<Rating>,
) -> Result<TakeRun, Error> {
    let created = engine.create_take(&score.id, label)?;
    let mut run = TakeRun {
        take: created.clone(),
        analysis: None,
        report: None,
        error: None,
    };
    let outcome = (|| -> Result<(), Error> {
        engine.attach_source(&created.id, Arc::new(FileSource::new(absolute(path))))?;
        let queued = engine.start_analysis(&created.id)?;
        let done = wait_for(engine, n, queued)?;
        let failed = (done.state == AnalysisState::Failed).then(|| {
            let msg = done
                .error
                .as_ref()
                .map_or("the analysis failed".to_string(), |e| e.message.clone());
            Error::new(ErrorKind::Internal, msg)
        });
        run.analysis = Some(done);
        if let Some(e) = failed {
            return Err(e);
        }
        if let Some(r) = rating {
            engine.set_rating(&created.id, r.as_str())?;
        }
        run.report = Some(engine.take_report(&created.id)?);
        Ok(())
    })();
    if let Err(e) = outcome {
        run.error = Some(e);
    }
    // Show the take as it is now: complete and analysed, or still receiving with its last error.
    run.take = engine.take(&created.id).unwrap_or(created);
    Ok(run)
}

/// The `run` subcommand: one whole workflow, printed as one document.
fn run(args: RunArgs) -> ExitCode {
    if args.labels.len() > args.takes.len() {
        Cli::command()
            .error(
                clap::error::ErrorKind::ValueValidation,
                "more --label values than --take values",
            )
            .exit();
    }
    if args.ratings.len() > args.takes.len() {
        Cli::command()
            .error(
                clap::error::ErrorKind::ValueValidation,
                "more --rating values than --take values",
            )
            .exit();
    }
    let config = EngineConfig {
        ear_training_enabled: args.ear_training,
        ..EngineConfig::default()
    };
    let engine = match Engine::new(config) {
        Ok(e) => e,
        Err(e) => return fail(&e, args.pretty),
    };
    let mut out = RunOutput {
        api_version: API_VERSION,
        system: CliSystemInfo::of(&engine),
        score: None,
        takes: Vec::new(),
        aggregate: None,
        error: None,
    };
    let req = import_request(
        &args.score,
        args.provenance,
        args.review_status,
        args.part.clone(),
    );
    let score = match engine.import_score(req) {
        Ok(s) => s,
        Err(e) => {
            out.error = Some(e);
            print(&out, args.pretty);
            return ExitCode::from(1);
        }
    };
    out.score = Some(score.clone());
    if !score.consistency.consistent {
        // Every take would be refused, so none is created.
        out.error = Some(Error::with_detail(
            ErrorKind::ScoreInconsistent,
            format!(
                "score {} ({:?}) failed the time-signature check and cannot be analysed against",
                score.id, score.title
            ),
            serde_json::json!({ "score_id": score.id.to_string() }),
        ));
        print(&out, args.pretty);
        return ExitCode::from(1);
    }

    let mut labels = args.labels.into_iter();
    let mut ratings = args.ratings.into_iter();
    for (i, path) in args.takes.iter().enumerate() {
        match run_take(&engine, &score, i + 1, path, labels.next(), ratings.next()) {
            Ok(t) => out.takes.push(t),
            Err(e) => {
                out.error = Some(e);
                break;
            }
        }
    }
    if out.error.is_none() && !args.no_aggregate {
        match engine.aggregate_report(&score.id) {
            Ok(a) => out.aggregate = Some(a),
            Err(e) => out.error = Some(e),
        }
    }
    // Re-read the score summary, which counts the takes.
    out.score = engine
        .scores()
        .ok()
        .and_then(|all| all.into_iter().find(|s| s.id == score.id))
        .or(out.score);
    print(&out, args.pretty);
    ExitCode::from(u8::from(out.error.is_some()))
}

/// The `info` subcommand: print the versions.
fn info(args: InfoArgs) -> ExitCode {
    match Engine::new(EngineConfig::default()) {
        Ok(engine) => {
            print(&CliSystemInfo::of(&engine), args.pretty);
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, args.pretty),
    }
}

/// Parse the command line and run the chosen subcommand.
fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Run(a) => run(a),
        Command::Verify(a) => verify(a),
        Command::Score(a) => score(a),
        Command::Info(a) => info(a),
    }
}

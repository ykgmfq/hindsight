//! `hindsight`: a thin command-line layer over `hindsight-core` for scripts (FR-002, SC-001).
//!
//! State lives only in memory, so each invocation creates an engine, runs one workflow, prints
//! one JSON document to stdout and exits. Exit codes: 0 the workflow ran, 1 a score-level
//! failure (the output carries `error`), 2 a usage error (clap).

use clap::{Args, Parser, Subcommand};
use hindsight_core::{
    DeclaredProvenance, Engine, EngineConfig, Error, ImportScore, Include, ReviewStatus,
};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "hindsight",
    version,
    about = "Hindsight practice analysis engine"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Import a score and print its structure, status and consistency.
    Score(ScoreArgs),
    /// Print the engine, analysis, reference and decoder versions.
    Info(InfoArgs),
}

#[derive(Args)]
struct ScoreArgs {
    /// MusicXML (`.musicxml`, `.xml`) or compressed (`.mxl`) score.
    path: PathBuf,
    /// OMR sidecar (default: `<name>.omr.json` next to the score when it exists).
    #[arg(long)]
    sidecar: Option<PathBuf>,
    /// Ignore any `<name>.omr.json` next to the score.
    #[arg(long, conflicts_with = "sidecar")]
    no_sidecar: bool,
    /// Provenance for a score without a sidecar.
    #[arg(long, value_parser = parse_provenance, default_value = "hand_authored")]
    provenance: DeclaredProvenance,
    /// Review status for a score without a sidecar.
    #[arg(long, value_parser = parse_review_status)]
    review_status: Option<ReviewStatus>,
    /// Part id, when the cello part cannot be identified.
    #[arg(long)]
    part: Option<String>,
    /// Indent the JSON.
    #[arg(long)]
    pretty: bool,
}

#[derive(Args)]
struct InfoArgs {
    /// Indent the JSON.
    #[arg(long)]
    pretty: bool,
}

fn parse_provenance(s: &str) -> Result<DeclaredProvenance, String> {
    s.parse::<DeclaredProvenance>().map_err(|e| e.message)
}

fn parse_review_status(s: &str) -> Result<ReviewStatus, String> {
    s.parse::<ReviewStatus>().map_err(|e| e.message)
}

/// The engine requires absolute paths; scripts commonly pass relative ones.
fn absolute(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

fn print<T: Serialize>(value: &T, pretty: bool) {
    let text = if pretty {
        serde_json::to_string_pretty(value)
    } else {
        serde_json::to_string(value)
    };
    println!("{}", text.expect("types serialise"));
}

fn fail(error: &Error, pretty: bool) -> ExitCode {
    print(error, pretty);
    ExitCode::from(1)
}

fn score(args: ScoreArgs) -> ExitCode {
    let engine = match Engine::new(EngineConfig::default()) {
        Ok(e) => e,
        Err(e) => return fail(&e, args.pretty),
    };
    let mut req = ImportScore::new(absolute(&args.path));
    req.sidecar_path = args.sidecar.as_deref().map(absolute);
    req.detect_sidecar = !args.no_sidecar;
    req.provenance = Some(args.provenance);
    req.review_status = args.review_status;
    req.part_id = args.part;
    let result = engine
        .import_score(req)
        .and_then(|s| engine.score(&s.id, Include::ALL));
    match result {
        // `$defs/Score` is printed as the schema defines it.
        Ok(score) => {
            print(&score, args.pretty);
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, args.pretty),
    }
}

fn info(args: InfoArgs) -> ExitCode {
    match Engine::new(EngineConfig::default()) {
        Ok(engine) => {
            print(&engine.info(), args.pretty);
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e, args.pretty),
    }
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Score(a) => score(a),
        Command::Info(a) => info(a),
    }
}

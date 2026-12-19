//! Shared support for the integration tests: fixture paths, an engine, polling and schema validation.
//!
//! Each test file declares `mod support;`.
#![allow(dead_code)]

pub mod standin;

use hindsight_core::{
    Analysis, AnalysisId, AnalysisState, DeclaredProvenance, Engine, EngineConfig, ImportScore,
    ScoreSummary, Take, TakeId,
};
use hindsight_io::FileSource;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The directory of the media fixtures.
pub fn media_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/media")
}

/// A file under the media fixtures.
pub fn media_fixture(name: &str) -> PathBuf {
    media_dir().join(name)
}

/// A score fixture, which lives with the engine's tests.
pub fn score_fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../hindsight-core/tests/fixtures/scores")
        .join(name)
}

/// An engine with a temp work directory and default configuration.
pub fn test_engine() -> Engine {
    Engine::new(EngineConfig::default()).expect("engine")
}

/// Import a score fixture as hand-authored (no sidecar detection).
pub fn import_hand(engine: &Engine, name: &str) -> ScoreSummary {
    let mut req = ImportScore::new(score_fixture(name));
    req.detect_sidecar = false;
    req.provenance = Some(DeclaredProvenance::HandAuthored);
    engine
        .import_score(req)
        .unwrap_or_else(|e| panic!("import {name}: {e}"))
}

/// Attaching a file is the common case in these tests.
pub trait AttachFile {
    /// Attach the file at `path` to `take` through a new [`FileSource`].
    fn attach_file(&self, take: &TakeId, path: &Path) -> hindsight_core::Result<Take>;
}

impl AttachFile for Engine {
    fn attach_file(&self, take: &TakeId, path: &Path) -> hindsight_core::Result<Take> {
        self.attach_source(take, Arc::new(FileSource::new(path)))
    }
}

/// Poll until the analysis has finished, or panic after ten minutes.
pub fn wait_for_analysis(engine: &Engine, id: &AnalysisId) -> Analysis {
    wait_for_analysis_timeout(engine, id, Duration::from_secs(600))
}

/// Like [`wait_for_analysis`] with an explicit timeout.
pub fn wait_for_analysis_timeout(engine: &Engine, id: &AnalysisId, timeout: Duration) -> Analysis {
    let start = Instant::now();
    loop {
        let a = engine.analysis(id).expect("analysis exists");
        if matches!(a.state, AnalysisState::Succeeded | AnalysisState::Failed) {
            return a;
        }
        assert!(
            start.elapsed() < timeout,
            "analysis {id} did not finish: {:?}",
            a.progress
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Start an analysis of `take` and wait for it.
pub fn run_analysis(engine: &Engine, take: &TakeId) -> Analysis {
    let queued = engine.start_analysis(take).expect("start analysis");
    wait_for_analysis(engine, &queued.id)
}

/// The parsed types schema.
fn schema() -> &'static serde_json::Value {
    static SCHEMA: OnceLock<serde_json::Value> = OnceLock::new();
    SCHEMA.get_or_init(|| {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../specs/001-headless-backend/contracts/hindsight-types.schema.json");
        serde_json::from_str(&std::fs::read_to_string(path).expect("read schema"))
            .expect("schema json")
    })
}

/// Compiled validators by definition name.
fn validators() -> &'static Mutex<HashMap<String, jsonschema::Validator>> {
    static V: OnceLock<Mutex<HashMap<String, jsonschema::Validator>>> = OnceLock::new();
    V.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Validate `value` against `$defs/<def_name>` of the types schema.
pub fn assert_valid(def_name: &str, value: &serde_json::Value) {
    let mut map = validators().lock().unwrap_or_else(|p| p.into_inner());
    if !map.contains_key(def_name) {
        let root = schema();
        assert!(
            root["$defs"].get(def_name).is_some(),
            "no $defs/{def_name} in the schema"
        );
        let wrapped = serde_json::json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$defs": root["$defs"],
            "$ref": format!("#/$defs/{def_name}"),
        });
        let validator = jsonschema::options()
            .should_validate_formats(true)
            .build(&wrapped)
            .expect("compile schema");
        map.insert(def_name.to_string(), validator);
    }
    let errors: Vec<String> = map[def_name]
        .iter_errors(value)
        .map(|e| format!("{} at {}", e, e.instance_path))
        .collect();
    assert!(
        errors.is_empty(),
        "{def_name} does not match the schema:\n{}\nvalue: {}",
        errors.join("\n"),
        serde_json::to_string_pretty(value).unwrap()
    );
}

/// Serialise and validate in one step.
pub fn assert_serialises_valid<T: serde::Serialize>(def_name: &str, value: &T) {
    assert_valid(def_name, &serde_json::to_value(value).expect("serialise"));
}

/// Hex SHA-256 of a file.
pub fn sha256_file(path: &std::path::Path) -> String {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).expect("read file");
    Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A file source after `prepare`, with the directory that holds its stored copy.
pub struct PreparedFile {
    pub source: FileSource,
    pub description: hindsight_io::SourceDescription,
    pub store_path: PathBuf,
    _dir: tempfile::TempDir,
}

/// Prepare a `FileSource` for `path` with generous limits and a private store path.
pub fn prepare_file(path: &Path) -> Result<PreparedFile, hindsight_io::SourceError> {
    use hindsight_io::{AudioSource, Limits, SourceContext};
    let dir = tempfile::tempdir().expect("temp dir");
    let store_path = dir.path().join("take.media");
    let source = FileSource::new(path);
    let ctx = SourceContext {
        limits: Limits {
            max_bytes: 1 << 30,
            max_seconds: 1800,
        },
        store_path: store_path.clone(),
    };
    let description = source.prepare(&ctx)?;
    Ok(PreparedFile {
        source,
        description,
        store_path,
        _dir: dir,
    })
}

/// All samples of a new stream of `source`, after checking the seam format and every chunk.
pub fn read_all(
    source: &dyn hindsight_io::AudioSource,
) -> Result<Vec<f32>, hindsight_io::SourceError> {
    let mut stream = source.open()?;
    assert_eq!(stream.info().format, hindsight_io::SEAM);
    let mut samples = Vec::new();
    while let Some(chunk) = stream.read()? {
        hindsight_io::verify_chunk(chunk)?;
        samples.extend_from_slice(chunk);
    }
    Ok(samples)
}

/// The frequency of a mono signal at the seam rate, from rising zero crossings of `x`.
pub fn zero_crossing_hz(x: &[f32]) -> f64 {
    let crossings = x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    crossings as f64 / (x.len() as f64 / f64::from(hindsight_io::SAMPLE_RATE))
}

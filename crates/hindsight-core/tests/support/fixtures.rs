//! Fixture paths, a test engine, polling helpers and schema validation.

use hindsight_core::{Analysis, AnalysisId, AnalysisState, Engine, EngineConfig};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// `crates/hindsight-core/tests/fixtures`.
pub fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

/// A file under `tests/fixtures/scores`.
pub fn score_fixture(name: &str) -> PathBuf {
    fixtures_dir().join("scores").join(name)
}

/// A file under `tests/fixtures/media`.
pub fn media_fixture(name: &str) -> PathBuf {
    fixtures_dir().join("media").join(name)
}

/// A file under `tests/fixtures/truth`.
pub fn truth_fixture(name: &str) -> PathBuf {
    fixtures_dir().join("truth").join(name)
}

/// An engine with a temp work directory and default configuration.
pub fn test_engine() -> Engine {
    Engine::new(EngineConfig::default()).expect("engine")
}

/// Poll until the analysis has left the queue and finished, or panic after two minutes.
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

/// Validate `value` against `contracts/hindsight-types.schema.json#/$defs/<def_name>`.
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
    let validator = &map[def_name];
    let errors: Vec<String> = validator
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

/// Import a score fixture as hand-authored (no sidecar detection) and return its summary.
pub fn import_hand(engine: &Engine, name: &str) -> hindsight_core::ScoreSummary {
    let mut req = hindsight_core::ImportScore::new(score_fixture(name));
    req.detect_sidecar = false;
    req.provenance = Some(hindsight_core::DeclaredProvenance::HandAuthored);
    engine
        .import_score(req)
        .unwrap_or_else(|e| panic!("import {name}: {e}"))
}

/// Import a score fixture and return the full score.
pub fn import_full(engine: &Engine, name: &str) -> hindsight_core::Score {
    let s = import_hand(engine, name);
    engine
        .score(&s.id, hindsight_core::Include::ALL)
        .expect("score")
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

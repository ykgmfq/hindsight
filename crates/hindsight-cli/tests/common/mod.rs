//! Helpers for the CLI tests: running the binary and validating output against the schema.
#![allow(dead_code)]

use std::path::PathBuf;
use std::process::{Command, Output};

/// The `hindsight` binary under test.
pub fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_hindsight"))
}

/// The fixture directory of `hindsight-core`.
pub fn core_fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hindsight-core/tests/fixtures")
}

/// The path of a score fixture.
pub fn score_fixture(name: &str) -> PathBuf {
    core_fixtures().join("scores").join(name)
}

/// The path of a media fixture, which lives with the file source.
pub fn media_fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../hindsight-io/tests/fixtures/media")
        .join(name)
}

/// The single JSON document on stdout; panics when stdout is anything else.
pub fn stdout_json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not one JSON document ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

/// Validate `value` against `$defs/<def_name>` of the types schema.
pub fn assert_valid(def_name: &str, value: &serde_json::Value) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../specs/001-headless-backend/contracts/hindsight-types.schema.json");
    let root: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let wrapped = serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$defs": root["$defs"],
        "$ref": format!("#/$defs/{def_name}"),
    });
    let validator = jsonschema::options()
        .should_validate_formats(true)
        .build(&wrapped)
        .unwrap();
    let errors: Vec<String> = validator
        .iter_errors(value)
        .map(|e| format!("{e} at {}", e.instance_path))
        .collect();
    assert!(
        errors.is_empty(),
        "{def_name} does not match the schema:\n{}",
        errors.join("\n")
    );
}

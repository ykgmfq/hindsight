//! OMR sidecar parsing (`<name>.omr.json`, contracts/omr-sidecar.schema.json).
//!
//! The schema is checked by hand because `jsonschema` is a dev-dependency only. A unit test keeps
//! the two in step. Unknown properties are ignored.

use crate::error::{Error, ErrorKind, Result};
use crate::paths;
use crate::types::{ReviewStatus, Timestamp};
use serde_json::Value;
use std::io::Read;
use std::path::Path;

const MAX_SIDECAR_BYTES: u64 = 1024 * 1024;

/// What the engine keeps from a sidecar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sidecar {
    pub tool: String,
    pub tool_version: String,
    pub source_pdf: Option<String>,
    pub converted_at: Option<Timestamp>,
    pub review_status: Option<ReviewStatus>,
}

/// An `invalid_sidecar` error that names the sidecar.
fn bad(path: &Path, why: impl std::fmt::Display) -> Error {
    Error::with_detail(
        ErrorKind::InvalidSidecar,
        format!("{}: {why}", path.display()),
        serde_json::json!({ "path": path.display().to_string() }),
    )
}

/// Read a sidecar read-only and check it against the schema.
pub(crate) fn read(path: &Path) -> Result<Sidecar> {
    let (file, meta) = paths::open_regular_file(path)?;
    if meta.len() > MAX_SIDECAR_BYTES {
        return Err(bad(path, "the sidecar is larger than 1 MiB"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_SIDECAR_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| bad(path, format!("cannot be read ({e})")))?;
    parse(&bytes, path)
}

/// Check `bytes` against the schema and read them; `path` names the sidecar in errors.
pub(crate) fn parse(bytes: &[u8], path: &Path) -> Result<Sidecar> {
    let value: Value =
        serde_json::from_slice(bytes).map_err(|e| bad(path, format!("is not valid JSON ({e})")))?;
    let obj = value
        .as_object()
        .ok_or_else(|| bad(path, "the top level must be a JSON object"))?;

    match obj.get("format_version") {
        None => return Err(bad(path, "required property `format_version` is missing")),
        Some(v) if v.as_i64() == Some(1) => {}
        Some(v) => {
            return Err(bad(
                path,
                format!("property `format_version` must be 1, found {v}"),
            ));
        }
    }
    let required_string = |name: &str| -> Result<String> {
        match obj.get(name) {
            None => Err(bad(path, format!("required property `{name}` is missing"))),
            Some(Value::String(s)) if !s.is_empty() => Ok(s.clone()),
            Some(_) => Err(bad(
                path,
                format!("property `{name}` must be a non-empty string"),
            )),
        }
    };
    let tool = required_string("tool")?;
    let tool_version = required_string("tool_version")?;

    let optional_string = |name: &str| -> Result<Option<String>> {
        match obj.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(bad(
                path,
                format!("property `{name}` must be a string or null"),
            )),
        }
    };
    let source_pdf = optional_string("source_pdf")?;
    let _notes = optional_string("notes")?;
    let converted_at = match optional_string("converted_at")? {
        None => None,
        Some(s) => Some(s.parse::<Timestamp>().map_err(|_| {
            bad(
                path,
                format!("property `converted_at` must be an RFC 3339 date-time, found {s:?}"),
            )
        })?),
    };
    let review_status = match obj.get("review_status") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.parse::<ReviewStatus>().map_err(|_| {
            bad(
                path,
                format!(
                    "property `review_status` must be unreviewed, checked, corrected or null, found {s:?}"
                ),
            )
        })?),
        Some(_) => return Err(bad(path, "property `review_status` must be a string or null")),
    };
    Ok(Sidecar {
        tool,
        tool_version,
        source_pdf,
        converted_at,
        review_status,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// The path of a score fixture.
    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/scores")
            .join(name)
    }

    /// A validator for the committed sidecar schema.
    fn schema_validator() -> jsonschema::Validator {
        let schema: Value = serde_json::from_str(include_str!(
            "../../../../specs/001-headless-backend/contracts/omr-sidecar.schema.json"
        ))
        .unwrap();
        jsonschema::options()
            .should_validate_formats(true)
            .build(&schema)
            .unwrap()
    }

    #[test]
    fn fixtures_agree_with_the_json_schema() {
        let v = schema_validator();
        for (name, ok) in [("omr_piece.omr.json", true), ("omr_bad.omr.json", false)] {
            let bytes = std::fs::read(fixture(name)).unwrap();
            let json: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(v.is_valid(&json), ok, "{name} under jsonschema");
            assert_eq!(
                parse(&bytes, Path::new(name)).is_ok(),
                ok,
                "{name} under the hand check"
            );
        }
    }

    #[test]
    fn hand_check_agrees_with_the_schema_on_edge_cases() {
        let v = schema_validator();
        let cases = [
            (
                r#"{"format_version":1,"tool":"A","tool_version":"1"}"#,
                true,
            ),
            (
                r#"{"format_version":2,"tool":"A","tool_version":"1"}"#,
                false,
            ),
            (
                r#"{"format_version":1,"tool":"","tool_version":"1"}"#,
                false,
            ),
            (
                r#"{"format_version":1,"tool":"A","tool_version":"1","review_status":null}"#,
                true,
            ),
            (
                r#"{"format_version":1,"tool":"A","tool_version":"1","review_status":"great"}"#,
                false,
            ),
            (
                r#"{"format_version":1,"tool":"A","tool_version":"1","converted_at":"yesterday"}"#,
                false,
            ),
            (
                r#"{"format_version":1,"tool":"A","tool_version":"1","converted_at":"2026-01-02T03:04:05Z"}"#,
                true,
            ),
            (
                r#"{"format_version":1,"tool":"A","tool_version":"1","source_pdf":3}"#,
                false,
            ),
            (
                r#"{"format_version":1,"tool":"A","tool_version":"1","extra":{"x":1}}"#,
                true,
            ),
            (r#"[1]"#, false),
        ];
        for (text, ok) in cases {
            let json: Value = serde_json::from_str(text).unwrap();
            assert_eq!(v.is_valid(&json), ok, "{text} under jsonschema");
            assert_eq!(
                parse(text.as_bytes(), Path::new("x.omr.json")).is_ok(),
                ok,
                "{text} under the hand check"
            );
        }
    }

    #[test]
    fn the_error_names_the_property() {
        let e = read(&fixture("omr_bad.omr.json")).unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidSidecar);
        assert!(e.message.contains("tool_version"), "{e}");
    }
}

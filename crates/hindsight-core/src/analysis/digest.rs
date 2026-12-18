//! The result digest (ADR 0007): the SHA-256 of the canonical JSON of the outcome and the
//! result, so that two runs with identical inputs can be compared by one string (SC-006).
//!
//! Canonical means: object keys sorted, no insignificant whitespace, and the floats exactly as
//! the types serialise them, already rounded. The same rules apply on every platform because the
//! rounding happens in the types.

use crate::types::{AnalysisResult, Outcome};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Write `value` as canonical JSON: sorted keys, compact.
pub(crate) fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write(value, &mut out);
    out
}

/// Append the canonical form of `value` to `out`.
fn write(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(k.clone()).to_string());
                out.push(':');
                write(&map[k], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(v, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// Hex SHA-256 of a string.
fn sha256_hex(s: &str) -> String {
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The digest of an analysis: the canonical JSON of `{"outcome": ..., "result": ...}`
/// (`Analysis.result_digest`).
pub(crate) fn result_digest(outcome: Outcome, result: Option<&AnalysisResult>) -> String {
    let value = serde_json::json!({
        "outcome": outcome,
        "result": result,
    });
    sha256_hex(&canonical_json(&value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{AlignmentInfo, ExcludedCounts, Match, MatchStatus, Tempo};

    /// A minimal result with the given tuning offset.
    fn result(tuning: f64) -> AnalysisResult {
        AnalysisResult {
            duration_seconds: 3.0,
            tuning_offset_cents: tuning,
            alignment: AlignmentInfo {
                confidence: 1.0,
                threshold: 0.6,
                jumps: vec![],
            },
            tempo: Tempo {
                overall_qpm: Some(90.0),
                section_passes: vec![],
            },
            matches: vec![],
            extra_notes: vec![],
            missed_event_indices: vec![],
            excluded_counts: ExcludedCounts::default(),
        }
    }

    #[test]
    fn key_order_does_not_change_the_canonical_form_or_the_digest() {
        let a: Value =
            serde_json::from_str(r#"{"b":1,"a":{"y":[1,2,{"q":null,"p":true}],"x":"s"}}"#).unwrap();
        let b: Value =
            serde_json::from_str(r#"{"a":{"x":"s","y":[1,2,{"p":true,"q":null}]},"b":1}"#).unwrap();
        assert_eq!(canonical_json(&a), canonical_json(&b));
        assert_eq!(
            canonical_json(&a),
            r#"{"a":{"x":"s","y":[1,2,{"p":true,"q":null}]},"b":1}"#
        );
        assert_eq!(
            sha256_hex(&canonical_json(&a)),
            sha256_hex(&canonical_json(&b))
        );

        // Even a map built in a different insertion order is written sorted.
        let mut m1 = serde_json::Map::new();
        m1.insert("z".into(), Value::from(1));
        m1.insert("a".into(), Value::from(2));
        let mut m2 = serde_json::Map::new();
        m2.insert("a".into(), Value::from(2));
        m2.insert("z".into(), Value::from(1));
        assert_eq!(
            canonical_json(&Value::Object(m1)),
            canonical_json(&Value::Object(m2))
        );
    }

    #[test]
    fn the_digest_is_a_stable_hex_sha256_of_outcome_and_result() {
        let r = result(-35.0);
        let d = result_digest(Outcome::Analysed, Some(&r));
        assert_eq!(d.len(), 64);
        assert!(
            d.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
        assert_eq!(d, result_digest(Outcome::Analysed, Some(&r.clone())));
        // Pinned: this is the contract for identical results.
        let json = canonical_json(&serde_json::json!({"outcome": Outcome::Analysed, "result": &r}));
        assert!(
            json.starts_with(r#"{"outcome":"analysed","result":{"alignment":"#),
            "{json}"
        );
        assert_eq!(d, sha256_hex(&json));
    }

    #[test]
    fn any_change_of_content_or_outcome_changes_the_digest() {
        let base = result_digest(Outcome::Analysed, Some(&result(-35.0)));
        assert_ne!(base, result_digest(Outcome::Analysed, Some(&result(-34.0))));
        assert_ne!(
            base,
            result_digest(Outcome::LowConfidence, Some(&result(-35.0)))
        );
        assert_ne!(base, result_digest(Outcome::NotAnalysable, None));
        // Changes below the serialised rounding (0.01 cent) do not matter.
        assert_eq!(
            base,
            result_digest(Outcome::Analysed, Some(&result(-35.0 + 0.001)))
        );
    }

    #[test]
    fn the_beats_figure_is_part_of_the_digest() {
        let with_beats = |beats: Option<f64>| {
            let mut r = result(-35.0);
            r.matches.push(Match {
                event_index: 0,
                note_id: "n0".into(),
                onset_seconds: 1.0,
                offset_seconds: 1.4,
                measured_cents: 6000.0,
                reference_cents: 6000.0,
                deviation_cents: Some(0.0),
                onset_deviation_ms: Some(-12.0),
                onset_deviation_beats: beats,
                status: MatchStatus::Correct,
                after_shift: false,
            });
            result_digest(Outcome::Analysed, Some(&r))
        };
        let base = with_beats(Some(-0.02));
        assert_eq!(base, with_beats(Some(-0.02)), "same result, same digest");
        assert_ne!(base, with_beats(Some(-0.021)));
        assert_ne!(base, with_beats(None));
        // Below the serialised rounding (0.001 beat) nothing changes.
        assert_eq!(base, with_beats(Some(-0.02 + 0.0001)));
    }
}

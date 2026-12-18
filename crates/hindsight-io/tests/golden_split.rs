//! A file take gives the outcome that the engine produced before decoding moved out of it.
//!
//! The golden file was recorded on the code before that split by `tools/record_split_baseline.py`,
//! which runs the CLI on every media fixture twice.
//! This test does the same through the library with a `FileSource`
//! and compares the normalised outcome.
//! The normalisation (what is dropped, how paths and ids are scrubbed) mirrors that script,
//! so change both together.
mod support;

use hindsight_core::{AnalysisState, Engine, EngineConfig, Error, ErrorKind, ImportScore};
use serde_json::{Map, Value, json};
use std::path::Path;
use support::*;

/// Replace what differs between machines and runs: the fixture directory, the work directory and ids.
struct Scrub<'a> {
    media_dir: &'a str,
    work_prefix: &'a str,
}

impl Scrub<'_> {
    /// `text` with the fixture directory, the work directory and ids replaced by placeholders.
    fn text(&self, text: &str) -> String {
        let text = text.replace(self.media_dir, "<media>");
        scrub_ids(&scrub_work_dir(&text, self.work_prefix))
    }

    /// Drop ids and timestamps; scrub the strings that remain.
    fn json(&self, value: &Value) -> Value {
        match value {
            Value::Object(map) => Value::Object(
                map.iter()
                    .filter(|(k, _)| {
                        !(*k == "id"
                            || k.ends_with("_id")
                            || k.ends_with("_ids")
                            || k.ends_with("_at"))
                    })
                    .map(|(k, v)| (k.clone(), self.json(v)))
                    .collect(),
            ),
            Value::Array(items) => Value::Array(items.iter().map(|v| self.json(v)).collect()),
            Value::String(s) => Value::String(self.text(s)),
            other => other.clone(),
        }
    }

    /// The reason, message and detail of a serialised error, scrubbed.
    fn error(&self, error: &Value) -> Value {
        if error.is_null() {
            return Value::Null;
        }
        let get = |k: &str| error.get(k).cloned().unwrap_or(Value::Null);
        json!({
            "reason": get("reason"),
            "message": self.text(get("message").as_str().unwrap_or_default()),
            "detail": self.json(&get("detail")),
        })
    }
}

/// `<prefix><letters and digits>` becomes `<work>`.
fn scrub_work_dir(text: &str, prefix: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(prefix) {
        out.push_str(&rest[..at]);
        out.push_str("<work>");
        let after = &rest[at + prefix.len()..];
        let end = after
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(after.len());
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// `scr_`, `tak_`, `ana_` or `rep_` followed by 32 lowercase hex digits becomes `<id>`.
fn scrub_ids(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        let id_len = ["scr_", "tak_", "ana_", "rep_"]
            .iter()
            .find(|p| rest.starts_with(*p))
            .map(|p| &rest[p.len()..])
            .filter(|tail| {
                tail.len() >= 32
                    && tail[..32]
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            })
            .map(|_| 4 + 32);
        let boundary_before = out
            .chars()
            .last()
            .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'));
        match id_len {
            Some(n) if boundary_before => {
                out.push_str("<id>");
                rest = &rest[n..];
            }
            _ => {
                let c = rest.chars().next().unwrap();
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    out
}

/// What `hindsight run` does for one `--take`, normalised like the golden.
fn run_take(
    engine: &Engine,
    score: &hindsight_core::ScoreSummary,
    path: &Path,
    s: &Scrub,
) -> Value {
    let created = engine.create_take(&score.id, None).unwrap();
    let mut analysis = None;
    let mut report = None;
    let outcome = (|| -> Result<(), Error> {
        engine.attach_file(&created.id, path)?;
        let queued = engine.start_analysis(&created.id)?;
        let done = wait_for_analysis(engine, &queued.id);
        let failed = (done.state == AnalysisState::Failed).then(|| {
            let msg = done
                .error
                .as_ref()
                .map_or("the analysis failed".to_string(), |e| e.message.clone());
            Error::new(ErrorKind::Internal, msg)
        });
        analysis = Some(done);
        if let Some(e) = failed {
            return Err(e);
        }
        report = Some(engine.take_report(&created.id)?);
        Ok(())
    })();
    let take = serde_json::to_value(engine.take(&created.id).unwrap()).unwrap();
    let media = take.get("media").filter(|m| !m.is_null()).map(|m| {
        let mut m = m.as_object().unwrap().clone();
        m.remove("stored_path");
        s.json(&Value::Object(m))
    });
    let analysis = analysis.map(|a| {
        let a = serde_json::to_value(a).unwrap();
        let get = |k: &str| a.get(k).cloned().unwrap_or(Value::Null);
        json!({
            "state": get("state"),
            "outcome": get("outcome"),
            "outcome_reason": s.json(&get("outcome_reason")),
            "error": s.error(&get("error")),
            "result_digest": get("result_digest"),
            "versions": get("versions"),
        })
    });
    json!({
        "state": take["state"],
        "media": media,
        "last_media_error": s.json(&take["last_media_error"]),
        "take_error": outcome.err().map_or(Value::Null, |e| s.error(&serde_json::to_value(e).unwrap())),
        "analysis": analysis,
        "report": report.map_or(Value::Null, |r| s.json(&serde_json::to_value(r).unwrap())),
    })
}

/// The result digest of a recorded or fresh outcome.
fn digest(entry: &Value) -> &Value {
    &entry["analysis"]["result_digest"]
}

/// The decoder version that produced an outcome, if audio was decoded.
fn decoder(entry: &Value) -> &Value {
    &entry["analysis"]["versions"]["decoder"]
}

/// An outcome without what depends on the decoder build: the digest, the version, the report and
/// the duration.
///
/// Another build of the decoder may round samples differently, so numbers derived from them
/// are comparable only against a golden recorded with the same decoder version (SC-008).
/// The duration of an MP3 depends on the build too: whether it counts the encoder padding.
fn without_decoder_numerics(entry: &Value) -> Value {
    let mut entry = entry.clone();
    entry["report"] = Value::Null;
    if let Some(media) = entry["media"].as_object_mut() {
        media.remove("duration_seconds");
    }
    if let Some(analysis) = entry["analysis"].as_object_mut() {
        analysis.remove("result_digest");
        if let Some(versions) = analysis["versions"].as_object_mut() {
            versions.remove("decoder");
        }
    }
    entry
}

#[test]
fn every_media_fixture_gives_the_pre_split_outcome() {
    let golden_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/golden/pre_split.json");
    let golden: Map<String, Value> =
        serde_json::from_str(&std::fs::read_to_string(golden_path).unwrap()).unwrap();

    let mut names: Vec<String> = std::fs::read_dir(media_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n != "README.md" && n != "make_fixtures.sh")
        .collect();
    names.sort();
    assert_eq!(
        names,
        golden.keys().cloned().collect::<Vec<_>>(),
        "the golden and the fixture directory disagree: re-record the golden on unchanged code, never edit it"
    );

    let parent = tempfile::tempdir().unwrap();
    let work_prefix = format!("{}/hindsight-", parent.path().display());
    let media_dir = media_dir().display().to_string();
    let scrub = Scrub {
        media_dir: &media_dir,
        work_prefix: &work_prefix,
    };
    let engine = Engine::new(EngineConfig {
        work_dir: Some(parent.path().to_path_buf()),
        ..EngineConfig::default()
    })
    .unwrap();
    let mut request = ImportScore::new(score_fixture("scale_g_major.musicxml"));
    request.provenance = Some(hindsight_core::DeclaredProvenance::HandAuthored);
    let score = engine.import_score(request).unwrap();

    for name in &names {
        let expected = &golden[name];
        let path = media_fixture(name);
        let first = run_take(&engine, &score, &path, &scrub);
        let repeat = run_take(&engine, &score, &path, &scrub);
        if decoder(&first) == decoder(&expected["first"]) {
            assert_eq!(first, expected["first"], "{name}: first take differs");
            assert_eq!(repeat, expected["repeat"], "{name}: repeated take differs");
        } else {
            eprintln!(
                "{name}: decoder {} differs from the golden's {}; comparing without decoder numerics",
                decoder(&first),
                decoder(&expected["first"])
            );
            assert_eq!(
                without_decoder_numerics(&first),
                without_decoder_numerics(&expected["first"]),
                "{name}: first take differs"
            );
            assert_eq!(
                without_decoder_numerics(&repeat),
                without_decoder_numerics(&expected["repeat"]),
                "{name}: repeated take differs"
            );
        }
        assert_eq!(
            digest(&first) == digest(&repeat),
            expected["repeat_same_digest"].as_bool().unwrap(),
            "{name}: repeat digest"
        );
    }
}

#[test]
fn the_scrubbing_leaves_other_text_alone() {
    let id = format!("tak_{}", "0123456789abcdef".repeat(2));
    assert_eq!(
        scrub_ids(&format!("take {id} and {id}.")),
        "take <id> and <id>."
    );
    assert_eq!(scrub_ids("tak_short, scr_xyz"), "tak_short, scr_xyz");
    assert_eq!(scrub_ids(&format!("my{id}")), format!("my{id}"));
    assert_eq!(
        scrub_work_dir("/t/hindsight-Ab12/x", "/t/hindsight-"),
        "<work>/x"
    );
}

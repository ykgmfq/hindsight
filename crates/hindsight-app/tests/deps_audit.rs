//! The app never captures audio or video and never opens a network connection, and it shows
//! figures from reports only.
//!
//! The app reaches PipeWire only through `hindsight-io` and never calls capture, so the source test
//! forbids the capture API instead of the crate.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const FORBIDDEN_CRATES: [&str; 9] = [
    "cpal",
    "gstreamer",
    "alsa",
    "pulse",
    "v4l",
    "reqwest",
    "hyper",
    "tokio",
    "ureq",
];

/// Crate names in `cargo tree` output, `name vX.Y.Z (...)` after the tree drawing.
fn tree_crates(tree: &str) -> Vec<String> {
    tree.lines()
        .filter_map(|line| {
            let start = line.find(|c: char| c.is_ascii_alphanumeric() || c == '_')?;
            let (name, rest) = line[start..].split_once(' ')?;
            rest.starts_with('v').then(|| name.to_string())
        })
        .collect()
}

/// Whether a crate name starts with a forbidden prefix, which also catches `-sys` and `-app` forms.
fn is_forbidden(name: &str) -> bool {
    FORBIDDEN_CRATES.iter().any(|f| name.starts_with(f))
}

/// Collects every `.rs` file below `dir`.
fn source_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            source_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Every source file of the app with its text.
fn app_sources() -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    source_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    assert!(!files.is_empty(), "no sources found under src/");
    files
        .into_iter()
        .map(|p| {
            let text = fs::read_to_string(&p).unwrap();
            (p, text)
        })
        .collect()
}

/// The source files whose text contains `needle`.
fn mentions(needle: &str) -> Vec<String> {
    app_sources()
        .into_iter()
        .filter(|(_, text)| text.contains(needle))
        .map(|(p, _)| p.display().to_string())
        .collect()
}

#[test]
fn dependency_tree_has_no_capture_or_network_crate() {
    let out = Command::new(env!("CARGO"))
        .args([
            "tree",
            "-p",
            "hindsight-app",
            "--prefix",
            "none",
            "--edges",
            "all",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo tree runs");
    assert!(
        out.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let tree = String::from_utf8(out.stdout).unwrap();
    let crates = tree_crates(&tree);
    assert!(
        crates.iter().any(|c| c == "hindsight-core"),
        "the tree was not read: {tree}"
    );
    let found: Vec<_> = crates.iter().filter(|c| is_forbidden(c)).collect();
    assert!(found.is_empty(), "forbidden crates in the tree: {found:?}");
}

#[test]
fn crate_name_matching_is_exact_enough() {
    assert!(is_forbidden("gstreamer-app"));
    assert!(is_forbidden("alsa-sys"));
    assert!(is_forbidden("tokio"));
    assert!(!is_forbidden("serde"));
    assert!(!is_forbidden("hindsight-io"));
    let sample = "hindsight-app v0.1.0 (/w)\n  hindsight-core v0.1.0 (/w)\n    └── cpal v0.15.3\n";
    assert_eq!(
        tree_crates(sample),
        ["hindsight-app", "hindsight-core", "cpal"]
    );
}

/// The playback and capture APIs the app's sources may not name. `Recording`, `RecordingState` and
/// `StopReason` are the IO module's facade and are allowed.
const FORBIDDEN_APIS: [&str; 8] = [
    "GtkMediaStream",
    "MediaStream",
    "GtkVideo",
    "gtk::Video",
    "CaptureSource",
    "CaptureBackend",
    "CaptureSession",
    "capture::",
];

/// The forbidden names `text` contains.
fn forbidden_apis_in(text: &str) -> Vec<&'static str> {
    FORBIDDEN_APIS
        .into_iter()
        .filter(|needle| text.contains(needle))
        .collect()
}

#[test]
fn sources_use_no_media_playback_or_capture_api() {
    for needle in FORBIDDEN_APIS {
        let hits = mentions(needle);
        assert!(hits.is_empty(), "`{needle}` appears in {hits:?}");
    }
}

#[test]
fn the_recording_facade_is_allowed_and_the_capture_api_is_not() {
    let allowed = "use hindsight_io::{Recording, RecordingState, StopReason};\n\
                   match rec.state() { RecordingState::Stopped(StopReason::LimitReached) => {} _ => {} }";
    assert!(forbidden_apis_in(allowed).is_empty());
    for name in [
        "CaptureSource",
        "CaptureBackend",
        "CaptureSession",
        "hindsight_io::capture::native()",
    ] {
        assert_eq!(
            forbidden_apis_in(&format!("let x: {name};")).len(),
            1,
            "{name}"
        );
    }
}

/// Reads of an `Analysis` result: the `.result` field, a `result:` field pattern, or the type.
fn reads_result(line: &str) -> bool {
    let code = line.split("//").next().unwrap_or("");
    let is_let = code.trim_start().starts_with("let ");
    let bytes = code.as_bytes();
    code.match_indices("result").any(|(i, w)| {
        let before = i.checked_sub(1).map(|j| bytes[j]);
        let after = bytes.get(i + w.len()).copied();
        let ident = |b: Option<u8>| b.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_');
        let (left, right) = (ident(before), ident(after));
        let colon = after == Some(b':') && bytes.get(i + w.len() + 1) != Some(&b':');
        !left && !right && (before == Some(b'.') || (colon && !is_let))
    }) || code.contains("AnalysisResult")
}

#[test]
fn result_detection_is_precise() {
    assert!(reads_result("let x = analysis.result;"));
    assert!(reads_result("Analysis { result: Some(r), .. } => r"));
    assert!(reads_result("fn f(r: &AnalysisResult) {}"));
    assert!(!reads_result("let d = record.result_digest;"));
    assert!(!reads_result("let result = compare(a, b);"));
    assert!(!reads_result("// the analysis.result is never read"));
}

#[test]
fn sources_never_read_the_analysis_result() {
    let hits: Vec<_> = app_sources()
        .into_iter()
        .filter(|(_, text)| text.lines().any(reads_result))
        .map(|(p, _)| p.display().to_string())
        .collect();
    assert!(hits.is_empty(), "the Analysis result is read in {hits:?}");
}

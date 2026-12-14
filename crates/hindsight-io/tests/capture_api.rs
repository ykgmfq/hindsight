//! The public surface of `CaptureSource` stays silent while a capture runs.
//!
//! The check reads the sources, because Rust cannot list the methods of a type.
//! A new public method fails the test until its author adds it here,
//! which is where the silence rule gets reviewed.

use hindsight_io::{AudioSource, CaptureBackend, CaptureSource, CaptureState, SourceError};
use std::path::PathBuf;

/// The only public methods, with the exact signatures that are pinned below.
const METHODS: &[&str] = &["begin", "end", "native", "new", "state"];

/// The only traits `CaptureSource` implements. `Debug` is required by `AudioSource`.
const TRAITS: &[&str] = &["AudioSource", "Debug"];

/// Every non-test source file of the capture module.
fn capture_sources() -> Vec<(PathBuf, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/capture");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("src/capture exists")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .collect();
    files.sort();
    assert!(!files.is_empty());
    files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).expect("read source");
            (p, text)
        })
        .collect()
}

/// The names after `pub fn` in the inherent `impl CaptureSource` blocks.
fn public_methods(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.starts_with("impl CaptureSource") {
            inside = true;
        } else if line.starts_with('}') {
            inside = false;
        } else if inside && let Some(rest) = line.trim_start().strip_prefix("pub fn ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            found.push(name);
        }
    }
    found
}

/// The trait names in `impl ... for CaptureSource`.
fn implemented_traits(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| l.starts_with("impl") && l.trim_end().ends_with("for CaptureSource {"))
        .map(|l| {
            let head = l.split(" for CaptureSource").next().unwrap();
            let name = head.trim_start_matches("impl").trim();
            name.rsplit("::")
                .next()
                .unwrap()
                .split('<')
                .next()
                .unwrap()
                .to_owned()
        })
        .collect()
}

#[test]
fn capture_source_has_exactly_the_documented_public_methods() {
    let mut methods = Vec::new();
    let mut traits = Vec::new();
    for (_, text) in capture_sources() {
        methods.extend(public_methods(&text));
        traits.extend(implemented_traits(&text));
    }
    methods.sort();
    traits.sort();
    assert_eq!(
        methods, METHODS,
        "a public method of CaptureSource must be added to this test on purpose; none may return samples, a level or a length"
    );
    assert_eq!(traits, TRAITS, "a trait may expose what a method must not");
}

#[test]
fn the_public_methods_have_the_pinned_signatures() {
    let _: fn(Box<dyn CaptureBackend>) -> CaptureSource = CaptureSource::new;
    let _: fn() -> Result<CaptureSource, SourceError> = CaptureSource::native;
    let _: fn(&CaptureSource) -> Result<(), SourceError> = CaptureSource::begin;
    let _: fn(&CaptureSource) -> Result<(), SourceError> = CaptureSource::end;
    let _: fn(&CaptureSource) -> CaptureState = CaptureSource::state;
    fn is_source<T: AudioSource>() {}
    is_source::<CaptureSource>();
}

#[test]
fn the_type_has_no_public_fields() {
    for (path, text) in capture_sources() {
        if let Some(at) = text.find("pub struct CaptureSource") {
            let body = &text[at + "pub struct CaptureSource".len()..];
            let body = &body[..body.find('}').unwrap_or(body.len())];
            assert!(
                !body.contains("pub "),
                "{} makes a field of CaptureSource public",
                path.display()
            );
        }
    }
}

#[test]
fn the_scan_reads_what_it_claims_to() {
    let sample = "impl CaptureSource {\n    pub fn one(&self) {}\n    fn two(&self) {}\n}\nimpl Other {\n    pub fn three(&self) {}\n}\nimpl AudioSource for CaptureSource {\n";
    assert_eq!(public_methods(sample), ["one"]);
    assert_eq!(implemented_traits(sample), ["AudioSource"]);
}

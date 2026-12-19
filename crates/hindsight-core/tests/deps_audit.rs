//! The engine links no multimedia or audio-device library, the one crate that decodes media and
//! captures audio links no audio-device library but PipeWire's, and only that crate depends on
//! PipeWire.
//!
//! This module is the single place that lists the denylist.
//! It reads `cargo metadata`, so it audits what Cargo resolves, not what the sources mention.

use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::process::Command;
use std::sync::OnceLock;

/// Crate name prefixes the engine must never depend on, in any kind of dependency.
const DENYLIST: &[&str] = &[
    "ffmpeg",
    "hound",
    "symphonia",
    "cpal",
    "alsa",
    "pipewire",
    "libpulse",
    "coreaudio",
    "wasapi",
];

/// Crate name prefixes of audio input and output libraries, which no crate that decodes files may
/// reach.
///
/// FFmpeg is not listed: the one crate that links it is checked for its `device` feature instead.
const AUDIO_DEVICE_CRATES: &[&str] = &[
    "cpal",
    "alsa",
    "pipewire",
    "libpulse",
    "coreaudio",
    "wasapi",
    "jack",
    "oboe",
    "portaudio",
    "rodio",
    "sdl",
];

/// The audio-device crates `hindsight-io` may reach: the PipeWire capture backend and its bindings.
const PIPEWIRE_CRATES: &[&str] = &["pipewire", "pipewire-sys", "libspa", "libspa-sys"];

/// The resolved dependency graph of the workspace, by package name.
struct Graph {
    /// Package name to the names it depends on, over normal, build and dev dependencies.
    edges: HashMap<String, BTreeSet<String>>,
    metadata: Value,
}

impl Graph {
    /// The graph, read once for all tests of this file.
    ///
    /// All platforms are included on purpose, so `coreaudio` and `wasapi` cannot hide behind a `cfg`.
    fn get() -> &'static Graph {
        static GRAPH: OnceLock<Graph> = OnceLock::new();
        GRAPH.get_or_init(Graph::load)
    }

    /// Run `cargo metadata` and build the graph from its resolved nodes.
    fn load() -> Graph {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let out = Command::new(cargo)
            .args(["metadata", "--format-version", "1"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("run cargo metadata");
        assert!(
            out.status.success(),
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let metadata: Value = serde_json::from_slice(&out.stdout).expect("metadata json");
        let names: HashMap<&str, &str> = metadata["packages"]
            .as_array()
            .expect("packages")
            .iter()
            .map(|p| (p["id"].as_str().unwrap(), p["name"].as_str().unwrap()))
            .collect();
        let mut edges: HashMap<String, BTreeSet<String>> = HashMap::new();
        for node in metadata["resolve"]["nodes"].as_array().expect("nodes") {
            let from = names[node["id"].as_str().unwrap()].to_owned();
            let entry = edges.entry(from).or_default();
            for dep in node["deps"].as_array().expect("deps") {
                entry.insert(names[dep["pkg"].as_str().unwrap()].to_owned());
            }
        }
        Graph { edges, metadata }
    }

    /// Every package reachable from `root`, `root` included, never entering `without`.
    fn closure(&self, root: &str, without: Option<&str>) -> BTreeSet<String> {
        assert!(
            self.edges.contains_key(root),
            "no package {root} in the workspace"
        );
        let mut seen = BTreeSet::new();
        let mut todo = vec![root.to_owned()];
        while let Some(name) = todo.pop() {
            if Some(name.as_str()) == without || !seen.insert(name.clone()) {
                continue;
            }
            todo.extend(self.edges[&name].iter().cloned());
        }
        seen
    }

    /// The workspace members that declare a direct dependency whose name starts with `prefix`.
    fn declaring(&self, prefix: &str) -> Vec<String> {
        let members = self.metadata["workspace_members"].as_array().unwrap();
        self.metadata["packages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| members.contains(&p["id"]))
            .filter(|p| {
                p["dependencies"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|d| d["name"].as_str().unwrap().starts_with(prefix))
            })
            .map(|p| p["name"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The declared dependency of `package` on `dep`, as `cargo metadata` lists it.
    fn declared(&self, package: &str, dep: &str) -> &Value {
        let pkg = self.metadata["packages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == package)
            .unwrap_or_else(|| panic!("no package {package}"));
        pkg["dependencies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["name"] == dep)
            .unwrap_or_else(|| panic!("{package} does not depend on {dep}"))
    }

    /// The features Cargo enables on `package` in the resolved graph.
    fn resolved_features(&self, package: &str) -> HashSet<String> {
        let id = self.metadata["packages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == package)
            .map(|p| p["id"].as_str().unwrap().to_owned())
            .unwrap_or_else(|| panic!("no package {package}"));
        self.metadata["resolve"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == id.as_str())
            .map(|n| {
                n["features"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| f.as_str().unwrap().to_owned())
                    .collect()
            })
            .unwrap()
    }
}

/// The names that start with any of `prefixes`.
fn denied<'a>(names: impl IntoIterator<Item = &'a String>, prefixes: &[&str]) -> Vec<String> {
    names
        .into_iter()
        .filter(|n| prefixes.iter().any(|p| n.starts_with(p)))
        .cloned()
        .collect()
}

#[test]
fn the_engine_depends_on_no_multimedia_or_audio_device_crate() {
    let graph = Graph::get();
    let all = graph.closure("hindsight-core", None);
    assert!(all.contains("hindsight-audio"), "the closure is not empty");
    assert!(
        all.contains("serde_json") && all.contains("rand_chacha"),
        "dev dependencies count"
    );
    let found = denied(&all, DENYLIST);
    assert!(found.is_empty(), "hindsight-core reaches {found:?}");
}

#[test]
fn the_audio_seam_crate_depends_on_no_multimedia_or_audio_device_crate() {
    let graph = Graph::get();
    let found = denied(&graph.closure("hindsight-audio", None), DENYLIST);
    assert!(found.is_empty(), "hindsight-audio reaches {found:?}");
}

#[test]
fn the_notation_crate_depends_on_no_multimedia_or_audio_device_crate() {
    let graph = Graph::get();
    let found = denied(&graph.closure("hindsight-notation", None), DENYLIST);
    assert!(found.is_empty(), "hindsight-notation reaches {found:?}");
}

#[test]
fn the_cli_reaches_ffmpeg_only_through_the_io_crate() {
    let graph = Graph::get();
    let without_io = graph.closure("hindsight-cli", Some("hindsight-io"));
    let found = denied(&without_io, &["ffmpeg"]);
    assert!(
        found.is_empty(),
        "hindsight-cli reaches {found:?} around hindsight-io"
    );
}

#[test]
fn the_io_crate_reaches_no_audio_device_crate_except_pipewire() {
    let graph = Graph::get();
    let io = graph.closure("hindsight-io", None);
    assert!(
        io.contains("hindsight-audio") && io.contains("ffmpeg-next"),
        "the closure is not empty"
    );
    assert!(
        io.contains("pipewire") || !cfg!(target_os = "linux"),
        "the PipeWire backend is part of the closure"
    );
    let found: Vec<_> = denied(&io, AUDIO_DEVICE_CRATES)
        .into_iter()
        .filter(|n| !PIPEWIRE_CRATES.contains(&n.as_str()))
        .collect();
    assert!(
        found.is_empty(),
        "hindsight-io reaches {found:?}; only PipeWire is a capture backend so far"
    );
}

#[test]
fn only_the_io_crate_depends_on_pipewire() {
    let found: Vec<_> = Graph::get()
        .declaring("pipewire")
        .into_iter()
        .filter(|p| p != "hindsight-io")
        .collect();
    assert!(
        found.is_empty(),
        "{found:?} depend on pipewire; only hindsight-io may"
    );
}

#[test]
fn the_audit_finds_pipewire_where_it_is_declared() {
    assert!(
        Graph::get()
            .declaring("pipewire")
            .contains(&"hindsight-io".to_owned()),
        "an audit that finds nothing anywhere would pass for the wrong reason"
    );
}

#[test]
fn the_audit_recognises_a_device_crate_when_one_is_present() {
    let names: Vec<String> = ["serde", "cpal", "alsa-sys"].map(String::from).into();
    assert_eq!(denied(&names, AUDIO_DEVICE_CRATES), ["cpal", "alsa-sys"]);
}

#[test]
fn the_io_crate_links_no_device_library() {
    let graph = Graph::get();
    let declared = graph.declared("hindsight-io", "ffmpeg-next");
    let features: Vec<&str> = declared["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap())
        .collect();
    assert!(
        !features.contains(&"device"),
        "declared features: {features:?}"
    );
    assert_eq!(
        declared["uses_default_features"], false,
        "default features of ffmpeg-next include `device`"
    );
    let resolved = graph.resolved_features("ffmpeg-next");
    assert!(
        !resolved.contains("device"),
        "some workspace member enables `device`: {resolved:?}"
    );
    let sys = graph.resolved_features("ffmpeg-sys-next");
    assert!(
        !sys.contains("avdevice"),
        "libavdevice is linked through ffmpeg-sys-next: {sys:?}"
    );
}

#[test]
fn the_audit_sees_ffmpeg_where_it_is_used() {
    let graph = Graph::get();
    let io = graph.closure("hindsight-io", None);
    assert!(
        !denied(&io, &["ffmpeg"]).is_empty(),
        "an audit that finds nothing anywhere would pass for the wrong reason"
    );
}

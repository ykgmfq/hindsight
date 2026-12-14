//! Determinism: equal inputs give equal layouts, mark layers and SVG bytes; the source avoids
//! platform-dependent maths and map iteration.
mod support;

use hindsight_notation::{SvgOptions, draw_marks, svg};
use std::path::{Path, PathBuf};
use support::*;

/// Every fixture, with and without marks, exported twice in one process gives identical strings.
/// Earlier runs are covered by the goldens.
#[test]
fn every_fixture_exports_identical_svg_twice_with_and_without_marks() {
    for name in all_fixtures() {
        let loaded = notation_of(&name);
        for req in standard_requests() {
            let what = describe(&name, &req);
            let a = loaded.layout(&req);
            let b = loaded.layout(&req);
            let opts = SvgOptions::default();
            assert!(
                svg(&a, None, &opts) == svg(&b, None, &opts),
                "{what}: SVG without marks"
            );

            let marks = marks_every_kind(&a, tier(3), true);
            let la = draw_marks(&a, &marks);
            let lb = draw_marks(&b, &marks);
            assert!(
                svg(&a, Some(&la), &opts) == svg(&b, Some(&lb), &opts),
                "{what}: SVG with marks"
            );
            let grey = SvgOptions {
                greyscale: true,
                show_text_frames: true,
            };
            assert!(
                svg(&a, Some(&la), &grey) == svg(&b, Some(&lb), &grey),
                "{what}: options"
            );
        }
    }
}

/// Two layouts of one request are equal, and so are two mark layers.
#[test]
fn two_layouts_and_two_mark_layers_of_the_same_input_are_equal() {
    for name in all_fixtures() {
        let loaded = notation_of(&name);
        for req in standard_requests() {
            let what = describe(&name, &req);
            let a = loaded.layout(&req);
            let b = loaded.layout(&req);
            assert!(a == b, "{what}: layouts differ");
            let marks = marks_every_kind(&a, tier(4), true);
            assert!(
                draw_marks(&a, &marks) == draw_marks(&b, &marks),
                "{what}: mark layers differ"
            );
        }
    }
}

// ---- source scan ---------------------------------------------------------------------------

/// Calls whose results may differ between platforms; `detmath.rs` implements the ones the
/// renderer needs from basic operations.
const FORBIDDEN_CALLS: [&str; 9] = [
    ".ln(",
    ".log2(",
    ".log10(",
    ".exp(",
    ".sin(",
    ".cos(",
    ".tan(",
    ".powf(",
    ".mul_add(",
];

/// Files that may use a `HashMap` or `HashSet` (for lookups only: their iteration is still
/// forbidden below). A new file using one must be added here on purpose.
const MAP_LOOKUP_ONLY: [&str; 7] = [
    "svg.rs",
    "lib.rs",
    "marks.rs",
    "layout/mod.rs",
    "layout/entries.rs",
    "layout/skyline.rs",
    "layout/systems.rs",
];

/// Methods that walk a map or set in its (random) order.
const ITERATING: [&str; 9] = [
    ".iter(",
    ".keys(",
    ".values(",
    ".into_iter(",
    ".drain(",
    ".iter_mut(",
    ".values_mut(",
    ".into_keys(",
    ".into_values(",
];

/// Collects the `.rs` files under `dir` into `out`, in name order.
fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
}

/// The code of a source file: comments (line, doc and block) removed, one entry per line.
fn code_lines(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_block = false;
    for line in src.lines() {
        let mut rest = line;
        let mut kept = String::new();
        loop {
            if in_block {
                match rest.find("*/") {
                    Some(i) => {
                        rest = &rest[i + 2..];
                        in_block = false;
                    }
                    None => break,
                }
            } else {
                let line_c = rest.find("//");
                let block_c = rest.find("/*");
                match (line_c, block_c) {
                    (Some(l), Some(b)) if b < l => {
                        kept.push_str(&rest[..b]);
                        rest = &rest[b + 2..];
                        in_block = true;
                    }
                    (Some(l), _) => {
                        kept.push_str(&rest[..l]);
                        break;
                    }
                    (None, Some(b)) => {
                        kept.push_str(&rest[..b]);
                        rest = &rest[b + 2..];
                        in_block = true;
                    }
                    (None, None) => {
                        kept.push_str(rest);
                        break;
                    }
                }
            }
        }
        out.push(kept);
    }
    out
}

/// The path relative to the source directory, with `/` separators.
fn rel(path: &Path) -> String {
    path.strip_prefix(src_dir())
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
}

/// Names declared as a `HashMap` or `HashSet` in a file's code: `name: HashMap<..>`,
/// `name: &HashSet<..>`, `let name = HashMap::new()`.
fn map_names(lines: &[String]) -> Vec<String> {
    let mut names = Vec::new();
    for line in lines {
        for ty in ["HashMap", "HashSet"] {
            let Some(at) = line.find(ty) else { continue };
            let before = line[..at].trim_end();
            let before = before
                .trim_end_matches(['&', ' ', '\''])
                .trim_end_matches("mut")
                .trim_end_matches(['&', ' ']);
            let name: String = if let Some(stripped) = before.strip_suffix(':') {
                ident_before(stripped)
            } else if let Some(stripped) = before.strip_suffix('=') {
                ident_before(stripped)
            } else {
                String::new()
            };
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

/// The identifier that ends `s` (ignoring a type annotation after `let name`).
fn ident_before(s: &str) -> String {
    let s = s.trim_end();
    let rev: String = s
        .chars()
        .rev()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    rev.chars().rev().collect()
}

/// No platform-dependent maths outside `detmath.rs`, and no iteration over a `HashMap` or
/// `HashSet` (their order is random per process).
#[test]
fn the_source_has_no_platform_dependent_maths_and_no_map_iteration() {
    let mut files = Vec::new();
    rust_files(&src_dir(), &mut files);
    assert!(files.len() >= 10, "found the source tree: {files:?}");
    let mut failures = Vec::new();

    for file in &files {
        let name = rel(file);
        let src = std::fs::read_to_string(file).unwrap();
        // glyph/table.rs is generated data: scan it like the rest, but only code (its header
        // comments name the forbidden words)
        let lines = code_lines(&src);

        if name != "detmath.rs" {
            for (i, line) in lines.iter().enumerate() {
                for f in FORBIDDEN_CALLS {
                    if line.contains(f) {
                        failures.push(format!("{name}:{}: `{f}` outside detmath.rs", i + 1));
                    }
                }
            }
        }

        let mentions = lines
            .iter()
            .any(|l| l.contains("HashMap") || l.contains("HashSet"));
        if !mentions {
            continue;
        }
        if !MAP_LOOKUP_ONLY.contains(&name.as_str()) {
            failures.push(format!(
                "{name}: uses HashMap or HashSet but is not in MAP_LOOKUP_ONLY (lookups only)"
            ));
        }
        let names = map_names(&lines);
        for (i, line) in lines.iter().enumerate() {
            let mentions_type = line.contains("HashMap") || line.contains("HashSet");
            for it in ITERATING {
                if !line.contains(it) {
                    continue;
                }
                // the iterating call is on a map or set: it names the type, or one of the
                // identifiers declared with it
                let on_map = mentions_type
                    || names.iter().any(|n| {
                        line.contains(&format!("{n}{it}"))
                            || line.contains(&format!("{n}.{}", &it[1..]))
                    });
                if on_map {
                    failures.push(format!(
                        "{name}:{}: iterates a map or set: {}",
                        i + 1,
                        line.trim()
                    ));
                }
            }
            for n in &names {
                for pat in [
                    format!("in &{n}"),
                    format!("in &mut {n}"),
                    format!("in {n} "),
                    format!("in &self.{n}"),
                    format!("in self.{n}"),
                ] {
                    if line.contains(&pat) {
                        failures.push(format!(
                            "{name}:{}: `for` over a map or set: {}",
                            i + 1,
                            line.trim()
                        ));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

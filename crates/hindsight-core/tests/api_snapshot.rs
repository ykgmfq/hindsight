//! Public-API snapshot.
//!
//! Every `Engine` method in `contracts/engine-api.md` is pinned here by coercing it to a typed
//! function pointer, so a changed signature stops this file compiling. The names, parameter types
//! and return types are also compared with the method table in the contract, in both directions,
//! and the public surface is checked for callbacks, channels and streams (the silence rule: media
//! only comes in as a finished file).

use hindsight_core::*;
use std::sync::Arc;

/// Pins `Engine::$name` to the type `$ty` and returns the name with the stringified type.
macro_rules! pin {
    ($name:ident : $ty:ty) => {{
        let _pinned: $ty = Engine::$name;
        (stringify!($name), stringify!($ty))
    }};
}

/// Every public method of `Engine` that the contract names, with its exact signature.
fn pinned() -> Vec<(&'static str, &'static str)> {
    vec![
        pin!(new: fn(EngineConfig) -> Result<Engine>),
        pin!(shutdown: fn(&Engine)),
        pin!(info: fn(&Engine) -> SystemInfo),
        pin!(settings: fn(&Engine) -> Result<Settings>),
        pin!(set_settings: fn(&Engine, SettingsUpdate) -> Result<Settings>),
        pin!(import_score: fn(&Engine, ImportScore) -> Result<ScoreSummary>),
        pin!(scores: fn(&Engine) -> Result<Vec<ScoreSummary>>),
        pin!(score: fn(&Engine, &ScoreId, Include) -> Result<Score>),
        pin!(notation: fn(&Engine, &ScoreId) -> Result<Notation>),
        pin!(set_review_status: fn(&Engine, &ScoreId, ReviewStatus) -> Result<ScoreSummary>),
        pin!(create_take: fn(&Engine, &ScoreId, Option<String>) -> Result<Take>),
        pin!(attach_source: fn(&Engine, &TakeId, Arc<dyn AudioSource>) -> Result<Take>),
        pin!(take: fn(&Engine, &TakeId) -> Result<Take>),
        pin!(takes: fn(&Engine, &ScoreId) -> Result<Vec<Take>>),
        pin!(set_rating: fn(&Engine, &TakeId, &str) -> Result<SelfRating>),
        pin!(start_analysis: fn(&Engine, &TakeId) -> Result<Analysis>),
        pin!(analysis: fn(&Engine, &AnalysisId) -> Result<Analysis>),
        pin!(analyses: fn(&Engine, &TakeId) -> Result<Vec<Analysis>>),
        pin!(take_report: fn(&Engine, &TakeId) -> Result<TakeReport>),
        pin!(aggregate_report: fn(&Engine, &ScoreId) -> Result<AggregateReport>),
        pin!(report: fn(&Engine, &ReportId) -> Result<Report>),
    ]
}

const CONTRACT: &str = include_str!("../../../specs/001-headless-backend/contracts/engine-api.md");
const LIB_RS: &str = include_str!("../src/lib.rs");

/// `s` without whitespace.
fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Splits at commas that are not inside `<>`, `()` or `[]`.
fn split_top(s: &str) -> Vec<String> {
    let (mut depth, mut cur, mut out) = (0i32, String::new(), Vec::new());
    for c in s.chars() {
        match c {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out.into_iter().map(|p| squash(&p)).collect()
}

/// `name`, parameter types without the receiver, and return type (`()` for none).
#[derive(Debug, PartialEq)]
struct Sig {
    name: String,
    params: Vec<String>,
    ret: String,
}

/// A contract entry: parameters as written (`id: &ScoreId`) and a return type.
fn doc_sig(name: &str, args: &str, ret: &str) -> Sig {
    let params = split_top(args)
        .into_iter()
        .filter(|p| p != "&self")
        .map(|p| match p.split_once(':') {
            Some((_, ty)) => ty.to_string(),
            None => p,
        })
        .collect();
    Sig {
        name: name.to_string(),
        params,
        ret: ret.to_string(),
    }
}

/// `Result<T, Error>` and `Result<T>` are the same type here.
fn norm_ret(ret: &str) -> String {
    squash(ret).replace(",Error>", ">")
}

/// Signatures in the contract: the method table, plus `new`, `shutdown` and `info` from the
/// construction block.
fn contract_sigs() -> Vec<Sig> {
    let mut sigs = Vec::new();
    for line in CONTRACT.lines() {
        let t = line.trim();
        // Construction block: `pub fn name(args) -> Ret;`
        if let Some(rest) = t.strip_prefix("pub fn ") {
            if let Some((name, tail)) = rest.split_once('(') {
                let (args, ret) = tail.rsplit_once(')').expect("closing paren");
                let ret = ret
                    .trim()
                    .trim_end_matches(';')
                    .trim()
                    .trim_start_matches("->");
                let ret = if ret.trim().is_empty() { "()" } else { ret };
                sigs.push(doc_sig(name, args, &norm_ret(ret)));
            }
            continue;
        }
        // Method table: | `name(args)` | `Ret` ... | Errors | Notes |
        if let Some(rest) = t.strip_prefix("| `") {
            let Some((call, rest)) = rest.split_once("` |") else {
                continue;
            };
            let Some((name, args)) = call.split_once('(') else {
                continue;
            };
            let args = args.trim_end_matches(')');
            let cell = rest.split('|').next().unwrap_or("");
            let ret = cell.split('`').nth(1).expect("a backticked return type");
            sigs.push(doc_sig(name, args, &norm_ret(&format!("Result<{ret}>"))));
        }
    }
    // The construction block lists `info` and `shutdown` without `Result`.
    for s in &mut sigs {
        if s.name == "info" {
            s.ret = "SystemInfo".into();
        }
        if s.name == "shutdown" {
            s.ret = "()".into();
        }
    }
    sigs
}

/// The signature of a pinned method as it is compared with the contract.
fn pinned_sig(name: &str, ty: &str) -> Sig {
    let ty = squash(ty);
    let inner = ty.strip_prefix("fn(").expect("a fn pointer type");
    let (args, ret) = match inner.split_once(")->") {
        Some((a, r)) => (a, r.to_string()),
        None => (inner.trim_end_matches(')'), "()".to_string()),
    };
    let params = split_top(args)
        .into_iter()
        .filter(|p| p != "&Engine")
        .collect();
    Sig {
        name: name.to_string(),
        params,
        ret: norm_ret(&ret),
    }
}

#[test]
fn every_contract_method_is_pinned_and_every_pinned_method_is_in_the_contract() {
    let doc = contract_sigs();
    let pins: Vec<Sig> = pinned().iter().map(|(n, t)| pinned_sig(n, t)).collect();

    let mut doc_names: Vec<&str> = doc.iter().map(|s| s.name.as_str()).collect();
    let mut pin_names: Vec<&str> = pins.iter().map(|s| s.name.as_str()).collect();
    doc_names.sort();
    pin_names.sort();
    assert!(
        doc_names.len() >= 18,
        "the contract parser found {doc_names:?}"
    );
    assert_eq!(
        doc_names, pin_names,
        "engine-api.md and the pinned methods differ"
    );
    for p in &pins {
        let d = doc.iter().find(|d| d.name == p.name).unwrap();
        assert_eq!(d, p, "signature of `{}` differs from the contract", p.name);
    }
}

#[test]
fn engine_has_no_public_method_that_is_not_pinned() {
    let pins: Vec<&str> = pinned().iter().map(|(n, _)| *n).collect();
    let mut in_engine_impl = false;
    for line in LIB_RS.lines() {
        if line.starts_with("impl Engine") {
            in_engine_impl = true;
        } else if line.starts_with('}') {
            in_engine_impl = false;
        }
        if !in_engine_impl {
            continue;
        }
        if let Some(rest) = line.strip_prefix("    pub fn ") {
            let name = rest.split(['(', '<']).next().unwrap();
            if name.starts_with("__") {
                continue; // test hooks
            }
            assert!(
                pins.contains(&name),
                "Engine::{name} is public but neither pinned nor in the contract"
            );
        }
    }
}

const CALLBACK_WORDS: &[&str] = &[
    "Fn",
    "FnMut",
    "FnOnce",
    "Sender",
    "SyncSender",
    "Receiver",
    "Stream",
    "AsyncRead",
    "Read",
];

/// The words of `text` that name a callback, channel or stream type.
fn offending_words(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| CALLBACK_WORDS.contains(w))
        .map(str::to_string)
        .collect()
}

#[test]
fn no_public_signature_takes_a_callback_channel_or_stream() {
    // The pinned method signatures.
    for (name, ty) in pinned() {
        assert!(
            offending_words(ty).is_empty(),
            "Engine::{name} takes a callback, channel or stream: {ty}"
        );
    }
    // Every `pub fn` and `pub` field in the files that hold the public types.
    let files = [
        ("lib.rs", LIB_RS),
        ("types.rs", include_str!("../src/types.rs")),
        ("error.rs", include_str!("../src/error.rs")),
        ("score/model.rs", include_str!("../src/score/model.rs")),
        (
            "score/notation.rs",
            include_str!("../src/score/notation.rs"),
        ),
    ];
    for (file, src) in files {
        let mut pending: Option<String> = None;
        for line in src.lines() {
            let t = line.trim();
            if t.starts_with("//") {
                continue;
            }
            if let Some(mut acc) = pending.take() {
                acc.push(' ');
                acc.push_str(t);
                if t.contains('{') || t.ends_with(';') {
                    check_item(file, &acc);
                } else {
                    pending = Some(acc);
                }
                continue;
            }
            let is_pub = t.starts_with("pub ") && !t.starts_with("pub(");
            if !is_pub || t.starts_with("pub mod") || t.starts_with("pub use") {
                continue;
            }
            if t.starts_with("pub fn") && !(t.contains('{') || t.ends_with(';')) {
                pending = Some(t.to_string());
            } else {
                check_item(file, t);
            }
        }
    }
}

/// Assert that a public item mentions no callback, channel or stream type.
fn check_item(file: &str, item: &str) {
    let bad = offending_words(item);
    assert!(
        bad.is_empty(),
        "{file}: public item uses {bad:?} (callbacks, channels and streams are not part of the API): {item}"
    );
}

#[test]
fn the_snapshot_checker_catches_what_it_should() {
    assert!(!offending_words("pub fn f(cb: impl Fn(u8)) {").is_empty());
    assert!(!offending_words("pub fn f(tx: mpsc::Sender<u8>)").is_empty());
    assert!(!offending_words("pub fn f(r: Receiver<u8>)").is_empty());
    assert!(offending_words("pub fn f(id: &TakeId, p: &Path) -> Result<Take>").is_empty());
    assert!(offending_words("pub struct FnordInfo").is_empty());
    // Test hooks are named `__*` and are skipped by the Engine scan.
    assert_eq!(norm_ret("Result<Engine, Error>"), "Result<Engine>");
}

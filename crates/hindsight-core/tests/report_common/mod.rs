//! Helpers shared by the US4 and US5 report tests. A test file declares
//! `mod support; mod analysis_common; mod report_common;`.
//!
//! The etude fixture is `etude_marked.musicxml` (see `fixtures/scores/README.md`). Every figure the
//! tests expect comes from the planner's ground truth, from the score model the engine returns, or
//! from the reference and findings rules (ADR 0006, ADR 0009).
#![allow(dead_code)]

use crate::analysis_common::*;
use crate::support::performance::{Performance, TruthNote, presets};
use crate::support::*;
use hindsight_core::*;
use serde_json::Value;
use std::collections::HashMap;

/// The report fixture score.
pub const ETUDE: &str = "etude_marked.musicxml";
/// Notes in the etude.
pub const ETUDE_NOTES: usize = 82;
/// C#4 notes in the etude.
pub const ETUDE_C_SHARP_4: usize = 10;
/// The sentence that ends the C#4 finding (ADR 0009, User Story 4).
pub const C_SHARP_FINDING_TAIL: &str = "mostly on the A string after a shift.";

/// An engine with the etude imported as hand-authored (status `unreviewed`).
pub fn etude_engine() -> (Engine, ScoreId, Score) {
    let engine = test_engine();
    let (id, score) = import(&engine, ETUDE);
    (engine, id, score)
}

/// Attach `perf` to a new take and analyse it. Returns the take and the finished analysis.
pub fn analysed_take(
    engine: &Engine,
    score: &ScoreId,
    perf: &Performance,
    name: &str,
) -> (TakeId, Analysis) {
    let take = take_with(engine, score, perf, name);
    let analysis = run_analysis(engine, &take);
    (take, analysis)
}

/// A take of the etude played as `presets::etude_marked(seed)`, analysed.
pub fn etude_take(
    engine: &Engine,
    score_id: &ScoreId,
    score: &Score,
    seed: u64,
) -> (TakeId, Analysis) {
    let perf = presets::etude_marked(seed).perform(score);
    analysed_take(engine, score_id, &perf, &format!("etude-{seed}"))
}

/// The error of a call that must fail with `kind`.
pub fn expect_err<T: std::fmt::Debug>(r: hindsight_core::Result<T>, kind: ErrorKind) -> Error {
    match r {
        Ok(v) => panic!("expected {kind:?}, got Ok({v:?})"),
        Err(e) => {
            assert_eq!(e.kind, kind, "expected {kind:?}, got {e}");
            assert!(!e.message.is_empty(), "an error must say what is wrong");
            e
        }
    }
}

/// A take report that must succeed.
pub fn report_of(engine: &Engine, take: &TakeId) -> TakeReport {
    engine
        .take_report(take)
        .unwrap_or_else(|e| panic!("take_report({take}): {e}"))
}

/// An aggregate report that must succeed.
pub fn aggregate_of(engine: &Engine, score: &ScoreId) -> AggregateReport {
    engine
        .aggregate_report(score)
        .unwrap_or_else(|e| panic!("aggregate_report({score}): {e}"))
}

/// A report id that exists nowhere.
pub fn ghost_report_id() -> ReportId {
    "rep_00000000000000000000000000000000".parse().unwrap()
}

/// The state and progress an `analysis_not_ready` error carries. The contract schema says
/// "data.latest_analysis gives state and progress", so look there first; the fields may also sit
/// directly in `detail`. Returns `(state, stage, fraction)`.
pub fn not_ready_state(err: &Error) -> (String, String, f64) {
    let d = &err.detail;
    let latest = d
        .get("latest_analysis")
        .filter(|v| v.is_object())
        .unwrap_or(d);
    let state = latest["state"]
        .as_str()
        .unwrap_or_else(|| panic!("no state in the detail of {err}: {d}"))
        .to_string();
    let progress = &latest["progress"];
    let stage = progress["stage"]
        .as_str()
        .unwrap_or_else(|| panic!("no progress.stage in the detail of {err}: {d}"))
        .to_string();
    let fraction = progress["fraction"]
        .as_f64()
        .unwrap_or_else(|| panic!("no progress.fraction in the detail of {err}: {d}"));
    // The silence rule: progress is a stage and a fraction, nothing about the performance.
    let keys: Vec<&str> = progress
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert!(
        keys.len() == 2 && keys.contains(&"stage") && keys.contains(&"fraction"),
        "progress holds more than a stage and a fraction: {progress}"
    );
    (state, stage, fraction)
}

/// How many notes of a score carry which markings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Markings {
    /// Notes in the score.
    pub notes: usize,
    /// Notes with a string marking.
    pub with_string: usize,
    /// Notes with a derived position (string and fingering both marked).
    pub with_position: usize,
}

impl Markings {
    /// Notes without a string marking.
    pub fn no_string(&self) -> usize {
        self.notes - self.with_string
    }
    /// Notes without a position.
    pub fn no_position(&self) -> usize {
        self.notes - self.with_position
    }
}

/// Count the markings of a score fetched with `Include::ALL`.
pub fn markings_of(score: &Score) -> Markings {
    let notes = score.notes.as_ref().expect("notes");
    Markings {
        notes: notes.len(),
        with_string: notes.iter().filter(|n| n.string.is_some()).count(),
        with_position: notes.iter().filter(|n| n.position.is_some()).count(),
    }
}

/// The number of samples of a dimension: the sum of the intonation `n` of its groups.
pub fn intonation_n(groups: &[GroupStat]) -> usize {
    groups.iter().map(|g| g.intonation_cents.n).sum()
}

/// The number of rhythm samples of a dimension.
pub fn rhythm_n(groups: &[GroupStat]) -> usize {
    groups.iter().map(|g| g.rhythm_ms.n).sum()
}

/// The number of beats samples of a dimension.
pub fn rhythm_beats_n(groups: &[GroupStat]) -> usize {
    groups.iter().map(|g| g.rhythm_beats.n).sum()
}

/// Every group of a dimension has as many beats samples as millisecond samples.
pub fn assert_beats_n_match(groups: &[GroupStat]) {
    for g in groups {
        assert_eq!(g.rhythm_beats.n, g.rhythm_ms.n, "group {}", g.key);
        assert_eq!(
            g.rhythm_beats.mean.is_some(),
            g.rhythm_ms.mean.is_some(),
            "group {}",
            g.key
        );
    }
}

/// A group by key.
pub fn group<'a>(groups: &'a [GroupStat], key: &str) -> &'a GroupStat {
    groups.iter().find(|g| g.key == key).unwrap_or_else(|| {
        panic!(
            "no group `{key}` in {:?}",
            groups.iter().map(|g| &g.key).collect::<Vec<_>>()
        )
    })
}

/// The keys of a dimension.
pub fn keys(groups: &[GroupStat]) -> Vec<&str> {
    groups.iter().map(|g| g.key.as_str()).collect()
}

/// A dimension's groups, by name.
pub fn dimension<'a>(groups: &'a Groups, name: &str) -> &'a [GroupStat] {
    match name {
        "pitch" => &groups.by_pitch,
        "string" => &groups.by_string,
        "position" => &groups.by_position,
        "section" => &groups.by_section,
        "subdivision" => &groups.by_subdivision,
        other => panic!("no dimension {other}"),
    }
}

/// Every group of every dimension.
pub fn all_groups(groups: &Groups) -> Vec<&GroupStat> {
    [
        &groups.by_pitch,
        &groups.by_string,
        &groups.by_position,
        &groups.by_section,
        &groups.by_subdivision,
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Facts every report has (SC-008, FR-013, FR-016, FR-017): the named reference, the review status
/// and its notice, the methods block, and consistent statistics.
pub fn assert_common(common: &ReportCommon, status: ReviewStatus, kind: ReportKind) {
    assert_eq!(common.kind, kind);
    assert_eq!(common.reference, Reference::melodic_pythagorean_a());
    assert_eq!(common.reference.id, "melodic-pythagorean-a");
    assert_eq!(common.reference.version, 1);
    assert_eq!(
        common.reference.name,
        "Melodic intonation (Pythagorean, spelling-aware, anchored at A)"
    );
    assert_eq!(common.score_review_status, status);
    match status {
        ReviewStatus::Unreviewed => {
            let notice = common
                .unreviewed_notice
                .as_deref()
                .expect("an unreviewed notice");
            assert!(notice.contains("unreviewed"), "{notice}");
        }
        _ => assert!(
            common.unreviewed_notice.is_none(),
            "only an unreviewed score gets a notice: {:?}",
            common.unreviewed_notice
        ),
    }
    assert_eq!(common.methods.tempo_unit, "qpm");
    assert_eq!(
        common.methods.position_derivation,
        "closed-hand approximation"
    );
    assert_eq!(common.methods.finding_thresholds.min_n, 8);
    assert_eq!(common.methods.finding_thresholds.min_takes_aggregate, 2);
    assert_eq!(common.methods.finding_thresholds.intonation_cents, 8.0);
    assert_eq!(common.methods.finding_thresholds.rhythm_ms, 15.0);
    assert_eq!(common.methods.confidence_threshold, 0.60);
    // Every group states its sample counts, and an empty figure has no statistics.
    for g in all_groups(&common.groups) {
        for (what, s) in [
            ("intonation", &g.intonation_cents),
            ("rhythm", &g.rhythm_ms),
        ] {
            assert_eq!(s.n == 0, s.mean.is_none(), "{} {what}: {s:?}", g.key);
            assert_eq!(s.n == 0, s.median.is_none(), "{} {what}: {s:?}", g.key);
            assert_eq!(
                s.n < 2,
                s.sd.is_none() && s.se.is_none(),
                "{} {what}: {s:?}",
                g.key
            );
        }
        assert!(
            g.intonation_cents.n + g.rhythm_ms.n > 0,
            "group {} has no samples at all",
            g.key
        );
        assert!(g.takes >= 1, "group {} has no takes", g.key);
    }
    // Every finding says how many samples stand behind it.
    for f in &common.findings {
        assert!(f.n >= common.methods.finding_thresholds.min_n, "{f:?}");
        assert!(f.takes >= 1 && !f.text.is_empty(), "{f:?}");
        let (low, unit) = match f.kind {
            FindingKind::Intonation => (8.0, Unit::Cents),
            FindingKind::Rhythm => (15.0, Unit::Ms),
        };
        assert_eq!(f.unit, unit);
        assert!(f.mean.abs() >= low, "{f:?}");
    }
}

/// The same facts, read from the serialised form (SC-008): `reference`, `score_review_status`,
/// and `n` on every `GroupStat`. Takes any report document.
pub fn assert_json_report_shape(json: &Value) {
    let who = json["id"].as_str().unwrap_or("?");
    assert_eq!(json["reference"]["id"], "melodic-pythagorean-a", "{who}");
    assert!(json["reference"]["version"].is_u64(), "{who}");
    assert!(json["reference"]["name"].is_string(), "{who}");
    let status = json["score_review_status"]
        .as_str()
        .unwrap_or_else(|| panic!("{who}: no score_review_status"));
    assert!(
        ["unreviewed", "checked", "corrected"].contains(&status),
        "{who}: {status}"
    );
    assert_eq!(
        json["unreviewed_notice"].is_string(),
        status == "unreviewed",
        "{who}: the notice goes with the unreviewed status"
    );
    for dim in [
        "by_pitch",
        "by_string",
        "by_position",
        "by_section",
        "by_subdivision",
    ] {
        let list = json["groups"][dim]
            .as_array()
            .unwrap_or_else(|| panic!("{who}: groups.{dim} is not a list"));
        for g in list {
            assert!(g["key"].is_string(), "{who} {dim}: {g}");
            for fig in ["intonation_cents", "rhythm_ms", "rhythm_beats"] {
                assert!(g[fig]["n"].is_u64(), "{who} {dim} {g}: no n on {fig}");
            }
        }
    }
    for f in json["findings"].as_array().expect("findings") {
        assert!(f["n"].is_u64(), "{who}: finding without n: {f}");
    }
    assert!(
        json["grouping_exclusions"]["no_string_marking"].is_u64(),
        "{who}"
    );
    assert!(json["grouping_exclusions"]["no_position"].is_u64(), "{who}");
    assert!(json["low_sample"].is_boolean(), "{who}");
}

/// The truth note a report note stands for (a take played once through has one per score note).
pub fn truth_by_note_id(perf: &Performance) -> HashMap<&str, &TruthNote> {
    perf.truth
        .notes
        .iter()
        .filter_map(|t| t.note_id.as_deref().map(|id| (id, t)))
        .collect()
}

/// The score notes by id.
pub fn score_notes_by_id(score: &Score) -> HashMap<&str, &ScoreNote> {
    score
        .notes
        .as_ref()
        .expect("notes")
        .iter()
        .map(|n| (n.id.as_str(), n))
        .collect()
}

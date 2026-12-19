//! `present::compare`: what changed between two reports of a take.

use hindsight_app::present::compare::{ComparisonOutcome, compare};
use hindsight_app::session::ReportRecord;
use hindsight_core::{MatchStatus, ReferenceVersion, TakeReport, Versions};

#[path = "../support/reports.rs"]
mod reports;

use reports::{analysed, correct, note};

/// Versions with the given analysis version and decoder.
fn versions(analysis: &str, decoder: &str) -> Versions {
    Versions {
        analysis_version: analysis.into(),
        reference: ReferenceVersion {
            id: "melodic-pythagorean-a".into(),
            version: 1,
        },
        decoder: decoder.into(),
    }
}

/// A history record whose ids derive from `report`.
fn record(report: u8, versions: Versions, digest: Option<&str>) -> ReportRecord {
    ReportRecord {
        report_id: format!("rep_{report:032x}").parse().expect("id"),
        analysis_id: format!("ana_{report:032x}").parse().expect("id"),
        versions,
        result_digest: digest.map(Into::into),
    }
}

/// An analysed report with a tuning offset and `notes`.
fn report(tuning: Option<f64>, notes: Vec<hindsight_core::ReportNote>) -> TakeReport {
    let mut r = analysed(notes, vec![], vec![], vec![]);
    r.tuning_offset_cents = tuning;
    r
}

/// The figures of a `Changed` comparison; panics on `Same`.
fn changed(
    previous: (&ReportRecord, &TakeReport),
    latest: (&ReportRecord, &TakeReport),
) -> (usize, usize, (Option<f64>, Option<f64>)) {
    match compare(previous.0, previous.1, latest.0, latest.1).outcome {
        ComparisonOutcome::Changed {
            tuning_offset,
            notes_changed,
            notes_compared,
        } => (notes_changed, notes_compared, tuning_offset),
        ComparisonOutcome::Same => panic!("expected Changed"),
    }
}

#[test]
fn equal_digests_give_same_whatever_the_reports_hold() {
    let p = record(1, versions("1", "a"), Some("d1"));
    let l = record(2, versions("1", "a"), Some("d1"));
    let a = report(Some(1.0), vec![correct("n1", 1.0, 1.0)]);
    let b = report(Some(2.0), vec![correct("n1", 9.0, 9.0)]);
    assert_eq!(compare(&p, &a, &l, &b).outcome, ComparisonOutcome::Same);
}

#[test]
fn missing_digests_are_not_taken_as_equal() {
    let p = record(1, versions("1", "a"), None);
    let l = record(2, versions("1", "a"), None);
    let a = report(Some(1.0), vec![correct("n1", 1.0, 1.0)]);
    assert!(matches!(
        compare(&p, &a, &l, &a).outcome,
        ComparisonOutcome::Changed { .. }
    ));
}

#[test]
fn the_comparison_names_both_version_sets() {
    let p = record(1, versions("1", "dec-a"), Some("d1"));
    let l = record(2, versions("2", "dec-b"), Some("d2"));
    let a = report(Some(1.0), vec![]);
    let got = compare(&p, &a, &l, &a);
    assert_eq!(got.previous_versions, versions("1", "dec-a"));
    assert_eq!(got.latest_versions, versions("2", "dec-b"));
}

#[test]
fn changed_carries_both_tuning_offsets() {
    let p = record(1, versions("1", "a"), Some("d1"));
    let l = record(2, versions("2", "a"), Some("d2"));
    let a = report(Some(-3.2), vec![correct("n1", 1.0, 1.0)]);
    let b = report(Some(4.5), vec![correct("n1", 1.0, 1.0)]);
    let (_, _, tuning) = changed((&p, &a), (&l, &b));
    assert_eq!(tuning, (Some(-3.2), Some(4.5)));
}

#[test]
fn notes_are_counted_when_cents_or_ms_differ_at_the_displayed_precision() {
    let p = record(1, versions("1", "a"), Some("d1"));
    let l = record(2, versions("2", "a"), Some("d2"));
    let a = report(
        Some(0.0),
        vec![
            correct("same", 10.1, 11.0),
            correct("cents", 10.1, 11.0),
            correct("ms", 10.1, 11.0),
            correct("both", 10.1, 11.0),
        ],
    );
    let b = report(
        Some(0.0),
        vec![
            correct("same", 10.4, 14.0),
            correct("cents", 11.6, 14.0),
            correct("ms", 10.4, 16.0),
            correct("both", -10.0, 90.0),
        ],
    );
    let (n_changed, n_compared, _) = changed((&p, &a), (&l, &b));
    assert_eq!((n_changed, n_compared), (3, 4));
}

#[test]
fn a_difference_under_half_a_cent_or_inside_one_ten_millisecond_step_counts_as_equal() {
    let p = record(1, versions("1", "a"), Some("d1"));
    let l = record(2, versions("2", "a"), Some("d2"));
    let a = report(Some(0.0), vec![correct("n1", 9.6, 5.0)]);
    let b = report(Some(0.0), vec![correct("n1", 10.0, 14.9)]);
    let (n_changed, n_compared, _) = changed((&p, &a), (&l, &b));
    assert_eq!((n_changed, n_compared), (0, 1));
}

#[test]
fn a_difference_that_crosses_a_step_counts_as_changed() {
    let p = record(1, versions("1", "a"), Some("d1"));
    let l = record(2, versions("2", "a"), Some("d2"));
    let a = report(
        Some(0.0),
        vec![correct("c", 10.4, 4.9), correct("m", 10.4, 4.9)],
    );
    let b = report(
        Some(0.0),
        vec![correct("c", 10.6, 4.9), correct("m", 10.4, 5.0)],
    );
    let (n_changed, n_compared, _) = changed((&p, &a), (&l, &b));
    assert_eq!((n_changed, n_compared), (2, 2));
}

#[test]
fn a_different_digest_is_changed_even_when_no_shown_figure_differs() {
    let p = record(1, versions("1", "a"), Some("d1"));
    let l = record(2, versions("2", "a"), Some("d2"));
    let a = report(Some(0.0), vec![correct("n1", 10.1, 11.0)]);
    let b = report(Some(0.0), vec![correct("n1", 10.2, 12.0)]);
    let (n_changed, n_compared, _) = changed((&p, &a), (&l, &b));
    assert_eq!((n_changed, n_compared), (0, 1));
    let same = record(3, versions("2", "a"), Some("d1"));
    assert_eq!(compare(&p, &a, &same, &b).outcome, ComparisonOutcome::Same);
}

#[test]
fn a_figure_appearing_or_vanishing_counts_as_a_change() {
    let p = record(1, versions("1", "a"), Some("d1"));
    let l = record(2, versions("2", "a"), Some("d2"));
    let with = note("n1", "1", 1, 1, MatchStatus::Correct, Some(3.0), Some(4.0));
    let without = note("n1", "1", 1, 1, MatchStatus::Correct, None, Some(4.0));
    let a = report(Some(0.0), vec![with]);
    let b = report(Some(0.0), vec![without]);
    let (n_changed, n_compared, _) = changed((&p, &a), (&l, &b));
    assert_eq!((n_changed, n_compared), (1, 1));
}

#[test]
fn notes_match_on_note_id_pass_and_attempt() {
    let p = record(1, versions("1", "a"), Some("d1"));
    let l = record(2, versions("2", "a"), Some("d2"));
    let c = |id, pass, attempt, cents| {
        note(
            id,
            "1",
            pass,
            attempt,
            MatchStatus::Correct,
            Some(cents),
            Some(0.0),
        )
    };
    let a = report(
        Some(0.0),
        vec![
            c("n1", 1, 1, 5.0),
            c("n1", 2, 1, 5.0),
            c("only_before", 1, 1, 5.0),
        ],
    );
    let b = report(
        Some(0.0),
        vec![
            c("n1", 1, 1, 5.0),
            c("n1", 2, 1, 9.0),
            c("n1", 2, 2, 5.0),
            c("only_after", 1, 1, 5.0),
        ],
    );
    let (n_changed, n_compared, _) = changed((&p, &a), (&l, &b));
    assert_eq!((n_changed, n_compared), (1, 2));
}

#[test]
fn two_reports_without_common_notes_compare_zero() {
    let p = record(1, versions("1", "a"), Some("d1"));
    let l = record(2, versions("2", "a"), Some("d2"));
    let a = report(Some(1.0), vec![correct("n1", 1.0, 1.0)]);
    let b = report(Some(1.0), vec![correct("n2", 1.0, 1.0)]);
    let (n_changed, n_compared, _) = changed((&p, &a), (&l, &b));
    assert_eq!((n_changed, n_compared), (0, 0));
}

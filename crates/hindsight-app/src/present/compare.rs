//! What changed between two reports of the same take.

use std::collections::HashMap;

use hindsight_core::{ReportNote, TakeReport, Versions};

use crate::session::ReportRecord;

/// The software versions of two reports and whether their results differ.
#[derive(Clone, Debug, PartialEq)]
pub struct ReportComparison {
    pub previous_versions: Versions,
    pub latest_versions: Versions,
    pub outcome: ComparisonOutcome,
}

/// Whether two reports have the same result, and if not, how far they differ.
#[derive(Clone, Debug, PartialEq)]
pub enum ComparisonOutcome {
    Same,
    Changed {
        /// Previous and latest, in cents.
        tuning_offset: (Option<f64>, Option<f64>),
        notes_changed: usize,
        notes_compared: usize,
    },
}

/// Compares two reports of one take.
///
/// `Same` needs equal digests; a missing digest says nothing, so it falls through to the figures.
pub fn compare(
    previous: &ReportRecord,
    previous_report: &TakeReport,
    latest: &ReportRecord,
    latest_report: &TakeReport,
) -> ReportComparison {
    let same = previous.result_digest.is_some() && previous.result_digest == latest.result_digest;
    let outcome = if same {
        ComparisonOutcome::Same
    } else {
        let earlier: HashMap<_, _> = previous_report.notes.iter().map(|n| (key(n), n)).collect();
        let (mut compared, mut changed) = (0, 0);
        for n in &latest_report.notes {
            if let Some(before) = earlier.get(&key(n)) {
                compared += 1;
                if shown(before) != shown(n) {
                    changed += 1;
                }
            }
        }
        ComparisonOutcome::Changed {
            tuning_offset: (
                previous_report.tuning_offset_cents,
                latest_report.tuning_offset_cents,
            ),
            notes_changed: changed,
            notes_compared: compared,
        }
    };
    ReportComparison {
        previous_versions: previous.versions.clone(),
        latest_versions: latest.versions.clone(),
        outcome,
    }
}

/// Identifies one played occurrence of a note across reports.
fn key(n: &ReportNote) -> (&str, usize, usize) {
    (&n.note_id, n.pass, n.attempt)
}

/// Cents in tenths and milliseconds in whole units, as the details panel shows them.
fn shown(n: &ReportNote) -> (Option<i64>, Option<i64>) {
    (
        n.deviation_cents.map(|c| (c * 10.0).round() as i64),
        n.onset_deviation_ms.map(|ms| ms.round() as i64),
    )
}

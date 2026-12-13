//! Intonation and rhythm reports.
//!
//! The pure builders behind `Engine::take_report` and `Engine::aggregate_report` (T077):
//! [`take::build`] and [`aggregate::build`] turn finished analyses and the score's review status
//! into report values. [`groups`] and [`findings`] hold the shared statistics (research R14).

// The analysis pipeline (T065) and the engine's report methods (T077) are the callers.
#![allow(dead_code)]

pub(crate) mod aggregate;
pub(crate) mod findings;
pub(crate) mod groups;
pub(crate) mod intonation;
pub(crate) mod reference;
pub(crate) mod rhythm;
pub(crate) mod take;

use crate::types::{FindingThresholds, Methods, ReviewStatus};

/// The sentence every report from an `unreviewed` score carries (FR-017).
pub(crate) const UNREVIEWED_NOTICE: &str = "This score is unreviewed: its notes have not been checked against the printed score, so some of the deviations below may come from mistakes in the score and not from the performance.";

/// `Report.unreviewed_notice`: non-null exactly when the status is `unreviewed`.
pub(crate) fn unreviewed_notice(status: ReviewStatus) -> Option<String> {
    (status == ReviewStatus::Unreviewed).then(|| UNREVIEWED_NOTICE.to_string())
}

/// `Report.methods`.
pub(crate) fn methods(
    analysis_versions: Vec<String>,
    confidence_threshold: f64,
    finding_thresholds: FindingThresholds,
) -> Methods {
    Methods {
        analysis_versions,
        confidence_threshold,
        finding_thresholds,
        position_derivation: "closed-hand approximation".to_string(),
        tempo_unit: "qpm".to_string(),
    }
}

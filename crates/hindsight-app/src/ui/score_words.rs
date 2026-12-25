//! The words for a score's review status, origin and consistency.

use hindsight_core::{ProvenanceKind, ReviewStatus};

use crate::i18n::tr;

/// The translated name of a review status.
pub fn review_status_words(status: ReviewStatus) -> String {
    match status {
        ReviewStatus::Unreviewed => tr("Unreviewed"),
        ReviewStatus::Agent => tr("Reviewed by agent"),
        ReviewStatus::Human => tr("Reviewed by human"),
    }
}

/// The translated name of a score's origin.
pub fn provenance_words(kind: ProvenanceKind) -> String {
    match kind {
        ProvenanceKind::HandAuthored => tr("Written by hand"),
        ProvenanceKind::PublisherMusicxml => tr("Publisher MusicXML"),
        ProvenanceKind::Omr => tr("Optical music recognition"),
    }
}

/// The translated label of a score that fails the time-signature check.
pub fn inconsistent_words() -> String {
    tr("Inconsistent")
}

//! `present::import`: the import state machine.

use hindsight_app::present::import::{ImportOutcome, ImportState, PendingImport};
use hindsight_core::{DeclaredProvenance, ErrorKind, ReviewStatus};

#[test]
fn defaults_are_hand_authored_and_unreviewed() {
    let p = PendingImport::new("/scores/a.musicxml", false);
    assert_eq!(p.provenance, DeclaredProvenance::HandAuthored);
    assert_eq!(p.review_status, ReviewStatus::Unreviewed);
    assert_eq!(p.part_id, None);
    assert_eq!(p.state(), ImportState::Chosen);
}

#[test]
fn origin_dialog_only_without_sidecar() {
    let mut without = PendingImport::new("/scores/a.musicxml", false);
    assert!(without.needs_origin());
    assert_eq!(without.start(), ImportState::Origin);

    let mut with = PendingImport::new("/scores/a.mxl", true);
    assert!(!with.needs_origin());
    assert_eq!(with.start(), ImportState::Importing);
}

#[test]
fn confirming_origin_records_the_choice_and_starts_the_import() {
    let mut p = PendingImport::new("/scores/a.musicxml", false);
    p.start();
    assert!(p.confirm_origin(DeclaredProvenance::PublisherMusicXml, ReviewStatus::Checked));
    assert_eq!(p.state(), ImportState::Importing);
    let req = p.request();
    assert_eq!(req.provenance, Some(DeclaredProvenance::PublisherMusicXml));
    assert_eq!(req.review_status, Some(ReviewStatus::Checked));
    assert!(req.detect_sidecar);
}

#[test]
fn origin_cannot_be_confirmed_out_of_turn() {
    let mut p = PendingImport::new("/scores/a.musicxml", false);
    assert!(!p.confirm_origin(DeclaredProvenance::HandAuthored, ReviewStatus::Unreviewed));
    assert_eq!(p.state(), ImportState::Chosen);
}

#[test]
fn a_sidecar_import_declares_nothing() {
    let mut p = PendingImport::new("/scores/a.mxl", true);
    p.start();
    let req = p.request();
    assert_eq!(req.path.to_str(), Some("/scores/a.mxl"));
    assert_eq!(req.provenance, None);
    assert_eq!(req.review_status, None);
    assert_eq!(req.part_id, None);
    assert!(req.detect_sidecar);
}

#[test]
fn ambiguous_part_leads_to_needs_part_then_importing_with_the_part() {
    let mut p = PendingImport::new("/scores/a.musicxml", false);
    p.start();
    p.confirm_origin(DeclaredProvenance::HandAuthored, ReviewStatus::Unreviewed);
    assert!(p.finish(ImportOutcome::NeedsPart));
    assert_eq!(p.state(), ImportState::NeedsPart);
    assert!(p.choose_part("P2"));
    assert_eq!(p.state(), ImportState::Importing);
    assert_eq!(p.part_id.as_deref(), Some("P2"));
    assert_eq!(p.request().part_id.as_deref(), Some("P2"));
}

#[test]
fn choosing_a_part_outside_needs_part_is_ignored() {
    let mut p = PendingImport::new("/scores/a.mxl", true);
    p.start();
    assert!(!p.choose_part("P2"));
    assert_eq!(p.part_id, None);
}

#[test]
fn finishing_ends_in_the_matching_state() {
    for (outcome, state) in [
        (ImportOutcome::Imported, ImportState::Imported),
        (ImportOutcome::Duplicate, ImportState::Duplicate),
        (ImportOutcome::Failed, ImportState::Failed),
    ] {
        let mut p = PendingImport::new("/scores/a.mxl", true);
        p.start();
        assert!(p.finish(outcome));
        assert_eq!(p.state(), state);
        assert!(!p.cancel());
        assert_eq!(p.state(), state);
    }
}

#[test]
fn finishing_before_importing_is_ignored() {
    let mut p = PendingImport::new("/scores/a.mxl", true);
    assert!(!p.finish(ImportOutcome::Imported));
    assert_eq!(p.state(), ImportState::Chosen);
}

#[test]
fn cancelling_in_any_dialog_state_adds_nothing() {
    let mut chosen = PendingImport::new("/scores/a.musicxml", false);
    assert!(chosen.cancel());
    assert_eq!(chosen.state(), ImportState::Cancelled);

    let mut origin = PendingImport::new("/scores/a.musicxml", false);
    origin.start();
    assert!(origin.cancel());
    assert_eq!(origin.state(), ImportState::Cancelled);

    let mut part = PendingImport::new("/scores/a.mxl", true);
    part.start();
    part.finish(ImportOutcome::NeedsPart);
    assert!(part.cancel());
    assert_eq!(part.state(), ImportState::Cancelled);
    assert_eq!(part.part_id, None);
}

#[test]
fn a_running_import_cannot_be_cancelled() {
    let mut p = PendingImport::new("/scores/a.mxl", true);
    p.start();
    assert!(!p.cancel());
    assert_eq!(p.state(), ImportState::Importing);
}

#[test]
fn engine_errors_map_to_outcomes() {
    assert_eq!(
        ImportOutcome::from_error_kind(ErrorKind::AmbiguousPart),
        ImportOutcome::NeedsPart
    );
    assert_eq!(
        ImportOutcome::from_error_kind(ErrorKind::DuplicateScore),
        ImportOutcome::Duplicate
    );
    assert_eq!(
        ImportOutcome::from_error_kind(ErrorKind::InvalidScore),
        ImportOutcome::Failed
    );
}

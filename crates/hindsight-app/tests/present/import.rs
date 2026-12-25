//! `present::import`: the import state machine.

use hindsight_app::present::import::{ImportOutcome, ImportState, PendingImport};
use hindsight_core::ErrorKind;

#[test]
fn a_chosen_file_goes_straight_to_importing() {
    let mut p = PendingImport::new("/scores/a.mxl");
    assert_eq!(p.state(), ImportState::Chosen);
    assert_eq!(p.start(), ImportState::Importing);
    let req = p.request();
    assert_eq!(req.path.to_str(), Some("/scores/a.mxl"));
    assert_eq!(req.provenance, None);
    assert_eq!(req.review_status, None);
    assert_eq!(req.part_id, None);
}

#[test]
fn ambiguous_part_leads_to_needs_part_then_importing_with_the_part() {
    let mut p = PendingImport::new("/scores/a.musicxml");
    p.start();
    assert!(p.finish(ImportOutcome::NeedsPart));
    assert_eq!(p.state(), ImportState::NeedsPart);
    assert!(p.choose_part("P2"));
    assert_eq!(p.state(), ImportState::Importing);
    assert_eq!(p.part_id.as_deref(), Some("P2"));
    assert_eq!(p.request().part_id.as_deref(), Some("P2"));
}

#[test]
fn choosing_a_part_outside_needs_part_is_ignored() {
    let mut p = PendingImport::new("/scores/a.mxl");
    p.start();
    assert!(!p.choose_part("P2"));
    assert_eq!(p.part_id, None);
}

#[test]
fn finishing_ends_in_the_matching_state() {
    for (outcome, state) in [
        (ImportOutcome::Imported, ImportState::Imported),
        (ImportOutcome::AlreadyLoaded, ImportState::AlreadyLoaded),
        (ImportOutcome::Failed, ImportState::Failed),
    ] {
        let mut p = PendingImport::new("/scores/a.mxl");
        p.start();
        assert!(p.finish(outcome));
        assert_eq!(p.state(), state);
        assert!(!p.cancel());
        assert_eq!(p.state(), state);
    }
}

#[test]
fn finishing_before_importing_is_ignored() {
    let mut p = PendingImport::new("/scores/a.mxl");
    assert!(!p.finish(ImportOutcome::Imported));
    assert_eq!(p.state(), ImportState::Chosen);
}

#[test]
fn cancelling_before_or_at_the_part_question_adds_nothing() {
    let mut chosen = PendingImport::new("/scores/a.musicxml");
    assert!(chosen.cancel());
    assert_eq!(chosen.state(), ImportState::Cancelled);

    let mut part = PendingImport::new("/scores/a.mxl");
    part.start();
    part.finish(ImportOutcome::NeedsPart);
    assert!(part.cancel());
    assert_eq!(part.state(), ImportState::Cancelled);
    assert_eq!(part.part_id, None);
}

#[test]
fn a_running_import_cannot_be_cancelled() {
    let mut p = PendingImport::new("/scores/a.mxl");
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
        ImportOutcome::from_error_kind(ErrorKind::InvalidScore),
        ImportOutcome::Failed
    );
}

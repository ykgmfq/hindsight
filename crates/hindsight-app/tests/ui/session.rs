//! The session against a real engine, and the score list and dialogs it feeds.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4 as gtk;
use hindsight_app::present::import::{ImportState, PendingImport};
use hindsight_app::session::{ImportReply, Session};
use hindsight_core::{
    AnalysisState, DeclaredProvenance, EngineConfig, ErrorKind, ReviewStatus, ScoreId,
    SettingsUpdate, TakeId, TakeState,
};
use libadwaita::prelude::*;

use crate::Test;
use crate::support::{self, TempDir, TestSession};
use crate::ui::dialogs::{OriginAnswer, OriginDialog, PartDialog, ReviewDialog};
use crate::ui::score_list::ScoreList;

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "session::import_then_duplicate_then_name_clash",
            import_replies,
        ),
        Test::new("session::import_asks_for_a_part", import_part),
        Test::new("session::import_failure_has_a_sentence", import_failure),
        Test::new(
            "session::reads_are_cached_and_review_changes_notify",
            cached_reads,
        ),
        Test::new(
            "session::inconsistent_score_refuses_takes",
            inconsistent_refusal,
        ),
        Test::new(
            "session::takes_attach_analyse_and_polling_stops",
            takes_pipeline,
        ),
        Test::new("session::rejected_media_can_be_retried", retry_media),
        Test::new("session::analyse_again_adds_a_report_record", analyse_again),
        Test::new(
            "session::stored_copy_changed_keeps_earlier_report",
            stored_copy_changed,
        ),
        Test::new(
            "session::gate_withholds_the_report_until_rated",
            gate_holds_report,
        ),
        Test::new("session::score_list_rows_and_selection", score_list),
        Test::new("session::origin_dialog_defaults_and_answers", origin_dialog),
        Test::new("session::part_and_review_dialogs", part_and_review_dialogs),
    ]
}

/// Runs a future to completion on the default main context.
fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    glib::MainContext::default().block_on(future)
}

/// Imports a hand-authored score fixture with the given review status.
fn import(session: &Session, name: &str, status: ReviewStatus) -> ImportReply {
    let mut pending = PendingImport::new(support::score(name), false);
    pending.start();
    pending.confirm_origin(DeclaredProvenance::HandAuthored, status);
    block_on(session.import(&mut pending))
}

/// The id of a score fixture imported without complaint.
fn imported(session: &Session, name: &str) -> ScoreId {
    match import(session, name, ReviewStatus::Unreviewed) {
        ImportReply::Imported(s) | ImportReply::NameClash(s) => s.id,
        other => panic!("{name}: {other:?}"),
    }
}

/// The takes of a score, read from the engine.
fn takes_of(session: &Session, score: &ScoreId) -> Vec<hindsight_core::Take> {
    session.engine.takes(score).unwrap()
}

/// The state of the take's newest analysis.
fn latest_state(session: &Session, take: &TakeId) -> Option<AnalysisState> {
    session
        .engine
        .analyses(take)
        .unwrap()
        .last()
        .map(|a| a.state)
}

/// Whether the take's newest analysis has ended.
fn settled(session: &Session, take: &TakeId) -> bool {
    matches!(
        latest_state(session, take),
        Some(AnalysisState::Succeeded | AnalysisState::Failed)
    )
}

/// An import is answered as imported, then duplicate, then name clash.
fn import_replies() {
    let ts = TestSession::new();
    let session = &ts.session;
    let mut pending = PendingImport::new(support::score("scale_g_major.musicxml"), false);
    pending.start();
    pending.confirm_origin(DeclaredProvenance::PublisherMusicXml, ReviewStatus::Checked);
    let first = match block_on(session.import(&mut pending)) {
        ImportReply::Imported(summary) => summary,
        other => panic!("{other:?}"),
    };
    assert_eq!(pending.state(), ImportState::Imported);
    assert_eq!(first.review_status, ReviewStatus::Checked);

    match import(session, "scale_g_major.musicxml", ReviewStatus::Unreviewed) {
        ImportReply::Duplicate { existing } => assert_eq!(existing.unwrap().id, first.id),
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        import(
            session,
            "scale_g_major_edited.musicxml",
            ReviewStatus::Unreviewed
        ),
        ImportReply::NameClash(_)
    ));
    assert_eq!(session.scores().unwrap().len(), 2);
}

/// A score with ambiguous parts asks for one and imports once it is chosen.
fn import_part() {
    let ts = TestSession::new();
    let session = &ts.session;
    let mut pending = PendingImport::new(support::score("ambiguous_parts.musicxml"), false);
    pending.start();
    pending.confirm_origin(DeclaredProvenance::HandAuthored, ReviewStatus::Unreviewed);
    let ImportReply::NeedsPart(parts) = block_on(session.import(&mut pending)) else {
        panic!("expected the part question");
    };
    assert!(parts.len() >= 2 && parts.iter().all(|p| !p.id.is_empty() && !p.name.is_empty()));
    assert_eq!(pending.state(), ImportState::NeedsPart);
    assert!(session.scores().unwrap().is_empty());

    assert!(pending.choose_part(parts[0].id.clone()));
    assert!(matches!(
        block_on(session.import(&mut pending)),
        ImportReply::Imported(_)
    ));
}

/// A file that is not a score fails with a sentence that names it.
fn import_failure() {
    let ts = TestSession::new();
    let dir = TempDir::new("broken");
    let path = dir.path().join("broken.musicxml");
    fs::write(&path, "this is not xml").unwrap();
    let mut pending = PendingImport::new(&path, false);
    pending.start();
    pending.confirm_origin(DeclaredProvenance::HandAuthored, ReviewStatus::Unreviewed);
    let ImportReply::Failed(sentence) = block_on(ts.session.import(&mut pending)) else {
        panic!("expected a failure");
    };
    assert!(sentence.contains("broken.musicxml"), "{sentence}");
    assert!(sentence.contains("is not a MusicXML score"), "{sentence}");
    assert_eq!(pending.state(), ImportState::Failed);
}

/// Reads are cached, and a review change refreshes them and notifies once.
fn cached_reads() {
    let ts = TestSession::new();
    let session = &ts.session;
    let id = imported(session, "scale_g_major.musicxml");

    assert!(Rc::ptr_eq(
        &session.scores().unwrap(),
        &session.scores().unwrap()
    ));
    assert!(Rc::ptr_eq(
        &session.score(&id).unwrap(),
        &session.score(&id).unwrap()
    ));
    assert!(Rc::ptr_eq(
        &session.notation(&id).unwrap(),
        &session.notation(&id).unwrap()
    ));
    assert!(
        session
            .score(&id)
            .unwrap()
            .notes
            .as_ref()
            .is_some_and(|n| !n.is_empty())
    );

    let changes = Rc::new(Cell::new(0));
    let seen = changes.clone();
    let handler = session.connect_changed(move || seen.set(seen.get() + 1));
    session
        .set_review_status(&id, ReviewStatus::Corrected)
        .unwrap();
    assert_eq!(changes.get(), 1);
    assert_eq!(
        session.summary(&id).unwrap().review_status,
        ReviewStatus::Corrected
    );
    assert_eq!(
        session.score(&id).unwrap().summary.review_status,
        ReviewStatus::Corrected
    );

    session.disconnect_changed(handler);
    session
        .set_review_status(&id, ReviewStatus::Checked)
        .unwrap();
    assert_eq!(changes.get(), 1);
}

/// An inconsistent score refuses takes without creating any.
fn inconsistent_refusal() {
    let ts = TestSession::new();
    let session = &ts.session;
    let id = imported(session, "bad_measure.musicxml");
    assert!(!session.summary(&id).unwrap().consistency.consistent);

    let sentence = session
        .add_takes(&id, &[support::media("scale_g_major.m4a")])
        .unwrap_err();
    assert!(sentence.starts_with("Takes cannot be added"), "{sentence}");
    assert!(takes_of(session, &id).is_empty());
    assert!(session.attach_queue.borrow().is_empty());
}

/// Added takes are copied, analysed and reported, and polling stops afterwards.
fn takes_pipeline() {
    let ts = TestSession::new();
    let session = &ts.session;
    let id = imported(session, "scale_g_major.musicxml");
    let changes = Rc::new(Cell::new(0));
    let seen = changes.clone();
    session.connect_changed(move || seen.set(seen.get() + 1));

    let files = [
        support::media("scale_g_major.m4a"),
        support::media("scale_g_major_restart.webm"),
    ];
    let created = session.add_takes(&id, &files).unwrap();
    assert_eq!(created.len(), 2);
    assert_eq!(created[0].label.as_deref(), Some("scale_g_major.m4a"));
    assert_eq!(
        created[1].label.as_deref(),
        Some("scale_g_major_restart.webm")
    );
    assert_eq!(session.summary(&id).unwrap().take_count, 2);

    assert!(
        support::wait_for(|| created.iter().all(|t| settled(session, &t.id))),
        "analyses did not finish"
    );
    assert!(support::wait_for(|| session.polling.borrow().is_none()));
    for take in &created {
        let analyses = session.engine.analyses(&take.id).unwrap();
        assert_eq!(analyses.len(), 1);
        assert_eq!(analyses[0].state, AnalysisState::Succeeded);
        let records = session.report_records(&take.id);
        assert_eq!(records.len(), 1, "one report per finished analysis");
        assert_eq!(records[0].analysis_id, analyses[0].id);
        assert_eq!(records[0].result_digest, analyses[0].result_digest);
        assert_eq!(
            session.earlier_report(&take.id),
            Some(records[0].report_id.clone())
        );
        let report = session.report_by_id(&records[0].report_id).unwrap();
        assert_eq!(report.take_id, take.id);
    }
    assert!(changes.get() > 2);
    assert!(session.attach_queue.borrow().is_empty());
}

/// A rejected file leaves its take waiting, and a second file revives it.
fn retry_media() {
    let ts = TestSession::new();
    let session = &ts.session;
    let id = imported(session, "scale_g_major.musicxml");
    let take = session
        .add_takes(&id, &[support::media("not_audio.flac")])
        .unwrap()
        .remove(0);

    assert!(support::wait_for(|| session
        .media_failure(&take.id)
        .is_some()));
    let sentence = session.media_failure(&take.id).unwrap();
    assert!(sentence.contains("not_audio.flac"), "{sentence}");
    let rejected = session.engine.take(&take.id).unwrap();
    assert_eq!(rejected.state, TakeState::Receiving);
    assert!(rejected.last_media_error.is_some());
    assert!(session.polling.borrow().is_none());

    session.retry_media(&take.id, support::media("scale_g_major.m4a"));
    assert!(session.media_failure(&take.id).is_none());
    assert!(support::wait_for(|| settled(session, &take.id)));
    assert_eq!(
        session.engine.take(&take.id).unwrap().label.as_deref(),
        Some("not_audio.flac")
    );
}

/// A second analysis adds a second report record with the same result digest.
fn analyse_again() {
    let ts = TestSession::new();
    let session = &ts.session;
    let id = imported(session, "scale_g_major.musicxml");
    let take = session
        .add_takes(&id, &[support::media("scale_g_major.m4a")])
        .unwrap()
        .remove(0);
    assert!(support::wait_for(|| settled(session, &take.id)));
    assert!(support::wait_for(|| session.polling.borrow().is_none()));

    let again = session.analyse_again(&take.id).unwrap();
    assert_eq!(again.state, AnalysisState::Queued);
    assert!(session.polling.borrow().is_some());
    assert!(support::wait_for(|| {
        session
            .engine
            .analyses(&take.id)
            .unwrap()
            .iter()
            .all(|a| a.state == AnalysisState::Succeeded)
            && session.report_records(&take.id).len() == 2
    }));
    let records = session.report_records(&take.id);
    assert_ne!(records[0].report_id, records[1].report_id);
    assert_eq!(records[1].analysis_id, again.id);
    assert_eq!(records[0].result_digest, records[1].result_digest);
    assert!(session.report_by_id(&records[0].report_id).is_ok());
}

/// The engine's stored copy of a take's recording below `dir`.
fn find_stored(dir: &Path, take: &TakeId) -> Option<PathBuf> {
    for entry in fs::read_dir(dir).ok()? {
        let path = entry.ok()?.path();
        if path.is_dir() {
            if let Some(found) = find_stored(&path, take) {
                return Some(found);
            }
        } else if path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().contains(take.as_str()))
        {
            return Some(path);
        }
    }
    None
}

/// A failed re-analysis after the stored copy is gone keeps the earlier report.
fn stored_copy_changed() {
    let dir = TempDir::new("stored");
    let config = EngineConfig {
        work_dir: Some(dir.path().to_path_buf()),
        ..EngineConfig::default()
    };
    let session = Rc::new(Session::with_config(config).unwrap());
    let id = imported(&session, "scale_g_major.musicxml");
    let take = session
        .add_takes(&id, &[support::media("scale_g_major.m4a")])
        .unwrap()
        .remove(0);
    assert!(support::wait_for(|| settled(&session, &take.id)));
    assert!(support::wait_for(|| session.polling.borrow().is_none()));
    let before = session.report_records(&take.id);
    assert_eq!(before.len(), 1);

    let stored = find_stored(dir.path(), &take.id).expect("the engine's stored copy");
    fs::remove_file(&stored).unwrap();
    session.analyse_again(&take.id).unwrap();
    assert!(support::wait_for(|| {
        session
            .engine
            .analyses(&take.id)
            .unwrap()
            .last()
            .is_some_and(|a| a.state == AnalysisState::Failed)
    }));
    assert!(support::wait_for(|| session.polling.borrow().is_none()));

    let failed = session.engine.analyses(&take.id).unwrap().pop().unwrap();
    assert_eq!(failed.error.unwrap().code, "stored_copy_changed");
    assert_eq!(session.report_records(&take.id), before);
    assert_eq!(
        session.earlier_report(&take.id),
        Some(before[0].report_id.clone())
    );
    assert!(session.report_by_id(&before[0].report_id).is_ok());
    session.shutdown();
}

/// Under ear training no report is fetched until the take is rated.
fn gate_holds_report() {
    let ts = TestSession::new();
    let session = &ts.session;
    session
        .engine
        .set_settings(SettingsUpdate {
            ear_training_enabled: Some(true),
        })
        .unwrap();
    let id = imported(session, "scale_g_major.musicxml");
    let take = session
        .add_takes(&id, &[support::media("scale_g_major.m4a")])
        .unwrap()
        .remove(0);
    assert!(support::wait_for(|| settled(session, &take.id)));
    assert!(support::wait_for(|| session.polling.borrow().is_none()));

    assert!(
        session.report_records(&take.id).is_empty(),
        "nothing fetched unrated"
    );
    assert!(session.take_report(&take.id).unwrap().is_none());
    assert!(session.report_records(&take.id).is_empty());

    session.engine.set_rating(&take.id, "average").unwrap();
    let report = session
        .take_report(&take.id)
        .unwrap()
        .expect("rated take shows its report");
    assert_eq!(report.take_id, take.id);
    assert_eq!(session.report_records(&take.id).len(), 1);
    assert_ne!(ErrorKind::RatingRequired, ErrorKind::NotFound);
}

/// The score list shows badges, keeps its selection across a rebuild and reports selections.
fn score_list() {
    let ts = TestSession::new();
    let session = &ts.session;
    let good = imported(session, "scale_g_major.musicxml");
    let bad = imported(session, "bad_measure.musicxml");
    let scores = session.scores().unwrap();

    let list = ScoreList::new();
    let picked: Rc<RefCell<Vec<Option<ScoreId>>>> = Rc::default();
    let log = picked.clone();
    list.connect_selected(move |id| log.borrow_mut().push(id));
    list.set_scores(&scores);
    assert_eq!(list.len(), 2);
    assert!(picked.borrow().is_empty(), "a rebuild selects nothing");

    list.select(&bad);
    assert_eq!(list.selected(), Some(bad.clone()));
    assert_eq!(*picked.borrow(), vec![Some(bad.clone())]);

    session
        .set_review_status(&good, ReviewStatus::Checked)
        .unwrap();
    list.set_scores(&session.scores().unwrap());
    assert_eq!(
        list.selected(),
        Some(bad.clone()),
        "selection survives a rebuild"
    );
    assert_eq!(picked.borrow().len(), 1);

    let labels = |row: &gtk::Widget| {
        let mut out = Vec::new();
        let mut stack = vec![row.clone()];
        while let Some(w) = stack.pop() {
            if let Some(label) = w.downcast_ref::<gtk::Label>() {
                out.push(label.label().to_string());
            }
            let mut child = w.first_child();
            while let Some(c) = child {
                child = c.next_sibling();
                stack.push(c);
            }
        }
        out
    };
    let rows: Vec<_> = (0..2)
        .map(|i| list.widget().row_at_index(i).unwrap())
        .collect();
    let first = labels(rows[0].upcast_ref());
    let second = labels(rows[1].upcast_ref());
    assert!(first.contains(&"Checked".to_string()) && !first.contains(&"Inconsistent".to_string()));
    assert!(
        second.contains(&"Unreviewed".to_string()) && second.contains(&"Inconsistent".to_string())
    );
    assert!(first.contains(&"Written by hand".to_string()));
}

/// The Score Origin dialog starts at its defaults and answers with the controls as set.
fn origin_dialog() {
    let dialog = OriginDialog::new(
        Path::new("/scores/etude.musicxml"),
        DeclaredProvenance::HandAuthored,
        ReviewStatus::Unreviewed,
        true,
    );
    let origin = dialog.provenance_buttons();
    let status = dialog.status_buttons();
    assert_eq!(origin.len(), 2);
    assert_eq!(status.len(), 3);
    assert!(origin[0].is_active() && !origin[1].is_active());
    assert!(status[0].is_active());
    assert_eq!(origin[1].label().unwrap(), "Publisher MusicXML");
    assert_eq!(
        dialog.answer("import"),
        OriginAnswer::Import {
            provenance: DeclaredProvenance::HandAuthored,
            review_status: ReviewStatus::Unreviewed
        }
    );

    origin[1].set_active(true);
    status[2].set_active(true);
    assert_eq!(
        dialog.answer("import"),
        OriginAnswer::Import {
            provenance: DeclaredProvenance::PublisherMusicXml,
            review_status: ReviewStatus::Corrected
        }
    );
    assert_eq!(dialog.answer("sidecar"), OriginAnswer::AddSidecar);
    assert_eq!(dialog.answer("cancel"), OriginAnswer::Cancel);
    assert!(dialog.dialog.has_response("sidecar"));
    assert_eq!(dialog.dialog.default_response().as_deref(), Some("import"));
    assert_eq!(dialog.dialog.close_response(), "cancel");

    let without = OriginDialog::new(
        Path::new("/scores/etude.musicxml"),
        DeclaredProvenance::PublisherMusicXml,
        ReviewStatus::Checked,
        false,
    );
    assert!(!without.dialog.has_response("sidecar"));
    assert!(without.provenance_buttons()[1].is_active());
    assert!(without.status_buttons()[1].is_active());
}

/// The Choose Part and Change Review Status dialogs answer only for their confirm response.
fn part_and_review_dialogs() {
    use hindsight_app::session::PartChoice;
    let parts = [
        PartChoice {
            id: "P1".into(),
            name: "Violin".into(),
        },
        PartChoice {
            id: "P2".into(),
            name: "Viola".into(),
        },
    ];
    let dialog = PartDialog::new(&parts);
    let buttons = dialog.buttons();
    assert!(buttons[0].is_active());
    assert_eq!(dialog.answer("import").as_deref(), Some("P1"));
    buttons[1].set_active(true);
    assert_eq!(dialog.answer("import").as_deref(), Some("P2"));
    assert_eq!(dialog.answer("cancel"), None);

    let review = ReviewDialog::new(ReviewStatus::Checked);
    let buttons = review.buttons();
    assert!(buttons[1].is_active());
    assert_eq!(review.answer("apply"), Some(ReviewStatus::Checked));
    buttons[2].set_active(true);
    assert_eq!(review.answer("apply"), Some(ReviewStatus::Corrected));
    assert_eq!(review.answer("cancel"), None);
}

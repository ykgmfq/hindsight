//! The session against a real engine, and the dialogs it feeds.

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use hindsight_app::present::import::{ImportState, PendingImport};
use hindsight_app::session::{ImportReply, Session};
use hindsight_core::{
    AnalysisState, EngineConfig, ErrorKind, ReviewStatus, ScoreId, TakeId, TakeState,
};
use libadwaita::prelude::*;

use crate::Test;
use crate::support::{self, TempDir, TestSession};
use crate::ui::dialogs::PartDialog;

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "session::import_loads_stages_or_reports_already_loaded",
            import_replies,
        ),
        Test::new("session::no_score_means_no_engine", no_score_no_engine),
        Test::new(
            "session::commit_swaps_the_engine_and_drops_the_old_score",
            commit_staged,
        ),
        Test::new(
            "session::discard_shuts_the_staged_engine_down",
            discard_staged,
        ),
        Test::new(
            "session::failed_import_and_cancelled_part_keep_the_loaded_score",
            failed_import_keeps_loaded,
        ),
        Test::new(
            "session::ear_training_belongs_to_the_session",
            ear_training_setting,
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
        Test::new("session::part_dialog", part_dialog),
    ]
}

/// Runs a future to completion on the default main context.
fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    glib::MainContext::default().block_on(future)
}

/// Imports a score fixture.
fn import(session: &Session, name: &str) -> ImportReply {
    let mut pending = PendingImport::new(support::score(name));
    pending.start();
    block_on(session.import(&mut pending))
}

/// The id of a score fixture imported without complaint.
fn imported(session: &Session, name: &str) -> ScoreId {
    match import(session, name) {
        ImportReply::Imported(s) => s.id,
        other => panic!("{name}: {other:?}"),
    }
}

/// The takes of a score, read from the engine.
fn takes_of(session: &Session, score: &ScoreId) -> Vec<hindsight_core::Take> {
    session.engine().unwrap().takes(score).unwrap()
}

/// The state of the take's newest analysis.
fn latest_state(session: &Session, take: &TakeId) -> Option<AnalysisState> {
    session
        .engine()
        .unwrap()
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

/// The private directories the engines of the session keep in its work directory.
fn engine_dirs(ts: &TestSession) -> usize {
    fs::read_dir(ts.work_dir()).unwrap().count()
}

/// The first import loads, the same file is already loaded, and a changed file with the same
/// title is staged without a name clash.
fn import_replies() {
    let ts = TestSession::new();
    let session = &ts.session;
    let mut pending = PendingImport::new(support::score("scale_g_major.musicxml"));
    pending.start();
    let first = match block_on(session.import(&mut pending)) {
        ImportReply::Imported(summary) => summary,
        other => panic!("{other:?}"),
    };
    assert_eq!(pending.state(), ImportState::Imported);
    assert_eq!(first.review_status, ReviewStatus::Unreviewed);
    assert_eq!(session.loaded().unwrap().id, first.id);

    let mut again = PendingImport::new(support::score("scale_g_major.musicxml"));
    again.start();
    assert_eq!(
        block_on(session.import(&mut again)),
        ImportReply::AlreadyLoaded
    );
    assert_eq!(again.state(), ImportState::AlreadyLoaded);
    assert_eq!(session.loaded().unwrap().id, first.id);
    assert_eq!(engine_dirs(&ts), 1, "the second engine is shut down");

    let ImportReply::Staged(edited) = import(session, "scale_g_major_edited.musicxml") else {
        panic!("a changed file is staged");
    };
    assert_eq!(edited.title, first.title);
    assert!(edited.warnings.iter().all(|w| w.code != "name_conflict"));
    assert_eq!(
        session.loaded().unwrap().id,
        first.id,
        "staging changes nothing"
    );
    assert_eq!(session.scores().unwrap().len(), 1);
}

/// While nothing is loaded there is no engine, and reads come back empty.
fn no_score_no_engine() {
    let ts = TestSession::new();
    let session = &ts.session;
    let err = session.engine().unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert!(session.loaded().is_none());
    assert!(session.scores().unwrap().is_empty());
    assert_eq!(engine_dirs(&ts), 0, "no engine, no work directory");
    assert!(session.commit_staged().is_none());

    imported(session, "scale_g_major.musicxml");
    assert!(session.engine().is_ok());
    assert_eq!(engine_dirs(&ts), 1);
}

/// Committing the staged score makes it the loaded one, shuts the old engine down and forgets
/// everything that belonged to the old score.
fn commit_staged() {
    let ts = TestSession::new();
    let session = &ts.session;
    let old_id = imported(session, "scale_g_major.musicxml");
    let old_engine = session.engine().unwrap();
    let take = session
        .add_takes(&old_id, &[support::media("scale_g_major.m4a")])
        .unwrap()
        .remove(0);
    assert!(support::wait_for(|| settled(session, &take.id)));
    assert!(support::wait_for(|| session.polling.borrow().is_none()));
    assert_eq!(session.report_records(&take.id).len(), 1);
    let before = session.generation();

    let ImportReply::Staged(new) = import(session, "bad_measure.musicxml") else {
        panic!("a different file is staged");
    };
    assert!(
        old_engine.takes(&old_id).is_ok(),
        "the old engine works until the commit"
    );
    assert_eq!(session.generation(), before);
    assert_eq!(engine_dirs(&ts), 2);

    let changes = Rc::new(Cell::new(0));
    let seen = changes.clone();
    session.connect_changed(move || seen.set(seen.get() + 1));
    assert_eq!(session.commit_staged().unwrap().id, new.id);
    assert_eq!(changes.get(), 1);
    assert_eq!(session.generation(), before + 1);
    assert_eq!(session.loaded().unwrap().id, new.id);
    assert_eq!(session.scores().unwrap().len(), 1);
    assert_eq!(engine_dirs(&ts), 1);

    let err = old_engine.takes(&old_id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Internal, "the old engine is shut down");
    assert!(session.engine().unwrap().take(&take.id).is_err());
    assert!(session.report_records(&take.id).is_empty());
    assert!(session.report_history.borrow().is_empty());
    assert!(session.attach_queue.borrow().is_empty());
    assert!(session.media_failure(&take.id).is_none());
    assert!(session.score(&old_id).is_err());
    assert!(
        session.commit_staged().is_none(),
        "nothing is staged any more"
    );

    // The first file is a new score again, without its takes.
    let ImportReply::Staged(back) = import(session, "scale_g_major.musicxml") else {
        panic!("staged");
    };
    assert_eq!(back.take_count, 0);
}

/// Discarding the staged score shuts its engine down and leaves the loaded score alone.
fn discard_staged() {
    let ts = TestSession::new();
    let session = &ts.session;
    let id = imported(session, "scale_g_major.musicxml");
    let before = session.generation();
    import(session, "bad_measure.musicxml");
    assert_eq!(engine_dirs(&ts), 2);

    session.discard_staged();
    assert_eq!(engine_dirs(&ts), 1);
    assert!(session.commit_staged().is_none());
    assert_eq!(session.loaded().unwrap().id, id);
    assert_eq!(session.generation(), before);

    // A later import replaces a score that was left staged.
    import(session, "bad_measure.musicxml");
    import(session, "scale_g_major_edited.musicxml");
    assert_eq!(engine_dirs(&ts), 2, "at most one staged engine");
}

/// A failed import and a cancelled Choose Part leave the loaded score and its takes as they were.
fn failed_import_keeps_loaded() {
    let ts = TestSession::new();
    let session = &ts.session;
    let id = imported(session, "scale_g_major.musicxml");
    let take = session
        .add_takes(&id, &[support::media("scale_g_major.m4a")])
        .unwrap()
        .remove(0);
    assert!(support::wait_for(|| settled(session, &take.id)));
    assert!(support::wait_for(|| session.polling.borrow().is_none()));
    let before = session.generation();

    let dir = TempDir::new("broken");
    let path = dir.path().join("broken.musicxml");
    fs::write(&path, "this is not xml").unwrap();
    let mut pending = PendingImport::new(&path);
    pending.start();
    assert!(matches!(
        block_on(session.import(&mut pending)),
        ImportReply::Failed(_)
    ));
    assert_eq!(engine_dirs(&ts), 1, "the new engine is shut down at once");

    let mut part = PendingImport::new(support::score("ambiguous_parts.musicxml"));
    part.start();
    assert!(matches!(
        block_on(session.import(&mut part)),
        ImportReply::NeedsPart(_)
    ));
    assert!(part.cancel());
    assert_eq!(engine_dirs(&ts), 1);

    assert_eq!(session.loaded().unwrap().id, id);
    assert_eq!(session.generation(), before);
    assert_eq!(takes_of(session, &id).len(), 1);
    assert_eq!(session.report_records(&take.id).len(), 1);
}

/// The setting is the player's: it is kept with no score and given to every new engine.
fn ear_training_setting() {
    let ts = TestSession::new();
    let session = &ts.session;
    assert!(!session.ear_training());
    session.set_ear_training(true).unwrap();
    assert!(session.ear_training());
    assert!(session.settings().ear_training_enabled);

    imported(session, "scale_g_major.musicxml");
    assert!(
        session
            .engine()
            .unwrap()
            .settings()
            .unwrap()
            .ear_training_enabled
    );

    session.set_ear_training(false).unwrap();
    assert!(
        !session
            .engine()
            .unwrap()
            .settings()
            .unwrap()
            .ear_training_enabled
    );
    import(session, "bad_measure.musicxml");
    session.set_ear_training(true).unwrap();
    session.commit_staged().unwrap();
    assert!(
        session
            .engine()
            .unwrap()
            .settings()
            .unwrap()
            .ear_training_enabled
    );
}

/// A score with ambiguous parts asks for one and imports once it is chosen.
fn import_part() {
    let ts = TestSession::new();
    let session = &ts.session;
    let mut pending = PendingImport::new(support::score("ambiguous_parts.musicxml"));
    pending.start();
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
    let mut pending = PendingImport::new(&path);
    pending.start();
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
    session.set_review_status(&id, ReviewStatus::Human).unwrap();
    assert_eq!(changes.get(), 1);
    assert_eq!(
        session.summary(&id).unwrap().review_status,
        ReviewStatus::Human
    );
    assert_eq!(
        session.score(&id).unwrap().summary.review_status,
        ReviewStatus::Human
    );

    session.disconnect_changed(handler);
    session.set_review_status(&id, ReviewStatus::Agent).unwrap();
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
        let analyses = session.engine().unwrap().analyses(&take.id).unwrap();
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
    let rejected = session.engine().unwrap().take(&take.id).unwrap();
    assert_eq!(rejected.state, TakeState::Receiving);
    assert!(rejected.last_media_error.is_some());
    assert!(session.polling.borrow().is_none());

    session.retry_media(&take.id, support::media("scale_g_major.m4a"));
    assert!(session.media_failure(&take.id).is_none());
    assert!(support::wait_for(|| settled(session, &take.id)));
    assert_eq!(
        session
            .engine()
            .unwrap()
            .take(&take.id)
            .unwrap()
            .label
            .as_deref(),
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
            .engine()
            .unwrap()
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
            .engine()
            .unwrap()
            .analyses(&take.id)
            .unwrap()
            .last()
            .is_some_and(|a| a.state == AnalysisState::Failed)
    }));
    assert!(support::wait_for(|| session.polling.borrow().is_none()));

    let failed = session
        .engine()
        .unwrap()
        .analyses(&take.id)
        .unwrap()
        .pop()
        .unwrap();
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
    session.set_ear_training(true).unwrap();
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

    session
        .engine()
        .unwrap()
        .set_rating(&take.id, "average")
        .unwrap();
    let report = session
        .take_report(&take.id)
        .unwrap()
        .expect("rated take shows its report");
    assert_eq!(report.take_id, take.id);
    assert_eq!(session.report_records(&take.id).len(), 1);
    assert_ne!(ErrorKind::RatingRequired, ErrorKind::NotFound);
}

/// The Choose Part dialog answers only for its confirm response.
fn part_dialog() {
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
}

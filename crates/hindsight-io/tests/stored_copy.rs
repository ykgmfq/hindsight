//! The stored copy is what every analysis reads.
//!
//! An unchanged copy re-analyses to the same digest.
//! A copy that vanished or changed ends the next analysis `failed` with `stored_copy_changed`,
//! and nothing already stored is touched.
mod support;

use hindsight_core::{AnalysisState, Engine, Take, TakeId};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use support::*;

/// An engine and a complete take of the scale fixture; the stored copy's path comes with it.
fn take_with_stored_copy() -> (Engine, TakeId, PathBuf) {
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    let done = engine
        .attach_file(&take.id, &media_fixture("scale_g_major.m4a"))
        .unwrap();
    let stored = PathBuf::from(done.media.unwrap().stored_path.unwrap());
    (engine, take.id, stored)
}

/// Run `change` on the stored copy with write permission, then make it read-only again.
fn edit_in_place(stored: &PathBuf, change: impl FnOnce(&std::fs::File)) {
    std::fs::set_permissions(stored, std::fs::Permissions::from_mode(0o600)).unwrap();
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(stored)
        .unwrap();
    change(&file);
    drop(file);
    std::fs::set_permissions(stored, std::fs::Permissions::from_mode(0o400)).unwrap();
}

/// A take without its list of analyses, which grows with every analysis.
fn take_json(engine: &Engine, id: &TakeId) -> serde_json::Value {
    let take: Take = engine.take(id).unwrap();
    let mut json = serde_json::to_value(take).unwrap();
    json.as_object_mut().unwrap().remove("analysis_ids");
    json
}

/// What must survive a failed analysis: the take, its media and every earlier analysis.
fn assert_nothing_stored_was_touched(
    engine: &Engine,
    id: &TakeId,
    tamper: impl FnOnce(&PathBuf),
    stored: &PathBuf,
) {
    let first = run_analysis(engine, id);
    assert_eq!(first.state, AnalysisState::Succeeded, "{:?}", first.error);
    let take_before = take_json(engine, id);
    let analysis_before = serde_json::to_string(&engine.analysis(&first.id).unwrap()).unwrap();

    tamper(stored);
    let second = run_analysis(engine, id);

    assert_eq!(second.state, AnalysisState::Failed);
    assert_eq!(second.error.as_ref().unwrap().code, "stored_copy_changed");
    assert!(second.outcome.is_none() && second.result.is_none() && second.result_digest.is_none());
    assert_eq!(take_json(engine, id), take_before, "the take and its media");
    assert_eq!(
        serde_json::to_string(&engine.analysis(&first.id).unwrap()).unwrap(),
        analysis_before,
        "the earlier analysis"
    );
    assert_eq!(
        engine.take(id).unwrap().analysis_ids,
        vec![first.id.clone(), second.id.clone()]
    );
}

#[test]
fn an_unchanged_copy_reanalyses_to_the_same_digest() {
    let (engine, take, _stored) = take_with_stored_copy();
    let first = run_analysis(&engine, &take);
    let second = run_analysis(&engine, &take);
    let third = run_analysis(&engine, &take);
    assert_eq!(first.state, AnalysisState::Succeeded);
    assert!(first.result_digest.is_some());
    assert_eq!(first.result_digest, second.result_digest);
    assert_eq!(first.result_digest, third.result_digest);
    assert_eq!(first.versions.decoder, second.versions.decoder);
}

#[test]
fn a_deleted_copy_fails_the_next_analysis_and_touches_nothing() {
    let (engine, take, stored) = take_with_stored_copy();
    assert_nothing_stored_was_touched(
        &engine,
        &take,
        |stored| std::fs::remove_file(stored).unwrap(),
        &stored,
    );
}

#[test]
fn a_truncated_copy_fails_the_next_analysis_and_touches_nothing() {
    let (engine, take, stored) = take_with_stored_copy();
    assert_nothing_stored_was_touched(
        &engine,
        &take,
        |stored| {
            edit_in_place(stored, |f| {
                f.set_len(f.metadata().unwrap().len() / 2).unwrap()
            })
        },
        &stored,
    );
}

#[test]
fn an_altered_copy_of_the_same_size_fails_the_next_analysis_and_touches_nothing() {
    let (engine, take, stored) = take_with_stored_copy();
    assert_nothing_stored_was_touched(&engine, &take, flip_a_byte, &stored);
}

/// Change one byte in the middle without changing size or mode.
fn flip_a_byte(stored: &PathBuf) {
    use std::os::unix::fs::FileExt;
    edit_in_place(stored, |f| {
        let at = f.metadata().unwrap().len() / 2;
        let mut byte = [0u8];
        f.read_exact_at(&mut byte, at).unwrap();
        f.write_all_at(&[byte[0] ^ 0xff], at).unwrap();
    });
}

#[test]
fn the_first_open_checks_cheaply_and_later_opens_check_the_content() {
    let (engine, take, stored) = take_with_stored_copy();
    // The size and the mode are unchanged, so the cheap check of the first open lets it through.
    flip_a_byte(&stored);
    let first = run_analysis(&engine, &take);
    assert_eq!(first.state, AnalysisState::Succeeded, "{:?}", first.error);
    // The second open re-hashes the file and sees the difference.
    let second = run_analysis(&engine, &take);
    assert_eq!(second.state, AnalysisState::Failed);
    assert_eq!(second.error.unwrap().code, "stored_copy_changed");
}

#[test]
fn a_copy_that_lost_its_permissions_is_noticed_on_the_first_open() {
    let (engine, take, stored) = take_with_stored_copy();
    std::fs::set_permissions(&stored, std::fs::Permissions::from_mode(0o600)).unwrap();
    let a = run_analysis(&engine, &take);
    assert_eq!(a.state, AnalysisState::Failed);
    assert_eq!(a.error.unwrap().code, "stored_copy_changed");
}

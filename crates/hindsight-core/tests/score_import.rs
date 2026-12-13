//! US1: importing scores, error kinds, review status
//! and the read-only guarantee (FR-008).
mod support;

use hindsight_core::*;
use std::path::PathBuf;
use support::*;

/// Unwrap the error of `r`, asserting its kind.
fn expect_err<T: std::fmt::Debug>(r: hindsight_core::Result<T>, kind: ErrorKind) -> Error {
    match r {
        Ok(v) => panic!("expected {kind:?}, got Ok({v:?})"),
        Err(e) => {
            assert_eq!(e.kind, kind, "{e}");
            e
        }
    }
}

#[test]
fn scenario_1_1_hand_authored_score_is_stored_and_listed() {
    let engine = test_engine();
    let path = score_fixture("scale_g_major.musicxml");
    let summary = import_hand(&engine, "scale_g_major.musicxml");
    assert_eq!(summary.title, "G Major Scale");
    assert_eq!(summary.provenance.kind, ProvenanceKind::HandAuthored);
    assert!(summary.provenance.off_machine_uses.is_empty());
    assert_eq!(summary.review_status, ReviewStatus::Unreviewed);
    assert_eq!(summary.review_history.len(), 1);
    assert_eq!(summary.review_history[0].status, ReviewStatus::Unreviewed);
    assert_eq!(summary.part.id, "P1");
    assert_eq!(summary.part.name, "Cello");
    assert_eq!(summary.measure_count, 16);
    assert_eq!(summary.note_count, 64);
    assert_eq!(summary.section_count, 1);
    assert_eq!(summary.take_count, 0);
    assert!(summary.consistency.consistent && summary.consistency.issues.is_empty());
    assert_eq!(summary.source.format, SourceFormat::Musicxml);
    assert_eq!(summary.source.sha256, sha256_file(&path));
    assert_eq!(
        summary.source.size_bytes,
        std::fs::metadata(&path).unwrap().len()
    );
    assert_eq!(summary.source.path, path.display().to_string());
    assert!(!summary.source.sidecar_detected && summary.source.sidecar_path.is_none());

    let listed = engine.scores().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, summary.id);
    let full = engine.score(&summary.id, Include::ALL).unwrap();
    assert_eq!(full.measures.as_ref().unwrap().len(), 16);
    assert_eq!(full.notes.as_ref().unwrap().len(), 64);
    assert!(full.unfolded.is_some() && full.sections.is_some());
    let bare = engine.score(&summary.id, Include::NONE).unwrap();
    assert!(
        bare.measures.is_none()
            && bare.notes.is_none()
            && bare.unfolded.is_none()
            && bare.sections.is_none()
    );

    assert_serialises_valid("ScoreSummary", &summary);
    assert_serialises_valid("Score", &full);
    assert_serialises_valid("Score", &bare);
}

#[test]
fn scenario_1_2_inconsistent_score_is_imported_and_flagged() {
    let engine = test_engine();
    let s = import_hand(&engine, "bad_measure.musicxml");
    assert!(!s.consistency.consistent);
    assert_eq!(s.consistency.issues.len(), 1);
    let issue = &s.consistency.issues[0];
    assert_eq!(issue.measure_number, "5");
    assert_eq!(issue.measure_index, 4);
    assert_eq!(issue.voice, "1");
    assert_eq!(issue.kind, IssueKind::Overfull);
    assert_eq!(issue.expected_length, Rational::new(4, 1));
    assert_eq!(issue.actual_length, Rational::new(5, 1));
    assert_serialises_valid("ScoreSummary", &s);
}

#[test]
fn scenario_1_3_omr_sidecar_is_detected_and_score_starts_unreviewed() {
    let engine = test_engine();
    let s = engine
        .import_score(ImportScore::new(score_fixture("omr_piece.mxl")))
        .unwrap();
    assert!(s.source.sidecar_detected);
    assert!(
        s.source
            .sidecar_path
            .as_deref()
            .unwrap()
            .ends_with("omr_piece.omr.json")
    );
    assert_eq!(s.source.format, SourceFormat::Mxl);
    assert_eq!(s.provenance.kind, ProvenanceKind::Omr);
    assert_eq!(s.provenance.omr_tool.as_deref(), Some("Audiveris"));
    assert_eq!(s.provenance.omr_tool_version.as_deref(), Some("5.4.1"));
    assert_eq!(s.provenance.source_pdf.as_deref(), Some("omr_piece.pdf"));
    assert!(s.provenance.converted_at.is_some());
    assert_eq!(
        s.provenance.sidecar_review_status,
        Some(ReviewStatus::Checked)
    );
    // The sidecar says "checked" but an OMR score always starts unreviewed (FR-004).
    assert_eq!(s.review_status, ReviewStatus::Unreviewed);
    assert_eq!(s.title, "OMR Etude");
    assert_eq!(s.measure_count, 8);
    assert_serialises_valid("ScoreSummary", &s);
}

#[test]
fn omr_ignores_a_declared_review_status_and_detection_can_be_switched_off() {
    let engine = test_engine();
    let mut req = ImportScore::new(score_fixture("omr_piece.mxl"));
    req.review_status = Some(ReviewStatus::Checked);
    let s = engine.import_score(req).unwrap();
    assert_eq!(s.review_status, ReviewStatus::Unreviewed);

    let engine = test_engine();
    let mut req = ImportScore::new(score_fixture("omr_piece.mxl"));
    req.detect_sidecar = false;
    let e = expect_err(engine.import_score(req), ErrorKind::InvalidArgument);
    assert!(e.message.contains("provenance"), "{e}");
    let mut req = ImportScore::new(score_fixture("omr_piece.mxl"));
    req.detect_sidecar = false;
    req.provenance = Some(DeclaredProvenance::PublisherMusicXml);
    req.review_status = Some(ReviewStatus::Corrected);
    let s = engine.import_score(req).unwrap();
    assert!(!s.source.sidecar_detected);
    assert_eq!(s.provenance.kind, ProvenanceKind::PublisherMusicxml);
    assert_eq!(s.review_status, ReviewStatus::Corrected);
}

#[test]
fn scenario_1_5_duplicates_and_name_conflicts() {
    let engine = test_engine();
    let first = import_hand(&engine, "scale_g_major.musicxml");
    let mut req = ImportScore::new(score_fixture("scale_g_major.musicxml"));
    req.provenance = Some(DeclaredProvenance::HandAuthored);
    let e = expect_err(engine.import_score(req), ErrorKind::DuplicateScore);
    assert_eq!(e.detail["existing_score_id"], serde_json::json!(first.id));
    assert_eq!(engine.scores().unwrap().len(), 1);

    let second = import_hand(&engine, "scale_g_major_edited.musicxml");
    assert_ne!(second.id, first.id);
    assert_eq!(second.title, first.title);
    assert!(
        second.warnings.iter().any(|w| w.code == "name_conflict"),
        "{:?}",
        second.warnings
    );
    let first_again = engine
        .scores()
        .unwrap()
        .into_iter()
        .find(|s| s.id == first.id)
        .unwrap();
    assert!(first_again.warnings.is_empty(), "nothing is overwritten");
    assert_eq!(engine.scores().unwrap().len(), 2);
}

#[test]
fn invalid_paths_are_refused_with_specific_messages() {
    let engine = test_engine();
    let mut req = ImportScore::new("relative/score.musicxml");
    req.provenance = Some(DeclaredProvenance::HandAuthored);
    let e = expect_err(engine.import_score(req), ErrorKind::InvalidPath);
    assert!(e.message.contains("absolute"));

    let mut req = ImportScore::new(score_fixture("no_such_file.musicxml"));
    req.provenance = Some(DeclaredProvenance::HandAuthored);
    let e = expect_err(engine.import_score(req), ErrorKind::InvalidPath);
    assert!(e.message.contains("no_such_file"));

    let mut req = ImportScore::new(fixtures_dir());
    req.provenance = Some(DeclaredProvenance::HandAuthored);
    expect_err(engine.import_score(req), ErrorKind::InvalidPath);

    let mut req = ImportScore::new(score_fixture("scale_g_major.musicxml"));
    req.provenance = Some(DeclaredProvenance::HandAuthored);
    req.sidecar_path = Some(PathBuf::from("rel.omr.json"));
    expect_err(engine.import_score(req), ErrorKind::InvalidPath);
}

#[test]
fn invalid_scores_are_refused() {
    let engine = test_engine();
    let dir = tempfile::tempdir().unwrap();
    let cases: Vec<(&str, &[u8])> = vec![
        ("notxml.musicxml", b"this is not xml at all"),
        (
            "wrongroot.musicxml",
            b"<?xml version=\"1.0\"?><html><body/></html>",
        ),
        (
            "timewise.musicxml",
            b"<?xml version=\"1.0\"?><score-timewise/>",
        ),
        ("broken.mxl", b"PK this is not a zip file"),
        ("empty.xml", b""),
    ];
    for (name, bytes) in cases {
        let p = dir.path().join(name);
        std::fs::write(&p, bytes).unwrap();
        let mut req = ImportScore::new(&p);
        req.provenance = Some(DeclaredProvenance::HandAuthored);
        let e = expect_err(engine.import_score(req), ErrorKind::InvalidScore);
        assert!(e.message.contains(name), "message names the file: {e}");
    }
    assert!(engine.scores().unwrap().is_empty());
}

#[test]
fn invalid_sidecar_names_the_offending_property() {
    let engine = test_engine();
    let mut req = ImportScore::new(score_fixture("omr_piece.mxl"));
    req.sidecar_path = Some(score_fixture("omr_bad.omr.json"));
    let e = expect_err(engine.import_score(req), ErrorKind::InvalidSidecar);
    assert!(e.message.contains("tool_version"), "{e}");
    assert!(engine.scores().unwrap().is_empty());

    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("junk.omr.json");
    std::fs::write(&p, b"{ not json").unwrap();
    let mut req = ImportScore::new(score_fixture("omr_piece.mxl"));
    req.sidecar_path = Some(p);
    expect_err(engine.import_score(req), ErrorKind::InvalidSidecar);
}

#[test]
fn part_selection_prefers_the_cello_and_asks_when_unsure() {
    let engine = test_engine();
    let s = import_hand(&engine, "multipart.musicxml");
    assert_eq!(s.part.id, "P2");
    assert_eq!(s.part.name, "Violoncello");
    assert_eq!(s.note_count, 8, "only the cello part is read");

    let mut req = ImportScore::new(score_fixture("ambiguous_parts.musicxml"));
    req.provenance = Some(DeclaredProvenance::HandAuthored);
    let e = expect_err(engine.import_score(req.clone()), ErrorKind::AmbiguousPart);
    assert!(e.message.contains("part_id"), "{e}");
    req.part_id = Some("P2".into());
    let s = engine.import_score(req).unwrap();
    assert_eq!(s.part.id, "P2");

    let mut req = ImportScore::new(score_fixture("ambiguous_parts.musicxml"));
    req.provenance = Some(DeclaredProvenance::HandAuthored);
    req.part_id = Some("P9".into());
    let engine2 = test_engine();
    expect_err(engine2.import_score(req), ErrorKind::InvalidArgument);
}

#[test]
fn review_status_changes_are_appended_to_the_history() {
    let engine = test_engine();
    let s = import_hand(&engine, "scale_g_major.musicxml");
    let s2 = engine
        .set_review_status(&s.id, ReviewStatus::Checked)
        .unwrap();
    assert_eq!(s2.review_status, ReviewStatus::Checked);
    let s3 = engine
        .set_review_status(&s.id, ReviewStatus::Corrected)
        .unwrap();
    let statuses: Vec<_> = s3.review_history.iter().map(|h| h.status).collect();
    assert_eq!(
        statuses,
        [
            ReviewStatus::Unreviewed,
            ReviewStatus::Checked,
            ReviewStatus::Corrected
        ]
    );
    assert!(
        s3.review_history
            .windows(2)
            .all(|w| w[0].changed_at <= w[1].changed_at)
    );
    assert_eq!(
        engine.scores().unwrap()[0].review_status,
        ReviewStatus::Corrected
    );
    let unknown: ScoreId = "scr_00000000000000000000000000000000".parse().unwrap();
    expect_err(
        engine.set_review_status(&unknown, ReviewStatus::Checked),
        ErrorKind::NotFound,
    );
    expect_err(engine.score(&unknown, Include::ALL), ErrorKind::NotFound);
}

#[test]
fn fr_008_user_files_are_read_only_and_untouched() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let score = dir.path().join("omr_piece.mxl");
    let sidecar = dir.path().join("omr_piece.omr.json");
    std::fs::copy(score_fixture("omr_piece.mxl"), &score).unwrap();
    std::fs::copy(score_fixture("omr_piece.omr.json"), &sidecar).unwrap();
    let snapshot = |p: &std::path::Path| {
        let m = std::fs::metadata(p).unwrap();
        (
            std::fs::read(p).unwrap(),
            m.modified().unwrap(),
            m.permissions().mode(),
        )
    };
    let before = (snapshot(&score), snapshot(&sidecar));
    let entries_before: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    // A read-only directory and read-only files: import must still work.
    for p in [&score, &sidecar] {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o444)).unwrap();
    }
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
    let engine = test_engine();
    let result = engine.import_score(ImportScore::new(&score));
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    let s = result.unwrap();
    assert!(s.source.sidecar_detected);
    let after = (snapshot(&score), snapshot(&sidecar));
    assert_eq!(before.0.0, after.0.0);
    assert_eq!(before.0.1, after.0.1, "modification time of the score");
    assert_eq!(before.1.0, after.1.0);
    assert_eq!(before.1.1, after.1.1, "modification time of the sidecar");
    let entries_after: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        entries_before.len(),
        entries_after.len(),
        "no files created next to the score"
    );
}

#[test]
fn engine_is_usable_from_several_threads_during_import() {
    let engine = test_engine();
    let handles: Vec<_> = [
        "scale_g_major.musicxml",
        "bad_measure.musicxml",
        "multipart.musicxml",
    ]
    .into_iter()
    .map(|name| {
        let e = engine.clone();
        std::thread::spawn(move || import_hand(&e, name))
    })
    .collect();
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(engine.scores().unwrap().len(), 3);
}

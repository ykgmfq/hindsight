//! End-to-end tests of the `hindsight` binary (SC-001). Output is one JSON document on stdout,
//! and it validates against the schema.
mod common;

use common::*;

#[test]
fn info_prints_system_info() {
    let out = bin().args(["info", "--pretty"]).output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = stdout_json(&out);
    assert_valid("SystemInfo", &v);
    assert_eq!(v["reference"]["id"], "melodic-pythagorean-a");
    assert_eq!(v["api_version"], "1.0.0");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("\n  "),
        "--pretty indents"
    );
}

#[test]
fn score_prints_the_structure_with_hand_authored_provenance() {
    let out = bin()
        .arg("score")
        .arg(score_fixture("scale_g_major.musicxml"))
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = stdout_json(&out);
    assert_valid("Score", &v);
    assert_eq!(v["provenance"]["kind"], "hand_authored");
    assert_eq!(v["review_status"], "unreviewed");
    assert_eq!(v["consistency"]["consistent"], true);
    assert_eq!(v["measures"].as_array().unwrap().len(), 16);
    assert_eq!(v["sections"][0]["label"], "Whole piece");
}

#[test]
fn score_reports_an_inconsistent_score_without_failing() {
    let out = bin()
        .arg("score")
        .arg(score_fixture("bad_measure.musicxml"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v = stdout_json(&out);
    assert_valid("Score", &v);
    assert_eq!(v["consistency"]["consistent"], false);
    assert_eq!(v["consistency"]["issues"][0]["measure_number"], "5");
}

#[test]
fn score_uses_a_sidecar_next_to_the_score() {
    let out = bin()
        .arg("score")
        .arg(score_fixture("omr_piece.mxl"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v = stdout_json(&out);
    assert_eq!(v["provenance"]["kind"], "omr");
    assert_eq!(v["provenance"]["omr_tool"], "Audiveris");
    assert_eq!(v["review_status"], "unreviewed");
    assert_eq!(v["source"]["sidecar_detected"], true);
}

#[test]
fn relative_paths_are_accepted() {
    let rel =
        std::path::PathBuf::from("../hindsight-core/tests/fixtures/scores/scale_g_major.musicxml");
    let out = bin()
        .arg("score")
        .arg(rel)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn a_failed_import_prints_the_error_and_exits_1() {
    let out = bin()
        .arg("score")
        .arg(score_fixture("does_not_exist.musicxml"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v = stdout_json(&out);
    assert_valid("Error", &v);
    assert_eq!(v["reason"], "invalid_path");

    let out = bin()
        .arg("score")
        .arg(score_fixture("ambiguous_parts.musicxml"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(stdout_json(&out)["reason"], "ambiguous_part");
    let out = bin()
        .arg("score")
        .arg(score_fixture("ambiguous_parts.musicxml"))
        .args(["--part", "P2"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn usage_errors_exit_2() {
    let out = bin().output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = bin().args(["score", "--no-such-flag"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = bin()
        .args(["score", "x.xml", "--provenance", "bogus"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

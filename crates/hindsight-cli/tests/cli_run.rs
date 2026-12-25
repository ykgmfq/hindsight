//! End-to-end tests of the `hindsight` binary. Output is one JSON document on stdout, and it validates against the schema.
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
    assert_valid("CliSystemInfo", &v);
    assert_eq!(v["reference"]["id"], "melodic-pythagorean-a");
    assert_eq!(v["api_version"], "3.1.0");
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
    assert_eq!(v["review_status"], "none");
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
fn score_with_notation_prints_score_and_notation_and_the_bare_output_is_unchanged() {
    let path = score_fixture("scale_g_major.musicxml");
    let bare = bin().arg("score").arg(&path).output().unwrap();
    let with = bin()
        .arg("score")
        .arg(&path)
        .arg("--notation")
        .output()
        .unwrap();
    for out in [&bare, &with] {
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let bare = stdout_json(&bare);
    assert_valid("Score", &bare);
    assert!(bare.get("notation").is_none() && bare.get("score").is_none());
    let both = stdout_json(&with);
    assert_valid("ScoreWithNotation", &both);
    let mut keys: Vec<_> = both.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["notation", "score"]);
    // Score ids are fresh per invocation, so everything else must be equal.
    let (mut a, mut b) = (both["score"].clone(), bare.clone());
    for v in [&mut a, &mut b] {
        v["id"] = serde_json::Value::Null;
        v["imported_at"] = serde_json::Value::Null;
        v["review_history"] = serde_json::Value::Null;
    }
    assert_eq!(a, b);
    assert_eq!(both["notation"]["score_id"], both["score"]["id"]);
    assert_eq!(
        both["notation"]["measures"].as_array().unwrap().len(),
        both["score"]["measures"].as_array().unwrap().len()
    );
    assert_eq!(
        both["notation"]["measures"][0]["attributes"]["clef"]["sign"],
        "F"
    );
}

#[test]
fn score_with_notation_still_prints_notation_for_an_inconsistent_score() {
    let out = bin()
        .arg("score")
        .arg(score_fixture("bad_measure.musicxml"))
        .arg("--notation")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v = stdout_json(&out);
    assert_valid("ScoreWithNotation", &v);
    assert_eq!(v["score"]["consistency"]["consistent"], false);
    assert!(!v["notation"]["measures"].as_array().unwrap().is_empty());
}

#[test]
fn verify_exits_by_whether_the_score_holds_up() {
    for (name, code) in [("omr_piece.mxl", 0), ("bad_measure.musicxml", 1)] {
        let out = bin()
            .arg("verify")
            .arg(score_fixture(name))
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{name}");
        let v = stdout_json(&out);
        assert_eq!(v["consistency"]["consistent"], code == 0, "{name}");
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            said.contains("measure 5 (voice 1) is too long: 5 quarter notes"),
            code == 1,
            "{name}: {said}"
        );
    }
}

#[test]
fn score_reads_the_omr_fields_of_the_score() {
    let out = bin()
        .arg("score")
        .arg(score_fixture("omr_piece.mxl"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v = stdout_json(&out);
    assert_eq!(v["provenance"]["kind"], "omr");
    assert_eq!(v["provenance"]["omr_tool"], "Audiveris");
    assert_eq!(v["review_status"], "agent");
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

// ----- `hindsight run` end to end ----------------------------------------------------------------

use std::process::Output;

const STAGES: [&str; 7] = [
    "queued",
    "decoding",
    "pitch",
    "onsets",
    "aligning",
    "reporting",
    "done",
];

/// A `hindsight run` command for the scale score, ready for more arguments.
fn run_cmd() -> std::process::Command {
    let mut cmd = bin();
    cmd.arg("run")
        .arg("--score")
        .arg(score_fixture("scale_g_major.musicxml"));
    cmd
}

/// The captured stderr as text.
fn stderr_text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Every stderr line is `take <n> <stage> <fraction>`: a stage name and a fraction, nothing else.
/// Returns the take numbers that have progress lines.
fn assert_progress_lines(stderr: &str) -> Vec<usize> {
    let mut takes = Vec::new();
    for line in stderr.lines() {
        let parts: Vec<&str> = line.split(' ').collect();
        assert_eq!(parts.len(), 4, "unexpected stderr line: {line:?}");
        assert_eq!(parts[0], "take", "{line:?}");
        let n: usize = parts[1].parse().unwrap_or_else(|_| panic!("{line:?}"));
        assert!(STAGES.contains(&parts[2]), "not a stage name: {line:?}");
        let fraction: f64 = parts[3].parse().unwrap_or_else(|_| panic!("{line:?}"));
        assert!((0.0..=1.0).contains(&fraction), "{line:?}");
        assert_eq!(parts[3].len(), 4, "two decimals expected: {line:?}");
        if !takes.contains(&n) {
            takes.push(n);
        }
    }
    takes
}

#[test]
fn run_analyses_every_take_and_builds_the_aggregate() {
    let out = run_cmd()
        .arg("--take")
        .arg(media_fixture("scale_g_major.m4a"))
        .arg("--take")
        .arg(media_fixture("scale_g_major_restart.webm"))
        .args(["--label", "clean", "--label", "restart", "--pretty"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr_text(&out));
    let v = stdout_json(&out);
    assert_valid("RunOutput", &v);

    assert_eq!(v["api_version"], "3.1.0");
    assert!(v["error"].is_null());
    assert_eq!(v["score"]["title"], "G Major Scale");
    assert_eq!(v["score"]["take_count"], 2);
    let takes = v["takes"].as_array().unwrap();
    assert_eq!(takes.len(), 2);
    for (t, label) in takes.iter().zip(["clean", "restart"]) {
        assert!(t["error"].is_null(), "{t}");
        assert_eq!(t["take"]["label"], label);
        assert_eq!(t["take"]["state"], "analysed");
        assert_eq!(t["analysis"]["state"], "succeeded");
        assert_eq!(t["report"]["kind"], "take");
        assert_eq!(t["report"]["outcome"], "analysed");
        assert_eq!(t["report"]["analysis_id"], t["analysis"]["id"]);
        assert_eq!(t["report"]["score_review_status"], "none");
        assert!(t["report"]["unreviewed_notice"].is_string());
        assert_eq!(t["report"]["reference"]["id"], "melodic-pythagorean-a");
    }
    let aggregate = &v["aggregate"];
    assert_eq!(aggregate["kind"], "aggregate");
    assert_eq!(aggregate["takes_total"], 2);
    assert_eq!(aggregate["included"].as_array().unwrap().len(), 2);
    assert_eq!(aggregate["excluded"]["not_analysed"], 0);

    // Progress goes to stderr, for both takes, and holds nothing but stage and fraction.
    let stderr = stderr_text(&out);
    assert_eq!(assert_progress_lines(&stderr), vec![1, 2]);
    assert!(stderr.lines().any(|l| l == "take 1 done 1.00"));
    assert!(stderr.lines().any(|l| l == "take 2 done 1.00"));
    assert!(
        !String::from_utf8_lossy(&out.stdout).contains("take 1 done"),
        "progress must not reach stdout"
    );
}

#[test]
fn run_on_the_restart_take_itemises_jumps_missed_and_extra() {
    let out = run_cmd()
        .arg("--take")
        .arg(media_fixture("scale_g_major_restart.webm"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr_text(&out));
    let v = stdout_json(&out);
    assert_valid("RunOutput", &v);
    let report = &v["takes"][0]["report"];
    let jumps = report["jumps"].as_array().expect("jumps");
    assert_eq!(jumps.len(), 1, "{jumps:?}");
    assert_eq!(jumps[0]["kind"], "restart");
    assert_eq!(jumps[0]["from_measure_number"], "9");
    assert_eq!(jumps[0]["to_measure_number"], "9");
    let missed = report["missed"].as_array().expect("missed");
    let extra = report["extra"].as_array().expect("extra");
    assert_eq!(
        missed.len() as u64,
        report["counts"]["missed"].as_u64().unwrap()
    );
    assert_eq!(
        extra.len() as u64,
        report["counts"]["extra"].as_u64().unwrap()
    );
    let attempts: Vec<u64> = report["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["attempt"].as_u64().unwrap())
        .collect();
    assert_eq!(attempts.iter().filter(|a| **a == 2).count(), 2);
    assert!(attempts.iter().all(|a| (1..=2).contains(a)));
}

#[test]
fn run_without_aggregate_leaves_it_null() {
    let out = run_cmd()
        .arg("--take")
        .arg(media_fixture("scale_g_major.m4a"))
        .arg("--no-aggregate")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr_text(&out));
    let v = stdout_json(&out);
    assert_valid("RunOutput", &v);
    assert!(v["aggregate"].is_null());
    assert!(v["takes"][0]["report"].is_object());
    assert!(v["takes"][0]["take"]["label"].is_null());
}

#[test]
fn a_bad_take_path_is_that_takes_error_and_the_rest_completes() {
    let bad = media_fixture("does_not_exist.m4a");
    let out = run_cmd()
        .arg("--take")
        .arg(media_fixture("scale_g_major.m4a"))
        .arg("--take")
        .arg(&bad)
        .arg("--take")
        .arg(media_fixture("not_audio.flac"))
        .arg("--take")
        .arg(media_fixture("scale_g_major_restart.webm"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr_text(&out));
    let v = stdout_json(&out);
    assert_valid("RunOutput", &v);
    assert!(v["error"].is_null(), "per-take errors are not score-level");

    let takes = v["takes"].as_array().unwrap();
    assert_eq!(takes.len(), 4);
    for i in [0, 3] {
        assert!(takes[i]["error"].is_null(), "{}", takes[i]);
        assert!(takes[i]["report"].is_object());
    }
    // A path that does not exist, and a file that is not audio: each is that take's error. The
    // take stays `receiving`, with no analysis and no report.
    for (i, reason) in [(1, "invalid_path"), (2, "undecodable_media")] {
        assert_eq!(takes[i]["error"]["reason"], reason, "{}", takes[i]);
        assert_eq!(takes[i]["take"]["state"], "receiving");
        assert!(takes[i]["take"]["media"].is_null());
        assert!(takes[i]["analysis"].is_null());
        assert!(takes[i]["report"].is_null());
    }
    assert_eq!(takes[2]["take"]["last_media_error"], "undecodable_media");
    assert!(
        takes[1]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("does_not_exist.m4a")
    );

    // The aggregate covers the two good takes and counts the others as not analysed.
    assert_eq!(v["aggregate"]["takes_total"], 4);
    assert_eq!(v["aggregate"]["included"].as_array().unwrap().len(), 2);
    assert_eq!(v["aggregate"]["excluded"]["not_analysed"], 2);

    // The silence rule: no progress line for a take whose media never became complete.
    assert_eq!(assert_progress_lines(&stderr_text(&out)), vec![1, 4]);
}

#[test]
fn run_on_an_inconsistent_score_exits_1_with_the_error_and_no_takes() {
    let out = bin()
        .arg("run")
        .arg("--score")
        .arg(score_fixture("bad_measure.musicxml"))
        .arg("--take")
        .arg(media_fixture("scale_g_major.m4a"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v = stdout_json(&out);
    assert_valid("RunOutput", &v);
    assert_eq!(v["error"]["reason"], "score_inconsistent");
    assert_eq!(v["score"]["consistency"]["consistent"], false);
    assert!(v["takes"].as_array().unwrap().is_empty());
    assert!(v["aggregate"].is_null());
    assert_eq!(stderr_text(&out), "", "nothing was analysed");
}

#[test]
fn run_with_an_unreadable_score_exits_1() {
    let out = bin()
        .arg("run")
        .arg("--score")
        .arg(score_fixture("does_not_exist.musicxml"))
        .arg("--take")
        .arg(media_fixture("scale_g_major.m4a"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v = stdout_json(&out);
    assert_valid("RunOutput", &v);
    assert_eq!(v["error"]["reason"], "invalid_path");
    assert!(v["score"].is_null());
    assert!(v["takes"].as_array().unwrap().is_empty());
}

#[test]
fn run_usage_errors_exit_2() {
    // No take.
    let out = run_cmd().output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    // No score.
    let out = bin()
        .arg("run")
        .arg("--take")
        .arg(media_fixture("scale_g_major.m4a"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    // More labels than takes.
    let out = run_cmd()
        .arg("--take")
        .arg(media_fixture("scale_g_major.m4a"))
        .args(["--label", "a", "--label", "b"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

// ----- ear training ------------------------------------------------------------------------------

#[test]
fn run_with_ear_training_returns_the_rating_in_the_report() {
    let out = run_cmd()
        .arg("--ear-training")
        .arg("--take")
        .arg(media_fixture("scale_g_major.m4a"))
        .arg("--take")
        .arg(media_fixture("scale_g_major_restart.webm"))
        .args(["--rating", "poor", "--rating", "above_average"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr_text(&out));
    let v = stdout_json(&out);
    assert_valid("RunOutput", &v);
    assert!(v["error"].is_null());
    for (t, rating) in v["takes"]
        .as_array()
        .unwrap()
        .iter()
        .zip(["poor", "above_average"])
    {
        assert!(t["error"].is_null(), "{t}");
        assert_eq!(t["report"]["rating"]["value"], rating);
        assert_eq!(t["report"]["rating"]["locked"], true);
        assert_eq!(t["take"]["rating"]["value"], rating);
    }
    assert_eq!(v["aggregate"]["included"].as_array().unwrap().len(), 2);
    assert_eq!(v["aggregate"]["excluded"]["unrated"], 0);
}

#[test]
fn run_with_ear_training_and_a_missing_rating_withholds_that_takes_report() {
    // One rating for two takes: the first take gets it, the second has none.
    let out = run_cmd()
        .arg("--ear-training")
        .arg("--take")
        .arg(media_fixture("scale_g_major.m4a"))
        .arg("--take")
        .arg(media_fixture("scale_g_major_restart.webm"))
        .args(["--rating", "average"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr_text(&out));
    let v = stdout_json(&out);
    assert_valid("RunOutput", &v);
    assert!(
        v["error"].is_null(),
        "a missing rating is that take's error"
    );
    let takes = v["takes"].as_array().unwrap();
    assert_eq!(takes[0]["report"]["rating"]["value"], "average");
    assert!(takes[0]["error"].is_null());
    assert!(takes[1]["report"].is_null());
    assert_eq!(takes[1]["error"]["reason"], "rating_required");
    let message = takes[1]["error"]["message"].as_str().unwrap();
    for allowed in ["poor", "average", "above_average"] {
        assert!(message.contains(allowed), "{message}");
    }
    // The analysis itself finished, and the unrated take is left out of the aggregate.
    assert_eq!(takes[1]["analysis"]["state"], "succeeded");
    assert_eq!(v["aggregate"]["included"].as_array().unwrap().len(), 1);
    assert_eq!(v["aggregate"]["excluded"]["unrated"], 1);
}

#[test]
fn run_without_ear_training_reports_have_no_rating() {
    let out = run_cmd()
        .arg("--take")
        .arg(media_fixture("scale_g_major.m4a"))
        .args(["--rating", "average"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr_text(&out));
    let v = stdout_json(&out);
    assert_valid("RunOutput", &v);
    assert!(v["takes"][0]["report"]["rating"].is_null());
    assert_eq!(v["takes"][0]["take"]["rating"]["locked"], false);
}

#[test]
fn run_rating_usage_errors_exit_2() {
    let out = run_cmd()
        .arg("--take")
        .arg(media_fixture("scale_g_major.m4a"))
        .args(["--rating", "great"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("above_average"));
    let out = run_cmd()
        .arg("--take")
        .arg(media_fixture("scale_g_major.m4a"))
        .args(["--rating", "poor", "--rating", "average"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

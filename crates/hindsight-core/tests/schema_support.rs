//! Checks that the test support itself works (schema compile and a round trip).
mod support;
use support::*;

#[test]
fn schema_compiles_and_validates_basic_types() {
    let engine = test_engine();
    assert_serialises_valid("SystemInfo", &engine.info());
    assert_serialises_valid("Settings", &engine.settings().unwrap());
    let bad = serde_json::json!({"ear_training_enabled": "yes"});
    let r = std::panic::catch_unwind(|| assert_valid("Settings", &bad));
    assert!(r.is_err(), "an invalid value must be rejected");
}

#[test]
fn every_def_added_in_1_1_0_is_reachable_by_name() {
    assert_valid(
        "TimeSignature",
        &serde_json::json!({"beats": 3, "beat_type": 4}),
    );
    assert_valid(
        "Attributes",
        &serde_json::json!({"clef": {"sign": "F", "line": 4, "octave_change": 0}, "key": null, "time": null}),
    );
    assert_valid(
        "NotationMeasure",
        &serde_json::json!({
            "index": 0, "number": "1", "attributes": null, "mid_attributes": [],
            "barline_left": null, "barline_right": null, "elements": []
        }),
    );
    assert_valid(
        "Notation",
        &serde_json::json!({"api_version": "1.1.0", "score_id": "scr_0123456789abcdef0123456789abcdef", "part_id": "P1", "measures": []}),
    );
    for def in [
        "ScoreWithNotation",
        "ReportMissed",
        "ReportExtra",
        "ReportJump",
        "TakeReport",
    ] {
        let r = std::panic::catch_unwind(|| assert_valid(def, &serde_json::json!({})));
        let msg = r
            .expect_err("an empty object is not a valid value")
            .downcast::<String>()
            .unwrap();
        assert!(
            !msg.contains("no $defs"),
            "{def} is missing from the schema"
        );
    }
}

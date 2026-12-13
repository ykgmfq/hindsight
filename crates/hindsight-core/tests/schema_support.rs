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

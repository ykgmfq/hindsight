//! US1.7 / FR-027: the written notation of an imported score.
//!
//! Every expected value below is written out by hand from the fixture files (see the fixture
//! README and `gen_scores.py`), never produced by running the parser. Notation is compared as the
//! JSON a client sees, which is the contract's form.
mod support;

use hindsight_core::*;
use serde_json::{Value, json};
use std::collections::HashMap;
use support::*;

/// Import `name` and return its summary, score and notation.
fn load(engine: &Engine, name: &str) -> (ScoreSummary, Score, Notation) {
    let summary = import_hand(engine, name);
    let score = engine.score(&summary.id, Include::ALL).expect("score");
    let notation = engine.notation(&summary.id).expect("notation");
    (summary, score, notation)
}

/// The notation of `name` as JSON.
fn notation_json(name: &str) -> Value {
    let engine = test_engine();
    let (_, _, notation) = load(&engine, name);
    serde_json::to_value(notation).unwrap()
}

// ---- hand-written expectations ------------------------------------------------------------

/// A notehead that is a plain, non-tied first head.
fn head(step: &str, alter: i32, octave: i32, accidental: Value, note_id: &str) -> Value {
    json!({
        "written": {"step": step, "alter": alter, "octave": octave},
        "accidental": accidental, "tie_start": false, "tie_stop": false,
        "note_id": note_id, "continuation": false, "string": null, "fingering": null
    })
}

/// A note element in voice "1" without tuplet, grace or beams.
fn chord(offset: &str, duration: &str, note_type: &str, stem: &str, heads: Vec<Value>) -> Value {
    json!({
        "voice": "1", "offset": offset, "duration": duration, "kind": "chord",
        "whole_measure": false, "note_type": note_type, "dots": 0, "tuplet": null,
        "grace": null, "stem": stem, "beams": [], "heads": heads
    })
}

/// A rest element in voice "1".
fn rest(offset: &str, duration: &str, note_type: Value, whole_measure: bool) -> Value {
    json!({
        "voice": "1", "offset": offset, "duration": duration, "kind": "rest",
        "whole_measure": whole_measure, "note_type": note_type, "dots": 0, "tuplet": null,
        "grace": null, "stem": null, "beams": [], "heads": []
    })
}

/// `v` with one key replaced.
fn with(mut v: Value, key: &str, value: Value) -> Value {
    v[key] = value;
    v
}

/// A list of beams from (level, kind) pairs.
fn beams(list: &[(u32, &str)]) -> Value {
    Value::Array(
        list.iter()
            .map(|(level, kind)| json!({"level": level, "kind": kind}))
            .collect(),
    )
}

/// An `attributes` value; `None` fields are null.
fn attrs(
    clef: Option<(&str, i32, i32)>,
    key: Option<(i32, Option<&str>)>,
    time: Option<(u32, u32)>,
) -> Value {
    json!({
        "clef": clef.map(|(sign, line, octave_change)| json!({"sign": sign, "line": line, "octave_change": octave_change})),
        "key": key.map(|(fifths, mode)| json!({"fifths": fifths, "mode": mode})),
        "time": time.map(|(beats, beat_type)| json!({"beats": beats, "beat_type": beat_type})),
    })
}

/// A notation measure.
fn measure(
    index: usize,
    number: &str,
    attributes: Value,
    mid: Vec<Value>,
    right: Value,
    elements: Vec<Value>,
) -> Value {
    json!({
        "index": index, "number": number, "attributes": attributes, "mid_attributes": mid,
        "barline_left": null, "barline_right": right, "elements": elements
    })
}

const TUPLET_START: (bool, bool) = (true, false);
const TUPLET_MIDDLE: (bool, bool) = (false, false);
const TUPLET_END: (bool, bool) = (false, true);

/// A 3:2 tuplet value with the given bracket flags.
fn tuplet((bracket_start, bracket_stop): (bool, bool)) -> Value {
    json!({"actual": 3, "normal": 2, "bracket_start": bracket_start, "bracket_stop": bracket_stop})
}

/// Measure 1 of `notation_elements.musicxml`: bass clef, D major, 4/4.
fn elements_m1() -> Value {
    let sixteenth = |offset: &str, step: &str, alter: i32, kinds: [&str; 2], id: &str| {
        let e = chord(
            offset,
            "1/4",
            "16th",
            "down",
            vec![head(step, alter, 3, Value::Null, id)],
        );
        with(e, "beams", beams(&[(1, kinds[0]), (2, kinds[1])]))
    };
    let triplet =
        |offset: &str, step: &str, alter: i32, octave: i32, kind: &str, flags, id: &str| {
            let e = chord(
                offset,
                "1/3",
                "eighth",
                "up",
                vec![head(step, alter, octave, Value::Null, id)],
            );
            with(
                with(e, "tuplet", tuplet(flags)),
                "beams",
                beams(&[(1, kind)]),
            )
        };
    measure(
        0,
        "1",
        attrs(Some(("F", 4, 0)), Some((2, Some("major"))), Some((4, 4))),
        vec![],
        Value::Null,
        vec![
            sixteenth("0", "D", 0, ["begin", "begin"], "m1-v1-n1"),
            sixteenth("1/4", "E", 0, ["continue", "continue"], "m1-v1-n2"),
            sixteenth("1/2", "F", 1, ["continue", "continue"], "m1-v1-n3"),
            sixteenth("3/4", "G", 0, ["end", "end"], "m1-v1-n4"),
            with(
                with(
                    chord(
                        "1",
                        "3/4",
                        "eighth",
                        "up",
                        vec![head("A", 0, 3, Value::Null, "m1-v1-n5")],
                    ),
                    "dots",
                    json!(1),
                ),
                "beams",
                beams(&[(1, "begin")]),
            ),
            with(
                chord(
                    "7/4",
                    "1/4",
                    "16th",
                    "up",
                    vec![head("G", 0, 3, Value::Null, "m1-v1-n6")],
                ),
                "beams",
                beams(&[(1, "end"), (2, "backward_hook")]),
            ),
            triplet("2", "B", 0, 2, "begin", TUPLET_START, "m1-v1-n7"),
            triplet("7/3", "C", 1, 3, "continue", TUPLET_MIDDLE, "m1-v1-n8"),
            triplet("8/3", "D", 0, 3, "end", TUPLET_END, "m1-v1-n9"),
            rest("3", "1/2", json!("eighth"), false),
            chord(
                "7/2",
                "1/2",
                "eighth",
                "up",
                vec![head("G", 0, 3, Value::Null, "m1-v1-n10")],
            ),
        ],
    )
}

/// Measure 2: unprinted and printed accidentals, a tenor clef inside the measure, grace, chord.
fn elements_m2() -> Value {
    measure(
        1,
        "2",
        Value::Null,
        vec![json!({"offset": "2", "attributes": attrs(Some(("C", 4, 0)), None, None)})],
        Value::Null,
        vec![
            chord(
                "0",
                "1",
                "quarter",
                "down",
                vec![head("F", 1, 3, Value::Null, "m2-v1-n1")],
            ),
            chord(
                "1",
                "1",
                "quarter",
                "down",
                vec![head("F", 0, 3, json!("natural"), "m2-v1-n2")],
            ),
            with(
                chord(
                    "2",
                    "0",
                    "eighth",
                    "up",
                    vec![head("A", 0, 3, Value::Null, "m2-v1-n3")],
                ),
                "grace",
                json!({"slash": true}),
            ),
            chord(
                "2",
                "2",
                "half",
                "up",
                vec![
                    head("G", 1, 3, json!("sharp"), "m2-v1-n4"),
                    head("B", 0, 3, Value::Null, "m2-v1-n5"),
                ],
            ),
        ],
    )
}

/// Measure 3: key and time change, whole-measure rest.
fn elements_m3() -> Value {
    measure(
        2,
        "3",
        attrs(None, Some((-1, None)), Some((3, 4))),
        vec![],
        Value::Null,
        vec![rest("0", "3", Value::Null, true)],
    )
}

/// Measure 4: two voices, ordered by offset then voice.
fn elements_m4() -> Value {
    let v1 = |offset: &str, step: &str, id: &str| {
        chord(
            offset,
            "1",
            "quarter",
            "up",
            vec![head(step, 0, 2, Value::Null, id)],
        )
    };
    let v2 = with(
        with(
            chord(
                "0",
                "3",
                "half",
                "down",
                vec![head("C", 0, 2, Value::Null, "m4-v2-n1")],
            ),
            "voice",
            json!("2"),
        ),
        "dots",
        json!(1),
    );
    measure(
        3,
        "4",
        Value::Null,
        vec![],
        Value::Null,
        vec![
            v1("0", "G", "m4-v1-n1"),
            v2,
            v1("1", "A", "m4-v1-n2"),
            v1("2", "B", "m4-v1-n3"),
        ],
    )
}

/// Measure 5: treble 8vb clef, forward hook, final barline.
fn elements_m5() -> Value {
    measure(
        4,
        "5",
        attrs(Some(("G", 2, -1)), None, None),
        vec![],
        json!({"style": "light-heavy", "repeat": null, "ending": null}),
        vec![
            with(
                chord(
                    "0",
                    "1/4",
                    "16th",
                    "up",
                    vec![head("E", 0, 3, Value::Null, "m5-v1-n1")],
                ),
                "beams",
                beams(&[(1, "begin"), (2, "forward_hook")]),
            ),
            with(
                with(
                    chord(
                        "1/4",
                        "3/4",
                        "eighth",
                        "up",
                        vec![head("F", 0, 3, Value::Null, "m5-v1-n2")],
                    ),
                    "dots",
                    json!(1),
                ),
                "beams",
                beams(&[(1, "end")]),
            ),
            chord(
                "1",
                "2",
                "half",
                "down",
                vec![head("G", 0, 3, Value::Null, "m5-v1-n3")],
            ),
        ],
    )
}

// ---- element coverage on notation_elements -----------------------------------------------

#[test]
fn notation_elements_measure_1_matches_the_hand_written_list() {
    // Beam.level, Beam.kind (hooks), NotationElement.duration, dots, stem, tuplet, rest.
    let n = notation_json("notation_elements.musicxml");
    assert_eq!(n["measures"][0], elements_m1());
}

#[test]
fn notation_elements_measure_2_matches_the_hand_written_list() {
    // NoteHead.accidental (printed only), NotationMeasure.mid_attributes, grace, chord.
    let n = notation_json("notation_elements.musicxml");
    assert_eq!(n["measures"][1], elements_m2());
}

#[test]
fn notation_elements_measure_3_matches_the_hand_written_list() {
    // NotationMeasure.attributes for a key and time change, NotationElement.whole_measure.
    let n = notation_json("notation_elements.musicxml");
    assert_eq!(n["measures"][2], elements_m3());
}

#[test]
fn notation_elements_measures_4_and_5_match_the_hand_written_lists() {
    // NotationElement.offset ordering across voices, Clef.octave_change, forward hook.
    let n = notation_json("notation_elements.musicxml");
    assert_eq!(n["measures"][3], elements_m4());
    assert_eq!(n["measures"][4], elements_m5());
    assert_eq!(n["measures"].as_array().unwrap().len(), 5);
}

#[test]
fn notation_attributes_exist_at_index_0_and_otherwise_only_on_change() {
    // NotationMeasure.attributes: never null at index 0, null where nothing changes at the start.
    let n = notation_json("notation_elements.musicxml");
    let m = n["measures"].as_array().unwrap();
    assert_eq!(
        m[0]["attributes"],
        attrs(Some(("F", 4, 0)), Some((2, Some("major"))), Some((4, 4)))
    );
    assert!(m[1]["attributes"].is_null());
    assert_eq!(
        m[2]["attributes"]["clef"],
        Value::Null,
        "no clef change in measure 3"
    );
    assert_eq!(
        m[2]["attributes"]["key"],
        json!({"fifths": -1, "mode": null})
    );
    assert_eq!(
        m[2]["attributes"]["time"],
        json!({"beats": 3, "beat_type": 4})
    );
    assert!(m[3]["attributes"].is_null());
    assert_eq!(
        m[4]["attributes"]["clef"],
        json!({"sign": "G", "line": 2, "octave_change": -1})
    );
}

#[test]
fn notation_a_clef_inside_a_measure_is_a_mid_attribute_at_its_offset() {
    // NotationMeasure.mid_attributes, Clef.sign, Clef.line.
    let n = notation_json("notation_elements.musicxml");
    let mid = n["measures"][1]["mid_attributes"].as_array().unwrap();
    assert_eq!(mid.len(), 1);
    assert_eq!(mid[0]["offset"], "2");
    assert_eq!(
        mid[0]["attributes"]["clef"],
        json!({"sign": "C", "line": 4, "octave_change": 0})
    );
    for i in [0, 2, 3, 4] {
        assert_eq!(
            n["measures"][i]["mid_attributes"],
            json!([]),
            "measure {}",
            i + 1
        );
    }
}

#[test]
fn notation_whole_measure_rest_is_flagged_and_has_no_heads() {
    // NotationElement.whole_measure; heads is empty exactly for rests.
    let n = notation_json("notation_elements.musicxml");
    let whole = &n["measures"][2]["elements"][0];
    assert_eq!(
        (whole["kind"].as_str(), whole["whole_measure"].as_bool()),
        (Some("rest"), Some(true))
    );
    assert_eq!(whole["heads"], json!([]));
    let short = &n["measures"][0]["elements"][9];
    assert_eq!(
        (short["kind"].as_str(), short["whole_measure"].as_bool()),
        (Some("rest"), Some(false))
    );
    assert_eq!(short["heads"], json!([]));
}

#[test]
fn notation_a_chord_is_one_element_with_its_heads_in_document_order() {
    // NotationElement.heads, NotationElement.kind.
    let n = notation_json("notation_elements.musicxml");
    let chord = &n["measures"][1]["elements"][3];
    assert_eq!(chord["kind"], "chord");
    let ids: Vec<_> = chord["heads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["note_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["m2-v1-n4", "m2-v1-n5"]);
}

#[test]
fn notation_a_grace_note_has_duration_zero_and_the_offset_of_the_note_it_precedes() {
    // NotationElement.offset, NotationElement.duration, Grace.slash.
    let n = notation_json("notation_elements.musicxml");
    let elements = n["measures"][1]["elements"].as_array().unwrap();
    assert_eq!(elements[2]["duration"], "0");
    assert_eq!(elements[2]["offset"], elements[3]["offset"]);
    assert_eq!(elements[2]["grace"], json!({"slash": true}));
    assert!(elements[3]["grace"].is_null());
}

#[test]
fn notation_accidentals_are_set_only_when_the_file_prints_one() {
    // NoteHead.accidental: F# from the key signature has none, the printed natural and sharp do.
    let n = notation_json("notation_elements.musicxml");
    let acc = |m: usize, e: usize, h: usize| {
        n["measures"][m]["elements"][e]["heads"][h]["accidental"].clone()
    };
    assert_eq!(acc(1, 0, 0), Value::Null);
    assert_eq!(acc(1, 1, 0), "natural");
    assert_eq!(acc(1, 3, 0), "sharp");
    assert_eq!(acc(1, 3, 1), Value::Null);
}

#[test]
fn notation_ignored_markings_do_not_leave_a_trace() {
    // Slurs, dynamics, articulations, text directions and lyrics are skipped without error:
    // measure 1 has exactly the eleven elements the notes and the rest make.
    let n = notation_json("notation_elements.musicxml");
    assert_eq!(n["measures"][0]["elements"].as_array().unwrap().len(), 11);
    let text = n.to_string();
    for word in ["slur", "dynamics", "staccato", "dolce", "lyric", "\"la\""] {
        assert!(!text.contains(word), "{word} leaked into the notation");
    }
}

#[test]
fn notation_tuplet_without_bracket_marks_still_has_its_ratio() {
    // Tuplet.actual, Tuplet.normal in `special_notes` measure 4 (divisions 3, time-modification only).
    let n = notation_json("special_notes.musicxml");
    let elements = n["measures"][3]["elements"].as_array().unwrap();
    for e in &elements[..3] {
        assert_eq!(
            e["tuplet"],
            json!({"actual": 3, "normal": 2, "bracket_start": false, "bracket_stop": false})
        );
        assert_eq!(e["duration"], "1/3");
        assert_eq!(e["note_type"], "eighth");
    }
    assert!(elements[3]["tuplet"].is_null());
}

// ---- the linking invariant ---------------------------------------------------------------

/// Every score fixture that imports, as (file name, engine, score id).
fn importable_fixtures() -> Vec<(String, Engine, ScoreId)> {
    let mut out = Vec::new();
    let mut names: Vec<String> = std::fs::read_dir(fixtures_dir().join("scores"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".musicxml") || n.ends_with(".mxl"))
        .collect();
    names.sort();
    for name in names {
        let engine = test_engine();
        let mut req = ImportScore::new(score_fixture(&name));
        req.detect_sidecar = false;
        req.provenance = Some(DeclaredProvenance::HandAuthored);
        if let Ok(s) = engine.import_score(req) {
            out.push((name, engine, s.id));
        }
    }
    out
}

/// Every head links a score note, every note has exactly one non-continuation head, and
/// continuation heads come later than it.
fn assert_linking(name: &str, score: &Score, notation: &Notation) {
    let notes = score.notes.as_ref().unwrap();
    let mut firsts: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
    let mut later: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
    for (mi, m) in notation.measures.iter().enumerate() {
        for (ei, e) in m.elements.iter().enumerate() {
            for h in &e.heads {
                let map = if h.continuation {
                    &mut later
                } else {
                    &mut firsts
                };
                map.entry(h.note_id.as_str()).or_default().push((mi, ei));
            }
        }
    }
    let known: std::collections::HashSet<&str> = notes.iter().map(|n| n.id.as_str()).collect();
    for id in firsts.keys().chain(later.keys()) {
        assert!(
            known.contains(id),
            "{name}: head links {id}, which is not a score note"
        );
    }
    for n in notes {
        let first = firsts.get(n.id.as_str()).map(Vec::as_slice).unwrap_or(&[]);
        assert_eq!(
            first.len(),
            1,
            "{name}: note {} has {} non-continuation heads",
            n.id,
            first.len()
        );
        for pos in later.get(n.id.as_str()).into_iter().flatten() {
            assert!(
                *pos > first[0],
                "{name}: a continuation of {} is not in a later element",
                n.id
            );
        }
    }
}

#[test]
fn every_note_has_exactly_one_non_continuation_head_in_every_fixture() {
    // NoteHead.note_id, NoteHead.continuation.
    let fixtures = importable_fixtures();
    assert!(
        fixtures.len() >= 12,
        "only {} fixtures imported",
        fixtures.len()
    );
    for (name, engine, id) in &fixtures {
        let score = engine.score(id, Include::ALL).unwrap();
        let notation = engine.notation(id).unwrap();
        assert_linking(name, &score, &notation);
    }
}

#[test]
fn a_tie_gives_a_continuation_head_that_links_the_first_note() {
    // NoteHead.tie_start, NoteHead.tie_stop, NoteHead.continuation on `special_notes` measure 1
    // (A2 half tied to A2 quarter, then B2; the part is written up a major second).
    let n = notation_json("special_notes.musicxml");
    let e = n["measures"][0]["elements"].as_array().unwrap();
    assert_eq!(e.len(), 3);
    let (first, second, third) = (&e[0]["heads"][0], &e[1]["heads"][0], &e[2]["heads"][0]);
    assert_eq!(
        (
            first["tie_start"].as_bool(),
            first["tie_stop"].as_bool(),
            first["continuation"].as_bool()
        ),
        (Some(true), Some(false), Some(false))
    );
    assert_eq!(
        (
            second["tie_start"].as_bool(),
            second["tie_stop"].as_bool(),
            second["continuation"].as_bool()
        ),
        (Some(false), Some(true), Some(true))
    );
    assert_eq!(first["note_id"], "m1-v1-n1");
    assert_eq!(second["note_id"], "m1-v1-n1");
    assert_eq!(third["note_id"], "m1-v1-n2");
    assert_eq!(
        (
            e[0]["offset"].as_str(),
            e[1]["offset"].as_str(),
            e[2]["offset"].as_str()
        ),
        (Some("0"), Some("2"), Some("3"))
    );
    assert_eq!(
        (e[0]["note_type"].as_str(), e[1]["note_type"].as_str()),
        (Some("half"), Some("quarter"))
    );
    // The continuation carries the marking of the note it belongs to.
    assert_eq!(
        (second["string"].as_u64(), second["fingering"].as_u64()),
        (Some(3), Some(1))
    );
}

#[test]
fn a_chord_is_one_element_with_one_head_per_note_on_special_notes_and_double_stops() {
    // NotationElement.heads. special_notes measure 2: D3 and A3 half notes, then a grace E3, E3, a rest.
    let n = notation_json("special_notes.musicxml");
    let e = n["measures"][1]["elements"].as_array().unwrap();
    assert_eq!(e.len(), 4);
    assert_eq!(e[0]["kind"], "chord");
    assert_eq!(e[0]["heads"].as_array().unwrap().len(), 2);
    assert_eq!(
        e[0]["heads"][0]["written"],
        json!({"step": "D", "alter": 0, "octave": 3})
    );
    assert_eq!(
        e[0]["heads"][1]["written"],
        json!({"step": "A", "alter": 0, "octave": 3})
    );
    assert_eq!(
        (
            e[0]["heads"][1]["note_id"].as_str(),
            e[0]["heads"][1]["string"].as_u64()
        ),
        (Some("m2-v1-n2"), Some(1))
    );
    assert_eq!(
        (e[1]["grace"].is_null(), e[2]["grace"].is_null()),
        (false, true)
    );
    assert_eq!(
        (
            e[3]["kind"].as_str(),
            e[3]["offset"].as_str(),
            e[3]["note_type"].as_str()
        ),
        (Some("rest"), Some("3"), Some("quarter"))
    );
    // double_stops measure 3 holds two double stops, D3+A3 then G3+B3, two quarters apart.
    let n = notation_json("double_stops.musicxml");
    let e = n["measures"][2]["elements"].as_array().unwrap();
    assert_eq!(e.len(), 2);
    let ids = |el: &Value| -> Vec<String> {
        el["heads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["note_id"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(ids(&e[0]), ["m3-v1-n1", "m3-v1-n2"]);
    assert_eq!(ids(&e[1]), ["m3-v1-n3", "m3-v1-n4"]);
    assert_eq!(
        (e[0]["offset"].as_str(), e[1]["offset"].as_str()),
        (Some("0"), Some("2"))
    );
    assert_eq!(
        e[1]["heads"][0]["written"],
        json!({"step": "G", "alter": 0, "octave": 3})
    );
    assert_eq!(
        e[1]["heads"][1]["written"],
        json!({"step": "B", "alter": 0, "octave": 3})
    );
}

#[test]
fn heads_show_the_pitch_as_written_while_the_note_is_transposed() {
    // WrittenPitch.step, WrittenPitch.alter, WrittenPitch.octave: written A2
    // sounds B2 in `special_notes`.
    let engine = test_engine();
    let (_, score, notation) = load(&engine, "special_notes.musicxml");
    let note = score
        .notes
        .as_ref()
        .unwrap()
        .iter()
        .find(|n| n.id == "m1-v1-n1")
        .unwrap();
    assert_eq!(note.pitch.name, "B2");
    let h = &notation.measures[0].elements[0].heads[0];
    assert_eq!(
        serde_json::to_value(h.written).unwrap(),
        json!({"step": "A", "alter": 0, "octave": 2})
    );
    let second = &notation.measures[0].elements[2].heads[0];
    assert_eq!(
        serde_json::to_value(second.written).unwrap(),
        json!({"step": "B", "alter": 0, "octave": 2})
    );
    let linked = score
        .notes
        .as_ref()
        .unwrap()
        .iter()
        .find(|n| n.id == second.note_id)
        .unwrap();
    assert_eq!(linked.pitch.name, "C#3", "written B2 sounds C#3");
}

// ---- structure agreement, barlines, determinism, errors ----------------------------------

#[test]
fn measures_have_the_length_order_index_and_number_of_the_score() {
    // Notation.measures, for every fixture that imports.
    for (name, engine, id) in importable_fixtures() {
        let score = engine.score(&id, Include::ALL).unwrap();
        let notation = engine.notation(&id).unwrap();
        let structure = score.measures.as_ref().unwrap();
        assert_eq!(notation.measures.len(), structure.len(), "{name}");
        for (a, b) in notation.measures.iter().zip(structure) {
            assert_eq!((a.index, &a.number), (b.index, &b.number), "{name}");
        }
        assert_eq!(notation.score_id, id);
        assert_eq!(notation.api_version, API_VERSION);
        assert_eq!(notation.part_id, score.summary.part.id);
    }
}

#[test]
fn barlines_repeats_and_voltas_equal_the_structures_on_repeats_endings() {
    // NotationMeasure.barline_left, NotationMeasure.barline_right. Hand-written from the fixture:
    // measure 1 opens a repeat, measure 3 is the first ending and closes the repeat, measure 4
    // is the second ending.
    let engine = test_engine();
    let (_, score, notation) = load(&engine, "repeats_endings.musicxml");
    for (a, b) in notation
        .measures
        .iter()
        .zip(score.measures.as_ref().unwrap())
    {
        assert_eq!(
            (&a.barline_left, &a.barline_right),
            (&b.barline_left, &b.barline_right)
        );
    }
    let n = serde_json::to_value(&notation).unwrap();
    let m = |i: usize, side: &str| n["measures"][i][side].clone();
    assert_eq!(
        m(0, "barline_left"),
        json!({"style": "heavy-light", "repeat": {"direction": "forward", "times": null}, "ending": null})
    );
    assert_eq!(m(0, "barline_right"), Value::Null);
    assert_eq!(
        m(2, "barline_left"),
        json!({"style": null, "repeat": null, "ending": {"numbers": [1], "type": "start"}})
    );
    assert_eq!(
        m(2, "barline_right"),
        json!({"style": "light-heavy", "repeat": {"direction": "backward", "times": null}, "ending": {"numbers": [1], "type": "stop"}})
    );
    assert_eq!(
        m(3, "barline_left"),
        json!({"style": null, "repeat": null, "ending": {"numbers": [2], "type": "start"}})
    );
    assert_eq!(
        m(3, "barline_right"),
        json!({"style": null, "repeat": null, "ending": {"numbers": [2], "type": "stop"}})
    );
    assert_eq!(
        (m(1, "barline_left"), m(1, "barline_right")),
        (Value::Null, Value::Null)
    );
}

#[test]
fn an_inconsistent_score_still_has_its_notation() {
    // FR-006 blocks analysis, not drawing: `bad_measure` has an overfull measure 5.
    let engine = test_engine();
    let (summary, score, notation) = load(&engine, "bad_measure.musicxml");
    assert!(!summary.consistency.consistent);
    assert_eq!(notation.measures.len(), score.measures.unwrap().len());
    assert!(notation.measures.iter().all(|m| !m.elements.is_empty()));
    assert_linking(
        "bad_measure",
        &engine.score(&summary.id, Include::ALL).unwrap(),
        &notation,
    );
}

#[test]
fn identical_bytes_give_equal_notation() {
    // Determinism: two engines, same file, same notation apart from the new score id.
    for (name, engine, id) in importable_fixtures() {
        let again = test_engine();
        let other = import_hand(&again, &name);
        let (mut a, mut b) = (
            serde_json::to_value(engine.notation(&id).unwrap()).unwrap(),
            serde_json::to_value(again.notation(&other.id).unwrap()).unwrap(),
        );
        a["score_id"] = Value::Null;
        b["score_id"] = Value::Null;
        assert_eq!(a, b, "{name}");
    }
}

#[test]
fn notation_is_the_same_value_every_time_and_survives_a_review_status_change() {
    // The notation is stored at import; set_review_status does not touch it.
    let engine = test_engine();
    let (summary, _, before) = load(&engine, "scale_g_major.musicxml");
    engine
        .set_review_status(&summary.id, ReviewStatus::Checked)
        .unwrap();
    assert_eq!(engine.notation(&summary.id).unwrap(), before);
    assert_eq!(engine.notation(&summary.id).unwrap(), before);
}

#[test]
fn string_and_fingering_on_heads_equal_the_linked_notes_markings_on_etude_marked() {
    // NoteHead.string, NoteHead.fingering.
    let engine = test_engine();
    let (_, score, notation) = load(&engine, "etude_marked.musicxml");
    let notes = score.notes.unwrap();
    let mut marked = 0;
    for h in notation
        .measures
        .iter()
        .flat_map(|m| &m.elements)
        .flat_map(|e| &e.heads)
    {
        let n = notes.iter().find(|n| n.id == h.note_id).unwrap();
        assert_eq!(
            (h.string, h.fingering),
            (n.string, n.fingering),
            "{}",
            h.note_id
        );
        marked += usize::from(h.string.is_some());
    }
    assert!(marked >= 8, "etude_marked has marked notes, found {marked}");
}

#[test]
fn an_unknown_score_id_is_not_found() {
    let engine = test_engine();
    let ghost: ScoreId = format!("scr_{}", "0".repeat(32)).parse().unwrap();
    assert_eq!(
        engine.notation(&ghost).unwrap_err().kind,
        ErrorKind::NotFound
    );
}

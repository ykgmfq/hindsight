//! US1: unfolding repeats, endings and jumps (FR-007).
mod support;

use hindsight_core::*;
use support::*;

/// The ground-truth file of a score.
fn truth(name: &str) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(truth_fixture(name)).unwrap()).unwrap()
}

/// The measure order the engine unfolded.
fn order(score: &Score) -> Vec<usize> {
    score
        .unfolded
        .as_ref()
        .unwrap()
        .measure_order
        .iter()
        .map(|o| o.measure_index)
        .collect()
}

/// The measure order the ground truth expects.
fn expected_order(t: &serde_json::Value) -> Vec<usize> {
    t["measure_order"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap() as usize)
        .collect()
}

#[test]
fn scenario_1_4_repeats_with_endings_and_da_capo_al_fine() {
    let engine = test_engine();
    let score = import_full(&engine, "repeats_endings.musicxml");
    let t = truth("repeats_endings.json");
    assert_eq!(order(&score), expected_order(&t));
    let unfolded = score.unfolded.as_ref().unwrap();
    assert!(!unfolded.fallback);
    assert!(
        score
            .summary
            .warnings
            .iter()
            .all(|w| w.code != "unfold_fallback")
    );
    // The written measures are unchanged.
    let measures = score.measures.as_ref().unwrap();
    assert_eq!(measures.len(), 6);
    assert_eq!(
        measures.iter().map(|m| m.index).collect::<Vec<_>>(),
        [0, 1, 2, 3, 4, 5]
    );
    assert_eq!(
        measures
            .iter()
            .map(|m| m.number.clone())
            .collect::<Vec<_>>(),
        ["1", "2", "3", "4", "5", "6"]
    );
    assert_eq!(score.notes.as_ref().unwrap().len(), 24);
    // Four events per measure occurrence, and the occurrence indices count up.
    assert_eq!(unfolded.events.len(), 4 * unfolded.measure_order.len());
    for (i, e) in unfolded.events.iter().enumerate() {
        assert_eq!(e.index, i);
        assert_eq!(e.occurrence, i / 4);
        assert_eq!(e.is_measure_start, i % 4 == 0);
        assert_eq!(e.note_ids.len(), 1);
        assert_eq!(
            e.beat,
            Rational::new(i as i64, 1),
            "beats count quarter notes through the unfolded piece"
        );
    }
    for (i, o) in unfolded.measure_order.iter().enumerate() {
        assert_eq!(o.occurrence, i);
    }
    // The events of an occurrence refer to the notes of that written measure.
    let notes = score.notes.as_ref().unwrap();
    for e in &unfolded.events {
        let m = unfolded.measure_order[e.occurrence].measure_index;
        let n = notes.iter().find(|n| n.id == e.note_ids[0]).unwrap();
        assert_eq!(n.measure_index, m);
    }
}

#[test]
fn segno_coda_and_dal_segno_al_coda() {
    let engine = test_engine();
    let score = import_full(&engine, "repeats_jumps.musicxml");
    let t = truth("repeats_jumps.json");
    assert_eq!(order(&score), expected_order(&t));
    assert!(!score.unfolded.as_ref().unwrap().fallback);
    let jumps: Vec<_> = score
        .measures
        .as_ref()
        .unwrap()
        .iter()
        .flat_map(|m| m.jumps.iter().map(|j| j.kind))
        .collect();
    assert_eq!(
        jumps,
        [
            NavigationKind::Segno,
            NavigationKind::Tocoda,
            NavigationKind::Dalsegno,
            NavigationKind::Coda
        ]
    );
}

#[test]
fn a_plain_score_unfolds_to_its_written_order() {
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");
    assert_eq!(order(&score), (0..16).collect::<Vec<_>>());
    let u = score.unfolded.as_ref().unwrap();
    assert!(!u.fallback);
    assert_eq!(u.events.len(), 64);
}

#[test]
fn unresolvable_structure_falls_back_to_written_order_with_a_warning() {
    let engine = test_engine();
    let s = import_hand(&engine, "unfold_broken.musicxml");
    assert!(
        s.warnings.iter().any(|w| w.code == "unfold_fallback"),
        "{:?}",
        s.warnings
    );
    let score = engine.score(&s.id, Include::ALL).unwrap();
    let u = score.unfolded.as_ref().unwrap();
    assert!(u.fallback);
    assert_eq!(order(&score), [0, 1, 2, 3]);
    assert_eq!(u.events.len(), 16);
}

#[test]
fn unfolding_never_depends_on_the_omr_fields() {
    // FR-007: structure comes from the score itself. The OMR piece has no repeats.
    let engine = test_engine();
    let s = engine
        .import_score(ImportScore::new(score_fixture("omr_piece.mxl")))
        .unwrap();
    let score = engine.score(&s.id, Include::ALL).unwrap();
    assert_eq!(order(&score), (0..8).collect::<Vec<_>>());
}

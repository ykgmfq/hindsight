//! US1: sections (quickstart scenario 1.6, research R12).
mod support;

use hindsight_core::*;
use support::*;

#[test]
fn scenario_1_6_no_marks_gives_one_whole_piece_section() {
    let engine = test_engine();
    let score = import_full(&engine, "scale_g_major.musicxml");
    let sections = score.sections.as_ref().unwrap();
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].label, "Whole piece");
    assert_eq!(sections[0].source, SectionSource::WholePiece);
    assert_eq!(
        (
            sections[0].first_measure_index,
            sections[0].last_measure_index
        ),
        (0, 15)
    );
    assert!(
        score
            .measures
            .as_ref()
            .unwrap()
            .iter()
            .all(|m| m.section_id == sections[0].id)
    );
    assert!(
        score
            .notes
            .as_ref()
            .unwrap()
            .iter()
            .all(|n| n.section_id == sections[0].id)
    );
    assert_eq!(score.summary.section_count, 1);
}

#[test]
fn sections_come_from_rehearsal_marks_bold_titles_and_double_barlines() {
    let engine = test_engine();
    let score = import_full(&engine, "sections_marked.musicxml");
    let sections = score.sections.as_ref().unwrap();
    let got: Vec<(String, SectionSource, usize, usize)> = sections
        .iter()
        .map(|s| {
            (
                s.label.clone(),
                s.source,
                s.first_measure_index,
                s.last_measure_index,
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("mm. 1–2".to_string(), SectionSource::WholePiece, 0, 1),
            ("A".to_string(), SectionSource::RehearsalMark, 2, 3),
            ("Variation I".to_string(), SectionSource::Title, 4, 5),
            ("mm. 7–10".to_string(), SectionSource::DoubleBarline, 6, 9),
        ]
    );
    let ids: Vec<_> = sections.iter().map(|s| s.id.clone()).collect();
    assert_eq!(
        ids.iter().collect::<std::collections::HashSet<_>>().len(),
        4,
        "ids are unique"
    );
    for m in score.measures.as_ref().unwrap() {
        let s = sections
            .iter()
            .find(|s| s.first_measure_index <= m.index && m.index <= s.last_measure_index)
            .unwrap();
        assert_eq!(m.section_id, s.id);
    }
    for n in score.notes.as_ref().unwrap() {
        assert_eq!(
            n.section_id,
            score.measures.as_ref().unwrap()[n.measure_index].section_id
        );
    }
    // A plain linear piece enters every section once.
    for e in &score.unfolded.as_ref().unwrap().events {
        assert_eq!(e.section_pass.pass, 1);
    }
}

#[test]
fn section_pass_counts_entries_over_repeats() {
    let engine = test_engine();
    for (fixture, truth_name) in [
        ("repeats_endings.musicxml", "repeats_endings.json"),
        ("repeats_jumps.musicxml", "repeats_jumps.json"),
    ] {
        let score = import_full(&engine, fixture);
        let t: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(truth_fixture(truth_name)).unwrap())
                .unwrap();
        let expected: Vec<u64> = t["section_pass_by_occurrence"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap())
            .collect();
        let u = score.unfolded.as_ref().unwrap();
        let section_id = &score.sections.as_ref().unwrap()[0].id;
        for e in &u.events {
            assert_eq!(&e.section_pass.section_id, section_id);
            assert_eq!(
                e.section_pass.pass as u64, expected[e.occurrence],
                "{fixture} occurrence {}",
                e.occurrence
            );
        }
    }
}

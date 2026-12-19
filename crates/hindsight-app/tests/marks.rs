//! `present::marks`: shapes, roles and tiers for each kind of deviation.

#[path = "support/reports.rs"]
mod reports;

use hindsight_app::present::marks::{OccurrenceChoice, marks};
use hindsight_core::{JumpKind, MatchStatus};
use hindsight_notation::{AboveShape, BelowShape, HeadShape, JumpEnd, Mark, Role, Tier};
use reports::{
    analysed, correct, correct_beats, extra, jump, low_confidence, missed, notation, note,
};

/// The tier with number `n`.
fn tier(n: u8) -> Tier {
    Tier::new(n).expect("tier")
}

/// The marks of a one-measure report holding `notes`.
fn marks_of(notes: Vec<hindsight_core::ReportNote>) -> Vec<Mark> {
    let report = analysed(notes, vec![], vec![], vec![]);
    marks(&report, &notation(&["1"]), OccurrenceChoice::Latest)
}

/// The mark above a note.
fn above(note_id: &str, shape: AboveShape, t: u8, role: Role) -> Mark {
    Mark::Above {
        note_id: note_id.into(),
        shape,
        tier: tier(t),
        role,
    }
}

/// The mark below a note.
fn below(note_id: &str, shape: BelowShape, t: u8, role: Role) -> Mark {
    Mark::Below {
        note_id: note_id.into(),
        shape,
        tier: tier(t),
        role,
    }
}

#[test]
fn sharp_gets_a_triangle_up_and_flat_a_triangle_down_above() {
    let got = marks_of(vec![correct("n1", 10.0, 0.0), correct("n2", -10.0, 0.0)]);
    assert!(got.contains(&above("n1", AboveShape::TriangleUp, 2, Role::Sharp)));
    assert!(got.contains(&above("n2", AboveShape::TriangleDown, 2, Role::Flat)));
}

#[test]
fn zero_cents_counts_as_sharp() {
    let got = marks_of(vec![correct("n1", 0.0, 0.0)]);
    assert!(got.contains(&above("n1", AboveShape::TriangleUp, 1, Role::Sharp)));
}

#[test]
fn early_gets_a_chevron_left_and_late_a_chevron_right_below() {
    let got = marks_of(vec![
        correct_beats("n1", 0.0, -0.5),
        correct_beats("n2", 0.0, 0.5),
    ]);
    assert!(got.contains(&below("n1", BelowShape::ChevronLeft, 3, Role::Early)));
    assert!(got.contains(&below("n2", BelowShape::ChevronRight, 3, Role::Late)));
}

#[test]
fn on_the_beat_keeps_the_smallest_chevron_and_counts_as_late() {
    let got = marks_of(vec![
        correct_beats("n1", 0.0, 0.0),
        correct_beats("n2", 0.0, -0.01),
    ]);
    assert!(got.contains(&below("n2", BelowShape::ChevronLeft, 1, Role::Early)));
    assert!(got.contains(&below("n1", BelowShape::ChevronRight, 1, Role::Late)));
}

#[test]
fn a_note_has_one_mark_above_and_one_below() {
    let got = marks_of(vec![correct_beats("n1", 20.0, -0.25)]);
    assert_eq!(
        got,
        vec![
            above("n1", AboveShape::TriangleUp, 3, Role::Sharp),
            below("n1", BelowShape::ChevronLeft, 2, Role::Early),
        ]
    );
}

#[test]
fn missing_figures_give_no_mark_for_that_figure() {
    let n = note("n1", "1", 1, 1, MatchStatus::Correct, None, Some(125.0));
    assert_eq!(
        marks_of(vec![n]),
        vec![below("n1", BelowShape::ChevronRight, 2, Role::Late)]
    );
    let n = note("n1", "1", 1, 1, MatchStatus::Correct, Some(25.0), None);
    assert_eq!(
        marks_of(vec![n]),
        vec![above("n1", AboveShape::TriangleUp, 3, Role::Sharp)]
    );
}

#[test]
fn wrong_pitch_gets_a_ring_and_no_intonation_mark() {
    let n = note(
        "n1",
        "1",
        1,
        1,
        MatchStatus::WrongPitch,
        Some(80.0),
        Some(-250.0),
    );
    let got = marks_of(vec![n]);
    assert!(got.contains(&Mark::Head {
        note_id: "n1".into(),
        shape: HeadShape::Ring,
        role: Role::Attention,
    }));
    assert!(!got.iter().any(|m| matches!(m, Mark::Above { .. })));
    assert!(got.contains(&below("n1", BelowShape::ChevronLeft, 3, Role::Early)));
}

#[test]
fn a_missed_event_gets_a_dashed_ring() {
    let report = analysed(
        vec![correct("n1", 0.0, 0.0)],
        vec![missed("n2", "1", 1)],
        vec![],
        vec![],
    );
    let got = marks(&report, &notation(&["1"]), OccurrenceChoice::Latest);
    assert!(got.contains(&Mark::Head {
        note_id: "n2".into(),
        shape: HeadShape::DashedRing,
        role: Role::Attention,
    }));
}

#[test]
fn an_extra_note_is_placed_after_the_note_the_report_names() {
    let report = analysed(
        vec![correct("n1", 0.0, 0.0)],
        vec![],
        vec![extra(Some("n1")), extra(None)],
        vec![],
    );
    let got = marks(&report, &notation(&["1"]), OccurrenceChoice::Latest);
    assert!(got.contains(&Mark::After {
        note_id: Some("n1".into()),
        role: Role::Attention,
    }));
    assert!(got.contains(&Mark::After {
        note_id: None,
        role: Role::Attention,
    }));
}

#[test]
fn jumps_carry_the_translated_label_and_the_note_ends() {
    let report = analysed(
        vec![correct("n1", 0.0, 0.0)],
        vec![],
        vec![],
        vec![
            jump(JumpKind::Restart, Some("n9"), Some("n1"), "5", "2"),
            jump(JumpKind::SkipForward, Some("n1"), Some("n7"), "2", "4"),
        ],
    );
    let got = marks(
        &report,
        &notation(&["1", "2", "3", "4", "5"]),
        OccurrenceChoice::Latest,
    );
    assert!(got.contains(&Mark::Jump {
        from: JumpEnd::Note("n9".into()),
        to: JumpEnd::Note("n1".into()),
        label: "Restart to m. 2".into(),
        role: Role::Ink,
    }));
    assert!(got.contains(&Mark::Jump {
        from: JumpEnd::Note("n1".into()),
        to: JumpEnd::Note("n7".into()),
        label: "Skip to m. 4".into(),
        role: Role::Ink,
    }));
}

#[test]
fn a_jump_end_without_a_note_uses_the_measure_index_from_the_notation() {
    let report = analysed(
        vec![correct("n1", 0.0, 0.0)],
        vec![],
        vec![],
        vec![jump(JumpKind::Restart, None, None, "X3", "X1")],
    );
    let got = marks(
        &report,
        &notation(&["X1", "X2", "X3"]),
        OccurrenceChoice::Latest,
    );
    assert!(got.contains(&Mark::Jump {
        from: JumpEnd::Measure(2),
        to: JumpEnd::Measure(0),
        label: "Restart to m. X1".into(),
        role: Role::Ink,
    }));
}

#[test]
fn a_jump_end_the_notation_does_not_know_is_dropped() {
    let report = analysed(
        vec![correct("n1", 0.0, 0.0)],
        vec![],
        vec![],
        vec![jump(JumpKind::Restart, None, None, "9", "1")],
    );
    let got = marks(&report, &notation(&["1", "2"]), OccurrenceChoice::Latest);
    assert!(!got.iter().any(|m| matches!(m, Mark::Jump { .. })));
}

#[test]
fn cent_tiers_change_at_5_15_and_30() {
    let cases = [
        (4.9, 1),
        (5.0, 2),
        (14.9, 2),
        (15.0, 3),
        (29.9, 3),
        (30.0, 4),
        (-4.9, 1),
        (-5.0, 2),
        (-14.9, 2),
        (-15.0, 3),
        (-29.9, 3),
        (-30.0, 4),
    ];
    for (cents, expected) in cases {
        let got = marks_of(vec![note(
            "n1",
            "1",
            1,
            1,
            MatchStatus::Correct,
            Some(cents),
            None,
        )]);
        let tiers: Vec<Tier> = got
            .iter()
            .filter_map(|m| match m {
                Mark::Above { tier, .. } => Some(*tier),
                _ => None,
            })
            .collect();
        assert_eq!(tiers, vec![tier(expected)], "{cents} cents");
    }
}

#[test]
fn onset_tiers_follow_the_note_fractions_in_beats() {
    // Quarter-note beats: 4 beats are a whole note, so 1/64 is 0.0625, 3/64 is 0.1875, 3/32 is
    // 0.375 and 3/16 is 0.75.
    let cases = [
        (0.0, 1),
        (0.06, 1),
        (0.0625, 1),
        (0.18, 1),
        (0.1875, 2),
        (0.37, 2),
        (0.375, 3),
        (0.74, 3),
        (0.75, 4),
        (1.0, 4),
        (1.5, 4),
    ];
    for (beats, expected) in cases {
        for signed in [beats, -beats] {
            let got = marks_of(vec![correct_beats("n1", 0.0, signed)]);
            let (shape, role) = if signed < 0.0 {
                (BelowShape::ChevronLeft, Role::Early)
            } else {
                (BelowShape::ChevronRight, Role::Late)
            };
            assert!(
                got.contains(&below("n1", shape, expected, role)),
                "{signed} beats: {got:?}"
            );
        }
    }
}

#[test]
fn a_note_without_a_beats_figure_gets_no_onset_mark() {
    let mut n = correct("n1", 0.0, 80.0);
    n.onset_deviation_beats = None;
    assert!(
        !marks_of(vec![n])
            .iter()
            .any(|m| matches!(m, Mark::Below { .. }))
    );
}

#[test]
fn excluded_notes_have_no_entry_and_so_no_mark() {
    // Left-out notes (chords, grace notes, ornaments, harmonics) are counted, not listed.
    let mut report = analysed(vec![correct("n1", 10.0, 0.0)], vec![], vec![], vec![]);
    report.counts.excluded.grace = 3;
    report.counts.excluded.simultaneous = 2;
    let got = marks(&report, &notation(&["1"]), OccurrenceChoice::Latest);
    assert!(got.iter().all(|m| match m {
        Mark::Above { note_id, .. } | Mark::Below { note_id, .. } => note_id == "n1",
        _ => false,
    }));
}

#[test]
fn a_note_with_neither_figure_is_unmarked() {
    let n = note("n1", "1", 1, 1, MatchStatus::Correct, None, None);
    assert!(marks_of(vec![n]).is_empty());
}

#[test]
fn an_empty_notes_list_gives_no_marks() {
    let report = low_confidence();
    assert!(marks(&report, &notation(&["1"]), OccurrenceChoice::Latest).is_empty());
}

#[test]
fn a_report_that_is_not_analysed_gives_no_marks_even_with_notes() {
    let mut report = analysed(vec![correct("n1", 10.0, 10.0)], vec![], vec![], vec![]);
    report.outcome = hindsight_core::Outcome::NotAnalysable;
    assert!(marks(&report, &notation(&["1"]), OccurrenceChoice::Latest).is_empty());
}

/// A report where n1 is played in pass 1 (sharp), pass 2 attempt 1 (flat) and pass 2 attempt 2
/// (late), and n2 once, in pass 1.
fn repeated() -> hindsight_core::TakeReport {
    analysed(
        vec![
            note("n1", "1", 1, 1, MatchStatus::Correct, Some(10.0), None),
            note("n1", "1", 2, 1, MatchStatus::Correct, Some(-10.0), None),
            note("n1", "1", 2, 2, MatchStatus::Correct, None, Some(250.0)),
            note("n2", "2", 1, 1, MatchStatus::Correct, Some(40.0), None),
        ],
        vec![],
        vec![],
        vec![],
    )
}

#[test]
fn latest_marks_the_last_pass_and_attempt_of_each_note() {
    let got = marks(
        &repeated(),
        &notation(&["1", "2"]),
        OccurrenceChoice::Latest,
    );
    assert_eq!(
        got,
        vec![
            below("n1", BelowShape::ChevronRight, 3, Role::Late),
            above("n2", AboveShape::TriangleUp, 4, Role::Sharp),
        ]
    );
}

#[test]
fn the_default_choice_is_latest() {
    assert_eq!(OccurrenceChoice::default(), OccurrenceChoice::Latest);
}

#[test]
fn a_pass_choice_marks_only_notes_played_in_that_pass() {
    let got = marks(
        &repeated(),
        &notation(&["1", "2"]),
        OccurrenceChoice::Pass(1),
    );
    assert_eq!(
        got,
        vec![
            above("n1", AboveShape::TriangleUp, 2, Role::Sharp),
            above("n2", AboveShape::TriangleUp, 4, Role::Sharp),
        ]
    );
    let got = marks(
        &repeated(),
        &notation(&["1", "2"]),
        OccurrenceChoice::Pass(2),
    );
    assert_eq!(
        got,
        vec![below("n1", BelowShape::ChevronRight, 3, Role::Late)]
    );
}

#[test]
fn an_attempt_choice_marks_only_notes_played_in_that_attempt() {
    let got = marks(
        &repeated(),
        &notation(&["1", "2"]),
        OccurrenceChoice::Attempt(2),
    );
    assert_eq!(
        got,
        vec![below("n1", BelowShape::ChevronRight, 3, Role::Late)]
    );
    let got = marks(
        &repeated(),
        &notation(&["1", "2"]),
        OccurrenceChoice::Attempt(1),
    );
    assert_eq!(
        got,
        vec![
            above("n1", AboveShape::TriangleDown, 2, Role::Flat),
            above("n2", AboveShape::TriangleUp, 4, Role::Sharp),
        ]
    );
}

#[test]
fn a_missed_event_follows_the_chosen_pass() {
    let report = analysed(
        vec![correct("n1", 0.0, 0.0)],
        vec![missed("n3", "3", 1), missed("n3", "3", 2)],
        vec![],
        vec![],
    );
    let ring = |id: &str| Mark::Head {
        note_id: id.into(),
        shape: HeadShape::DashedRing,
        role: Role::Attention,
    };
    let n = notation(&["1", "2", "3"]);
    let rings = |choice| {
        marks(&report, &n, choice)
            .into_iter()
            .filter(|m| matches!(m, Mark::Head { .. }))
            .collect::<Vec<_>>()
    };
    assert_eq!(rings(OccurrenceChoice::Latest), vec![ring("n3")]);
    assert_eq!(rings(OccurrenceChoice::Pass(1)), vec![ring("n3")]);
    assert_eq!(rings(OccurrenceChoice::Pass(3)), vec![]);
}

#[test]
fn a_note_missed_in_an_earlier_pass_but_played_later_is_not_ringed_by_latest() {
    let report = analysed(
        vec![note(
            "n1",
            "1",
            2,
            1,
            MatchStatus::Correct,
            Some(10.0),
            None,
        )],
        vec![missed("n1", "1", 1)],
        vec![],
        vec![],
    );
    let got = marks(&report, &notation(&["1"]), OccurrenceChoice::Latest);
    assert!(!got.iter().any(|m| matches!(m, Mark::Head { .. })));
    let got = marks(&report, &notation(&["1"]), OccurrenceChoice::Pass(1));
    assert!(got.iter().any(|m| matches!(m, Mark::Head { .. })));
}

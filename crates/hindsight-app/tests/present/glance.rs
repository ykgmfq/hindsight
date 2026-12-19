//! `present::glance`: the three tiles of a take report.
// The shared report builders are also included by `compare.rs`.
#![allow(clippy::duplicate_mod)]

use hindsight_app::present::gate::Visibility;
use hindsight_app::present::glance::{
    Glance, MIN_NOTES_FOR_TILE, STEADY_DRIFT_PERCENT, concert_pitch_hz, glance,
};
use hindsight_core::{SectionPassTempo, TakeReport, Tempo};

#[path = "../support/reports.rs"]
mod reports;

const SHOWN: Visibility = Visibility::Shown;

/// An analysed report with the given offset and counts.
fn report(offset: Option<f64>, correct: usize, wrong: usize, missed: usize) -> TakeReport {
    let mut r = reports::analysed(Vec::new(), Vec::new(), Vec::new(), Vec::new());
    r.tuning_offset_cents = offset;
    r.counts.matched = correct + wrong;
    r.counts.correct = correct;
    r.counts.wrong_pitch = wrong;
    r.counts.missed = missed;
    r
}

fn pass(section: &str, number: usize, drift: f64) -> SectionPassTempo {
    SectionPassTempo {
        section_id: section.into(),
        pass: number,
        mean_qpm: 80.0,
        ratio_to_overall: 1.0,
        start_qpm: 80.0,
        end_qpm: 80.0,
        drift_percent: drift,
        n: 10,
    }
}

fn with_passes(mut r: TakeReport, passes: Vec<SectionPassTempo>) -> TakeReport {
    r.tempo = Some(Tempo {
        overall_qpm: Some(80.0),
        section_passes: passes,
    });
    r
}

fn full(passes: Vec<SectionPassTempo>) -> TakeReport {
    with_passes(report(Some(0.0), 46, 2, 4), passes)
}

#[test]
fn pitch_follows_the_offset() {
    for (cents, hz) in [(0.0, 440), (-14.0, 436), (20.0, 445)] {
        let g = glance(&report(Some(cents), 10, 0, 0), SHOWN);
        let pitch = g.pitch.expect("pitch");
        assert_eq!(pitch.hz, hz);
        assert_eq!(pitch.headline, format!("A4 ≈ {hz} Hz"));
        assert_eq!(pitch.n, 10);
        assert!(!pitch.headline.contains("cents") && !pitch.headline.contains("440 Hz,"));
    }
    assert_eq!(concert_pitch_hz(-14.0), 436);
}

#[test]
fn no_offset_gives_no_pitch() {
    assert_eq!(glance(&report(None, 10, 0, 0), SHOWN).pitch, None);
}

#[test]
fn a_hidden_gate_gives_nothing() {
    let r = full(vec![pass("a", 1, 9.0)]);
    for hidden in [
        Visibility::Hidden {
            prompt_rating: true,
        },
        Visibility::Hidden {
            prompt_rating: false,
        },
    ] {
        assert_eq!(glance(&r, hidden), Glance::default());
    }
}

#[test]
fn low_confidence_gives_the_pitch_and_the_status_only() {
    let mut r = reports::low_confidence();
    r.tuning_offset_cents = Some(-14.0);
    let g = glance(&r, SHOWN);
    assert_eq!(g.pitch.expect("pitch").hz, 436);
    let status = g.status.expect("status");
    assert_eq!(status.outcome, "Low confidence");
    assert_eq!(status.reason, "the take does not follow the score");
    assert!(g.tempo.is_none() && g.accuracy.is_none() && g.left_out.is_none());
}

#[test]
fn not_analysable_gives_no_pitch() {
    let mut r = reports::low_confidence();
    r.outcome = hindsight_core::Outcome::NotAnalysable;
    r.tuning_offset_cents = Some(5.0);
    let g = glance(&r, SHOWN);
    assert!(g.pitch.is_none());
    assert_eq!(g.status.expect("status").outcome, "Not analysable");
}

#[test]
fn an_analysed_report_has_no_status() {
    assert_eq!(glance(&full(vec![]), SHOWN).status, None);
}

#[test]
fn tempo_is_steady_below_the_threshold() {
    let just_under = STEADY_DRIFT_PERCENT - 0.1;
    let g = glance(
        &full(vec![pass("a", 1, just_under), pass("a", 2, -just_under)]),
        SHOWN,
    );
    let tile = g.tempo.expect("tempo");
    assert_eq!(tile.word, "Steady");
    assert!(tile.enough);
    assert_eq!(tile.n, 48);
}

#[test]
fn tempo_names_the_largest_drift() {
    let rushing = glance(
        &full(vec![pass("a", 1, 1.0), pass("b", 1, STEADY_DRIFT_PERCENT)]),
        SHOWN,
    )
    .tempo
    .expect("tempo");
    assert_eq!(rushing.word, "Rushing");
    assert_eq!(rushing.phrase, "Speeding up in the second section.");

    let dragging = glance(&full(vec![pass("a", 1, -8.0), pass("b", 1, 5.0)]), SHOWN)
        .tempo
        .expect("tempo");
    assert_eq!(dragging.word, "Dragging");
    assert_eq!(dragging.phrase, "Slowing down in the first section.");
}

#[test]
fn tempo_places_single_sections_and_repeats() {
    let whole = glance(&full(vec![pass("a", 1, 6.0)]), SHOWN)
        .tempo
        .expect("tempo");
    assert_eq!(whole.phrase, "Speeding up through the piece.");

    let again = glance(&full(vec![pass("a", 1, 0.0), pass("a", 2, -6.0)]), SHOWN)
        .tempo
        .expect("tempo");
    assert_eq!(again.phrase, "Slowing down in the second pass.");

    let both = glance(
        &full(vec![
            pass("a", 1, 0.0),
            pass("b", 1, 0.0),
            pass("b", 2, 6.0),
        ]),
        SHOWN,
    )
    .tempo
    .expect("tempo");
    assert_eq!(
        both.phrase,
        "Speeding up in the second section, second pass."
    );
}

#[test]
fn tempo_needs_enough_notes_and_passes() {
    let few = with_passes(
        report(Some(0.0), MIN_NOTES_FOR_TILE - 1, 0, 0),
        vec![pass("a", 1, 9.0)],
    );
    let tile = glance(&few, SHOWN).tempo.expect("tempo");
    assert_eq!(tile.word, "Not enough notes");
    assert!(!tile.enough);

    let enough = with_passes(
        report(Some(0.0), MIN_NOTES_FOR_TILE, 0, 0),
        vec![pass("a", 1, 9.0)],
    );
    assert!(glance(&enough, SHOWN).tempo.expect("tempo").enough);

    assert_eq!(glance(&full(vec![]), SHOWN).tempo, None);
    let mut no_tempo = full(vec![]);
    no_tempo.tempo = None;
    assert_eq!(glance(&no_tempo, SHOWN).tempo, None);
}

#[test]
fn accuracy_counts_written_notes() {
    let tile = glance(&report(Some(0.0), 46, 2, 4), SHOWN)
        .accuracy
        .expect("accuracy");
    assert_eq!(tile.figure, "46 of 52");
    assert_eq!(
        tile.phrase,
        "notes played as written. 4 missed, 2 wrong pitch."
    );
    assert_eq!(tile.n, 52);
    assert!(tile.enough);
}

#[test]
fn accuracy_names_the_largest_departure_first_and_extras_last() {
    let mut r = report(Some(0.0), 40, 5, 2);
    r.counts.extra = 3;
    let tile = glance(&r, SHOWN).accuracy.expect("accuracy");
    assert_eq!(
        tile.phrase,
        "notes played as written. 5 wrong pitch, 2 missed, plus 3 extra."
    );
}

#[test]
fn accuracy_has_no_departures_to_name_when_all_is_right() {
    let tile = glance(&report(Some(0.0), 20, 0, 0), SHOWN)
        .accuracy
        .expect("accuracy");
    assert_eq!(tile.figure, "20 of 20");
    assert_eq!(tile.phrase, "notes played as written.");
}

#[test]
fn accuracy_needs_enough_written_notes() {
    let few = glance(&report(Some(0.0), MIN_NOTES_FOR_TILE - 4, 1, 2), SHOWN)
        .accuracy
        .expect("accuracy");
    assert_eq!(few.figure, "Not enough notes");
    assert!(!few.enough);
    assert_eq!(glance(&report(Some(0.0), 0, 0, 0), SHOWN).accuracy, None);
}

#[test]
fn left_out_line_names_the_reasons() {
    let mut r = report(Some(0.0), 20, 0, 0);
    assert_eq!(glance(&r, SHOWN).left_out, None);

    r.counts.excluded.harmonic = 1;
    assert_eq!(
        glance(&r, SHOWN).left_out.as_deref(),
        Some("1 note left out: harmonics")
    );

    r.counts.excluded.simultaneous = 3;
    r.counts.excluded.rhythm_unfitted = 2;
    assert_eq!(
        glance(&r, SHOWN).left_out.as_deref(),
        Some("6 notes left out: double stops, harmonics, rhythm not fitted")
    );
}

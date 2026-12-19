//! `present::symbols`: what each figure of a note's details shows and says.

use hindsight_app::present::onset::{GRID, ON_THE_BEAT, OVER};
use hindsight_app::present::symbols::{
    CENTS_STEPS, Cell, CentsRange, ONSET_STEPS_NARROW, ONSET_STEPS_NORMAL, OnsetRange, Scale,
    ScaleKind, Symbol, cents_cell, missed_cell, onset_cell, status_cell,
};
use hindsight_core::MatchStatus;
use hindsight_notation::Role;

/// Quarter-note beats for a deviation of `whole_notes`.
fn beats(whole_notes: f64) -> f64 {
    whole_notes * 4.0
}

const DASH: &str = "\u{2013}";

const CENTS_RANGES: [(CentsRange, f64); 3] = [
    (CentsRange::Narrow, 25.0),
    (CentsRange::Normal, 50.0),
    (CentsRange::Wide, 100.0),
];

/// The scale of a cell that has one.
fn scale(cell: &Cell) -> Scale {
    cell.scale.expect("the cell has a scale")
}

#[test]
fn the_cents_marker_sits_at_the_whole_cent_value_over_the_span_of_each_range() {
    for (range, span) in CENTS_RANGES {
        let sharp = cents_cell(Some(17.4), range);
        let s = scale(&sharp);
        assert_eq!(s.kind, ScaleKind::Cents, "{span}");
        assert!(
            (s.position - 17.0 / span).abs() < 1e-9,
            "{span}: {}",
            s.position
        );
        assert!(!s.beyond, "{span}");
        assert_eq!(s.steps, 5, "{span}");
        assert_eq!(s.role(), Role::Sharp, "{span}");
        assert_eq!(sharp.symbol, None, "{span}");
        assert_eq!(sharp.words, "17 cents sharp", "{span}");
        let flat = cents_cell(Some(-17.4), range);
        let s = scale(&flat);
        assert!(
            (s.position + 17.0 / span).abs() < 1e-9,
            "{span}: {}",
            s.position
        );
        assert_eq!(s.role(), Role::Flat, "{span}");
        assert_eq!(flat.words, "17 cents flat", "{span}");
    }
}

#[test]
fn a_figure_that_rounds_to_zero_sits_on_the_target_on_every_range() {
    for (range, span) in CENTS_RANGES {
        for v in [0.0, -0.0, 0.4, -0.4, 0.499] {
            let c = cents_cell(Some(v), range);
            let s = scale(&c);
            assert_eq!(s.position, 0.0, "{span}: {v}");
            assert!(!s.beyond, "{span}: {v}");
            assert_eq!(s.role(), Role::Ink, "{span}: {v}");
            assert_eq!(c.words, "0 cents", "{span}: {v}");
        }
    }
}

#[test]
fn half_a_cent_rounds_away_from_zero_and_the_marker_follows() {
    for (range, span) in CENTS_RANGES {
        let up = cents_cell(Some(0.5), range);
        assert!((scale(&up).position - 1.0 / span).abs() < 1e-9, "{span}");
        assert_eq!(up.words, "1 cent sharp", "{span}");
        let down = cents_cell(Some(-0.5), range);
        assert!((scale(&down).position + 1.0 / span).abs() < 1e-9, "{span}");
        assert_eq!(down.words, "1 cent flat", "{span}");
    }
}

#[test]
fn one_cent_is_singular() {
    let range = CentsRange::Normal;
    assert_eq!(cents_cell(Some(-1.2), range).words, "1 cent flat");
    assert_eq!(cents_cell(Some(2.0), range).words, "2 cents sharp");
}

#[test]
fn the_span_ends_at_the_outermost_cents_and_a_value_past_it_sits_on_the_end() {
    for (range, span) in CENTS_RANGES {
        for (v, position, beyond) in [
            (span, 1.0, false),
            (-span, -1.0, false),
            (span + 1.0, 1.0, true),
            (-span - 1.0, -1.0, true),
            (span * 8.0, 1.0, true),
        ] {
            let s = scale(&cents_cell(Some(v), range));
            assert_eq!((s.position, s.beyond), (position, beyond), "{span}: {v}");
        }
        let c = cents_cell(Some(span + 1.0), range);
        assert_eq!(c.words, format!("{} cents sharp", span + 1.0), "{span}");
    }
}

#[test]
fn the_cents_scale_has_the_same_steps_on_every_range() {
    for (range, span) in CENTS_RANGES {
        assert_eq!(
            scale(&cents_cell(Some(3.0), range)).steps,
            CENTS_STEPS,
            "{span}"
        );
    }
    assert_eq!(CENTS_STEPS, 5);
}

#[test]
fn a_missing_cents_figure_is_a_dash_without_scale_or_words() {
    for c in [
        cents_cell(None, CentsRange::Normal),
        cents_cell(Some(f64::NAN), CentsRange::Wide),
    ] {
        assert_eq!(c.scale, None);
        assert_eq!(c.symbol, None);
        assert_eq!(c.text, DASH);
        assert_eq!(c.words, "");
        assert_eq!(c.spoken(), DASH);
    }
}

#[test]
fn a_scale_cell_has_no_text() {
    let cells = [
        cents_cell(Some(17.0), CentsRange::Normal),
        cents_cell(Some(-300.0), CentsRange::Narrow),
        onset_cell(Some(0.25), OnsetRange::Normal, None),
        onset_cell(Some(0.0), OnsetRange::Narrow, Some(10.0)),
        onset_cell(Some(-8.0), OnsetRange::Normal, None),
    ];
    for c in cells {
        assert!(c.scale.is_some());
        assert_eq!(c.text, "", "{:?}", c.words);
    }
}

#[test]
fn on_the_beat_puts_the_marker_on_the_target_on_both_ranges() {
    for range in [OnsetRange::Narrow, OnsetRange::Normal] {
        for b in [0.0, 0.01, -0.01, beats(ON_THE_BEAT) - 0.0001] {
            let c = onset_cell(Some(b), range, None);
            let s = scale(&c);
            assert_eq!(s.kind, ScaleKind::Onset, "{b}");
            assert_eq!((s.position, s.beyond), (0.0, false), "{b}");
            assert_eq!(s.role(), Role::Ink, "{b}");
            assert_eq!((c.symbol, c.text.as_str()), (None, ""), "{b}");
            assert_eq!(c.words, "on the beat", "{b}");
        }
    }
}

#[test]
fn each_grid_row_is_a_marker_on_its_logarithmic_tick_on_the_normal_range() {
    let rows = [
        (GRID[0], 0.25, "1/32"),
        (GRID[1], 0.5, "1/16"),
        (GRID[2], 0.75, "1/8"),
        (GRID[3], 1.0, "1/4"),
    ];
    for (f, position, name) in rows {
        let late = onset_cell(Some(beats(f)), OnsetRange::Normal, None);
        let s = scale(&late);
        assert!((s.position - position).abs() < 1e-9, "{name}");
        assert!(!s.beyond, "{name}");
        assert_eq!(s.steps, ONSET_STEPS_NORMAL, "{name}");
        assert_eq!(s.role(), Role::Late, "{name}");
        assert_eq!(late.text, "", "{name}");
        assert_eq!(late.words, format!("{name} note late"));
        let early = onset_cell(Some(-beats(f)), OnsetRange::Normal, None);
        let s = scale(&early);
        assert!((s.position + position).abs() < 1e-9, "{name}");
        assert!(!s.beyond, "{name}");
        assert_eq!(s.role(), Role::Early, "{name}");
        assert_eq!(early.words, format!("{name} note early"));
    }
}

#[test]
fn each_grid_row_is_a_marker_on_its_logarithmic_tick_on_the_narrow_range() {
    let rows = [
        (GRID[0], 1.0 / 3.0, "1/32"),
        (GRID[1], 2.0 / 3.0, "1/16"),
        (GRID[2], 1.0, "1/8"),
    ];
    for (f, position, name) in rows {
        let late = onset_cell(Some(beats(f)), OnsetRange::Narrow, None);
        let s = scale(&late);
        assert!((s.position - position).abs() < 1e-9, "{name}");
        assert!(!s.beyond, "{name}");
        assert_eq!(s.steps, ONSET_STEPS_NARROW, "{name}");
        assert_eq!(s.role(), Role::Late, "{name}");
        assert_eq!(late.words, format!("{name} note late"));
        let early = onset_cell(Some(-beats(f)), OnsetRange::Narrow, None);
        let s = scale(&early);
        assert!((s.position + position).abs() < 1e-9, "{name}");
        assert!(!s.beyond, "{name}");
        assert_eq!(s.role(), Role::Early, "{name}");
        assert_eq!(early.words, format!("{name} note early"));
    }
}

#[test]
fn a_quarter_note_and_over_sit_on_the_end_of_the_narrow_range_with_beyond() {
    for (b, words) in [
        (beats(GRID[3]), "1/4 note"),
        (beats(OVER + 0.1), "over 1/4 note"),
    ] {
        let late = onset_cell(Some(b), OnsetRange::Narrow, None);
        let s = scale(&late);
        assert_eq!((s.position, s.beyond), (1.0, true), "{words}");
        assert_eq!(late.words, format!("{words} late"));
        let early = onset_cell(Some(-b), OnsetRange::Narrow, None);
        let s = scale(&early);
        assert_eq!((s.position, s.beyond), (-1.0, true), "{words}");
        assert_eq!(early.words, format!("{words} early"));
    }
}

#[test]
fn over_a_quarter_note_sits_on_the_end_of_the_normal_range_with_beyond() {
    let late = onset_cell(Some(beats(OVER + 0.1)), OnsetRange::Normal, None);
    let s = scale(&late);
    assert_eq!((s.position, s.beyond), (1.0, true));
    assert_eq!(s.role(), Role::Late);
    assert_eq!(late.words, "over 1/4 note late");
    let early = onset_cell(Some(-beats(OVER + 0.1)), OnsetRange::Normal, None);
    let s = scale(&early);
    assert_eq!((s.position, s.beyond), (-1.0, true));
    assert_eq!(s.role(), Role::Early);
    assert_eq!(early.words, "over 1/4 note early");
}

#[test]
fn the_milliseconds_are_added_to_the_words_and_never_to_the_scale() {
    for range in [OnsetRange::Narrow, OnsetRange::Normal] {
        let without = onset_cell(Some(-0.25), range, None);
        let with = onset_cell(Some(-0.25), range, Some(-20.0));
        assert_eq!(without.words, "1/16 note early");
        assert_eq!(with.words, "1/16 note early, 20 ms");
        assert_eq!(with.scale, without.scale);
        assert_eq!(with.text, "");
    }
    let late = onset_cell(Some(0.25), OnsetRange::Normal, Some(24.0));
    assert_eq!(late.words, "1/16 note late, 20 ms");
    let on = onset_cell(Some(0.0), OnsetRange::Normal, Some(10.0));
    assert_eq!(on.words, "on the beat, 10 ms");
    let over = onset_cell(Some(beats(OVER + 0.1)), OnsetRange::Normal, Some(300.0));
    assert_eq!(over.words, "over 1/4 note late, 300 ms");
}

#[test]
fn the_onset_words_are_those_of_the_onset_figure() {
    let c = onset_cell(Some(0.25), OnsetRange::Normal, None);
    assert_eq!(c.words, "1/16 note late");
    assert_eq!(c.spoken(), "1/16 note late");
}

#[test]
fn a_missing_onset_is_a_dash_without_scale_or_words() {
    for range in [OnsetRange::Narrow, OnsetRange::Normal] {
        for ms in [None, Some(10.0)] {
            let c = onset_cell(None, range, ms);
            assert_eq!((c.scale, c.symbol), (None, None));
            assert_eq!(c.text, DASH);
            assert_eq!(c.words, "");
        }
    }
}

#[test]
fn the_ticks_of_the_cents_scale_are_a_fifth_of_the_span_each_side() {
    for (range, span) in CENTS_RANGES {
        let steps = scale(&cents_cell(Some(1.0), range)).steps;
        let ticks = Scale::ticks(ScaleKind::Cents, steps);
        assert_eq!(
            ticks,
            [-1.0, -0.8, -0.6, -0.4, -0.2, 0.2, 0.4, 0.6, 0.8, 1.0],
            "{span}"
        );
    }
}

#[test]
fn the_ticks_of_the_onset_scale_are_one_equal_step_per_doubling() {
    let normal = Scale::ticks(ScaleKind::Onset, ONSET_STEPS_NORMAL);
    assert_eq!(normal, [-1.0, -0.75, -0.5, -0.25, 0.25, 0.5, 0.75, 1.0]);
    let narrow = Scale::ticks(ScaleKind::Onset, ONSET_STEPS_NARROW);
    assert_eq!(narrow.len(), 6);
    for (tick, expected) in
        narrow
            .iter()
            .zip([-1.0, -2.0 / 3.0, -1.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0, 1.0])
    {
        assert!((tick - expected).abs() < 1e-9, "{tick}");
    }
}

#[test]
fn a_status_cell_has_no_scale() {
    for c in [
        status_cell(MatchStatus::Correct),
        status_cell(MatchStatus::WrongPitch),
        missed_cell(),
    ] {
        assert_eq!(c.scale, None);
    }
}

#[test]
fn the_status_keeps_its_word_beside_the_symbol_and_in_the_tooltip() {
    let rows = [
        (
            status_cell(MatchStatus::Correct),
            Symbol::Correct,
            "Correct",
        ),
        (
            status_cell(MatchStatus::WrongPitch),
            Symbol::WrongPitch,
            "Wrong pitch",
        ),
        (missed_cell(), Symbol::Missed, "Missed"),
    ];
    for (cell, symbol, word) in rows {
        assert_eq!(cell.symbol, Some(symbol), "{word}");
        assert_eq!(cell.scale, None, "{word}");
        assert_eq!(cell.text, word);
        assert_eq!(cell.words, word);
    }
}

#[test]
fn every_status_symbol_has_the_role_of_its_mark() {
    let roles = [
        (Symbol::Correct, Role::Ink),
        (Symbol::WrongPitch, Role::Attention),
        (Symbol::Missed, Role::Attention),
    ];
    for (symbol, role) in roles {
        assert_eq!(symbol.role(), role, "{symbol:?}");
    }
}

#[test]
fn no_words_contain_a_symbol_character_or_about() {
    let cells = [
        cents_cell(Some(17.0), CentsRange::Normal),
        cents_cell(Some(-3.0), CentsRange::Wide),
        onset_cell(Some(0.25), OnsetRange::Normal, None),
        onset_cell(Some(-8.0), OnsetRange::Narrow, None),
        onset_cell(Some(0.0), OnsetRange::Normal, None),
        status_cell(MatchStatus::WrongPitch),
        missed_cell(),
    ];
    for c in cells {
        for ch in c.words.chars() {
            assert!(ch.is_ascii(), "{:?}", c.words);
        }
        assert!(!c.words.contains("about"), "{:?}", c.words);
    }
}

//! `present::symbols`: what each figure of a note's details shows and says.

use hindsight_app::present::onset::{GRID, ON_THE_BEAT, OVER};
use hindsight_app::present::symbols::{
    Cell, NoteValue, Scale, ScaleKind, Symbol, cents_cell, missed_cell, onset_cell, status_cell,
};
use hindsight_core::MatchStatus;
use hindsight_notation::Role;

/// Quarter-note beats for a deviation of `whole_notes`.
fn beats(whole_notes: f64) -> f64 {
    whole_notes * 4.0
}

const DASH: &str = "\u{2013}";

/// The scale of a cell that has one.
fn scale(cell: &Cell) -> Scale {
    cell.scale.expect("the cell has a scale")
}

#[test]
fn sharp_cents_put_the_marker_right_of_the_target_with_the_signed_whole_cents() {
    let c = cents_cell(Some(17.4));
    let s = scale(&c);
    assert_eq!(s.kind, ScaleKind::Cents);
    assert!((s.position - 17.0 / 50.0).abs() < 1e-9, "{}", s.position);
    assert!(!s.beyond);
    assert_eq!(s.role(), Role::Sharp);
    assert_eq!((c.symbol, c.note, c.over), (None, None, false));
    assert_eq!(c.text, "+17");
    assert_eq!(c.words, "17 cents sharp");
}

#[test]
fn flat_cents_put_the_marker_left_of_the_target_and_keep_the_minus_sign() {
    let c = cents_cell(Some(-17.4));
    let s = scale(&c);
    assert!((s.position + 17.0 / 50.0).abs() < 1e-9, "{}", s.position);
    assert_eq!(s.role(), Role::Flat);
    assert_eq!(c.text, "-17");
    assert_eq!(c.words, "17 cents flat");
}

#[test]
fn a_figure_that_rounds_to_zero_sits_on_the_target_with_no_sign() {
    for v in [0.0, -0.0, 0.4, -0.4, 0.499] {
        let c = cents_cell(Some(v));
        let s = scale(&c);
        assert_eq!(s.position, 0.0, "{v}");
        assert!(!s.beyond, "{v}");
        assert_eq!(s.role(), Role::Ink, "{v}");
        assert_eq!(c.text, "0", "{v}");
        assert_eq!(c.words, "0 cents", "{v}");
    }
}

#[test]
fn half_a_cent_rounds_away_from_zero_and_the_marker_follows() {
    let up = cents_cell(Some(0.5));
    assert!((scale(&up).position - 1.0 / 50.0).abs() < 1e-9);
    assert_eq!(up.words, "1 cent sharp");
    let down = cents_cell(Some(-0.5));
    assert!((scale(&down).position + 1.0 / 50.0).abs() < 1e-9);
    assert_eq!(down.text, "-1");
}

#[test]
fn one_cent_is_singular() {
    assert_eq!(cents_cell(Some(-1.2)).words, "1 cent flat");
    assert_eq!(cents_cell(Some(2.0)).words, "2 cents sharp");
}

#[test]
fn the_span_ends_at_fifty_cents_and_a_value_past_it_sits_on_the_end() {
    for (v, position, beyond) in [
        (50.0, 1.0, false),
        (-50.0, -1.0, false),
        (51.0, 1.0, true),
        (-51.0, -1.0, true),
        (400.0, 1.0, true),
    ] {
        let s = scale(&cents_cell(Some(v)));
        assert_eq!((s.position, s.beyond), (position, beyond), "{v}");
    }
    assert_eq!(cents_cell(Some(51.0)).words, "51 cents sharp");
}

#[test]
fn a_missing_cents_figure_is_a_dash_without_scale_or_words() {
    for c in [cents_cell(None), cents_cell(Some(f64::NAN))] {
        assert_eq!(c.scale, None);
        assert_eq!(c.symbol, None);
        assert_eq!(c.text, DASH);
        assert_eq!(c.words, "");
        assert_eq!(c.spoken(), DASH);
    }
}

#[test]
fn on_the_beat_puts_the_marker_on_the_target_with_the_words_in_the_tooltip_only() {
    for b in [0.0, 0.01, -0.01, beats(ON_THE_BEAT) - 0.0001] {
        let c = onset_cell(Some(b));
        let s = scale(&c);
        assert_eq!(s.kind, ScaleKind::Onset, "{b}");
        assert_eq!((s.position, s.beyond), (0.0, false), "{b}");
        assert_eq!(s.role(), Role::Ink, "{b}");
        assert_eq!((c.symbol, c.note, c.over), (None, None, false), "{b}");
        assert_eq!(c.text, "", "{b}");
        assert_eq!(c.words, "on the beat", "{b}");
    }
}

#[test]
fn each_grid_row_is_a_marker_on_its_tick_and_a_note_symbol_with_its_words() {
    let rows = [
        (GRID[0], NoteValue::ThirtySecond, 0.125, "1/32"),
        (GRID[1], NoteValue::Sixteenth, 0.25, "1/16"),
        (GRID[2], NoteValue::Eighth, 0.5, "1/8"),
        (GRID[3], NoteValue::Quarter, 1.0, "1/4"),
    ];
    for (f, note, position, name) in rows {
        let late = onset_cell(Some(beats(f)));
        let s = scale(&late);
        assert!((s.position - position).abs() < 1e-9, "{name}");
        assert!(!s.beyond, "{name}");
        assert_eq!(s.role(), Role::Late, "{name}");
        assert_eq!((late.note, late.over), (Some(note), false), "{name}");
        assert_eq!(late.text, "", "{name}");
        assert_eq!(late.words, format!("{name} note late"));
        let early = onset_cell(Some(-beats(f)));
        let s = scale(&early);
        assert!((s.position + position).abs() < 1e-9, "{name}");
        assert_eq!(s.role(), Role::Early, "{name}");
        assert_eq!((early.note, early.over), (Some(note), false), "{name}");
        assert_eq!(early.words, format!("{name} note early"));
    }
}

#[test]
fn over_a_quarter_note_sits_on_the_end_with_a_greater_than_sign_and_a_quarter_note() {
    let late = onset_cell(Some(beats(OVER + 0.1)));
    let s = scale(&late);
    assert_eq!((s.position, s.beyond), (1.0, true));
    assert_eq!(s.role(), Role::Late);
    assert_eq!((late.note, late.over), (Some(NoteValue::Quarter), true));
    assert_eq!(late.words, "over 1/4 note late");
    let early = onset_cell(Some(-beats(OVER + 0.1)));
    let s = scale(&early);
    assert_eq!((s.position, s.beyond), (-1.0, true));
    assert_eq!(s.role(), Role::Early);
    assert_eq!(early.words, "over 1/4 note early");
}

#[test]
fn the_onset_words_are_those_of_the_onset_figure() {
    let c = onset_cell(Some(0.25));
    assert_eq!(c.words, "1/16 note late");
    assert_eq!(c.spoken(), "1/16 note late");
}

#[test]
fn a_missing_onset_is_a_dash_without_scale_or_words() {
    let c = onset_cell(None);
    assert_eq!(
        (c.scale, c.symbol, c.note, c.over),
        (None, None, None, false)
    );
    assert_eq!(c.text, DASH);
    assert_eq!(c.words, "");
}

#[test]
fn the_ticks_of_the_cents_scale_are_every_ten_cents_each_side() {
    assert_eq!(
        Scale::ticks(ScaleKind::Cents),
        [-1.0, -0.8, -0.6, -0.4, -0.2, 0.2, 0.4, 0.6, 0.8, 1.0]
    );
}

#[test]
fn the_ticks_of_the_onset_scale_are_the_note_fraction_steps_each_side() {
    assert_eq!(
        Scale::ticks(ScaleKind::Onset),
        [-1.0, -0.5, -0.25, -0.125, 0.125, 0.25, 0.5, 1.0]
    );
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
        assert_eq!((cell.note, cell.over), (None, false), "{word}");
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
        cents_cell(Some(17.0)),
        cents_cell(Some(-3.0)),
        onset_cell(Some(0.25)),
        onset_cell(Some(-8.0)),
        onset_cell(Some(0.0)),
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

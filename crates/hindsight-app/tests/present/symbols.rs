//! `present::symbols`: what each figure of a note's details shows and says.

use hindsight_app::present::onset::{GRID, ON_THE_BEAT, OVER};
use hindsight_app::present::symbols::{
    NoteValue, Symbol, cents_cell, missed_cell, onset_cell, status_cell,
};
use hindsight_core::MatchStatus;
use hindsight_notation::Role;

/// Quarter-note beats for a deviation of `whole_notes`.
fn beats(whole_notes: f64) -> f64 {
    whole_notes * 4.0
}

const DASH: &str = "\u{2013}";

#[test]
fn sharp_cents_show_a_triangle_up_and_the_signed_whole_cents() {
    let c = cents_cell(Some(17.4));
    assert_eq!(c.symbol, Some(Symbol::Sharp));
    assert_eq!((c.note, c.over), (None, false));
    assert_eq!(c.text, "+17");
    assert_eq!(c.words, "17 cents sharp");
}

#[test]
fn flat_cents_show_a_triangle_down_and_keep_the_minus_sign() {
    let c = cents_cell(Some(-17.4));
    assert_eq!(c.symbol, Some(Symbol::Flat));
    assert_eq!(c.text, "-17");
    assert_eq!(c.words, "17 cents flat");
}

#[test]
fn a_figure_that_rounds_to_zero_is_a_neutral_dot_with_no_sign() {
    for v in [0.0, -0.0, 0.4, -0.4, 0.499] {
        let c = cents_cell(Some(v));
        assert_eq!(c.symbol, Some(Symbol::Neutral), "{v}");
        assert_eq!(c.text, "0", "{v}");
        assert_eq!(c.words, "0 cents", "{v}");
    }
}

#[test]
fn half_a_cent_rounds_away_from_zero_and_the_symbol_follows() {
    assert_eq!(cents_cell(Some(0.5)).symbol, Some(Symbol::Sharp));
    assert_eq!(cents_cell(Some(0.5)).words, "1 cent sharp");
    assert_eq!(cents_cell(Some(-0.5)).symbol, Some(Symbol::Flat));
    assert_eq!(cents_cell(Some(-0.5)).text, "-1");
}

#[test]
fn one_cent_is_singular() {
    assert_eq!(cents_cell(Some(-1.2)).words, "1 cent flat");
    assert_eq!(cents_cell(Some(2.0)).words, "2 cents sharp");
}

#[test]
fn a_missing_cents_figure_is_a_dash_without_symbol_or_words() {
    for c in [cents_cell(None), cents_cell(Some(f64::NAN))] {
        assert_eq!(c.symbol, None);
        assert_eq!(c.text, DASH);
        assert_eq!(c.words, "");
        assert_eq!(c.spoken(), DASH);
    }
}

#[test]
fn on_the_beat_is_a_neutral_dot_with_the_words_in_the_tooltip_only() {
    for b in [0.0, 0.01, -0.01, beats(ON_THE_BEAT) - 0.0001] {
        let c = onset_cell(Some(b));
        assert_eq!(c.symbol, Some(Symbol::Neutral), "{b}");
        assert_eq!((c.note, c.over), (None, false), "{b}");
        assert_eq!(c.text, "", "{b}");
        assert_eq!(c.words, "on the beat", "{b}");
    }
}

#[test]
fn each_grid_row_is_a_chevron_and_a_note_symbol_with_its_words() {
    let rows = [
        (GRID[0], NoteValue::ThirtySecond, "1/32"),
        (GRID[1], NoteValue::Sixteenth, "1/16"),
        (GRID[2], NoteValue::Eighth, "1/8"),
        (GRID[3], NoteValue::Quarter, "1/4"),
    ];
    for (f, note, name) in rows {
        let late = onset_cell(Some(beats(f)));
        assert_eq!(late.symbol, Some(Symbol::Late), "{name}");
        assert_eq!((late.note, late.over), (Some(note), false), "{name}");
        assert_eq!(late.text, "", "{name}");
        assert_eq!(late.words, format!("{name} note late"));
        let early = onset_cell(Some(-beats(f)));
        assert_eq!(early.symbol, Some(Symbol::Early), "{name}");
        assert_eq!((early.note, early.over), (Some(note), false), "{name}");
        assert_eq!(early.words, format!("{name} note early"));
    }
}

#[test]
fn over_a_quarter_note_is_a_chevron_a_greater_than_sign_and_a_quarter_note() {
    let late = onset_cell(Some(beats(OVER + 0.1)));
    assert_eq!(late.symbol, Some(Symbol::Late));
    assert_eq!((late.note, late.over), (Some(NoteValue::Quarter), true));
    assert_eq!(late.words, "over 1/4 note late");
    let early = onset_cell(Some(-beats(OVER + 0.1)));
    assert_eq!(early.symbol, Some(Symbol::Early));
    assert_eq!(early.words, "over 1/4 note early");
}

#[test]
fn the_onset_words_are_those_of_the_onset_figure() {
    let c = onset_cell(Some(0.25));
    assert_eq!(c.words, "1/16 note late");
    assert_eq!(c.spoken(), "1/16 note late");
}

#[test]
fn a_missing_onset_is_a_dash_without_symbol_or_words() {
    let c = onset_cell(None);
    assert_eq!((c.symbol, c.note, c.over), (None, None, false));
    assert_eq!(c.text, DASH);
    assert_eq!(c.words, "");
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
fn every_symbol_has_the_role_of_its_mark() {
    let roles = [
        (Symbol::Sharp, Role::Sharp),
        (Symbol::Flat, Role::Flat),
        (Symbol::Early, Role::Early),
        (Symbol::Late, Role::Late),
        (Symbol::Neutral, Role::Ink),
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

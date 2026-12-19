//! `present::onset`: the engine's onset deviation in beats as a fraction of a whole note.

use hindsight_app::present::onset::{
    Direction, GRID, ON_THE_BEAT, OVER, byline, note_fraction, spread_fraction,
};
use hindsight_app::present::symbols::NoteValue;

/// Quarter-note beats for a deviation of `whole_notes`.
fn beats(whole_notes: f64) -> f64 {
    whole_notes * 4.0
}

/// The words and tier of a note `whole_notes` late.
fn late(whole_notes: f64) -> (String, u8) {
    let f = note_fraction(beats(whole_notes));
    (f.words, f.tier.get())
}

#[test]
fn the_cut_offs_are_the_contract_values() {
    assert_eq!(ON_THE_BEAT, 1.0 / 64.0);
    assert_eq!(GRID, [1.0 / 32.0, 1.0 / 16.0, 1.0 / 8.0, 1.0 / 4.0]);
    assert_eq!(OVER, 1.0 / 4.0);
}

#[test]
fn under_a_sixty_fourth_reads_on_the_beat_with_no_direction_in_the_words() {
    for b in [0.0, -0.0, 0.01, -0.01, beats(ON_THE_BEAT) - 0.0001] {
        let f = note_fraction(b);
        assert_eq!(f.words, "on the beat", "{b} beats");
        assert_eq!(f.tier.get(), 1);
    }
}

#[test]
fn the_mark_keeps_the_sign_even_on_the_beat() {
    assert_eq!(note_fraction(-0.01).direction, Direction::Early);
    assert_eq!(note_fraction(0.01).direction, Direction::Late);
    assert_eq!(note_fraction(0.0).direction, Direction::Late);
}

#[test]
fn each_grid_fraction_has_its_tier_and_words_in_both_directions() {
    let rows = [
        (GRID[0], "1/32", 1),
        (GRID[1], "1/16", 2),
        (GRID[2], "1/8", 3),
        (GRID[3], "1/4", 4),
    ];
    for (f, name, tier) in rows {
        let late = note_fraction(beats(f));
        assert_eq!(late.words, format!("{name} note late"));
        assert_eq!((late.tier.get(), late.direction), (tier, Direction::Late));
        let early = note_fraction(-beats(f));
        assert_eq!(early.words, format!("{name} note early"));
        assert_eq!(
            (early.tier.get(), early.direction),
            (tier, Direction::Early)
        );
    }
}

#[test]
fn the_wording_never_says_about() {
    for b in [0.0, 0.1, 0.25, 0.5, 1.0, 2.0, -0.25, -1.0, -3.0] {
        assert!(!note_fraction(b).words.contains("about"), "{b}");
    }
}

#[test]
fn each_grid_row_has_its_note_value() {
    let rows = [
        (GRID[0], NoteValue::ThirtySecond),
        (GRID[1], NoteValue::Sixteenth),
        (GRID[2], NoteValue::Eighth),
        (GRID[3], NoteValue::Quarter),
    ];
    for (f, note) in rows {
        assert_eq!(note_fraction(beats(f)).note, Some(note), "{f}");
        assert_eq!(note_fraction(-beats(f)).note, Some(note), "{f}");
        assert!(!note_fraction(beats(f)).over);
    }
}

#[test]
fn on_the_beat_and_over_a_quarter_have_no_note_value() {
    let on = note_fraction(0.0);
    assert_eq!((on.note, on.over), (None, false));
    let over = note_fraction(beats(OVER + 0.1));
    assert_eq!((over.note, over.over), (None, true));
}

#[test]
fn a_quarter_beat_is_a_sixteenth_note() {
    assert_eq!(note_fraction(0.25).words, "1/16 note late");
    assert_eq!(note_fraction(-0.25).words, "1/16 note early");
}

#[test]
fn the_sixty_fourth_itself_is_the_first_fraction() {
    assert_eq!(late(ON_THE_BEAT), ("1/32 note late".into(), 1));
}

#[test]
fn each_midpoint_on_its_boundary_rounds_up() {
    let midpoints = [
        (3.0 / 64.0, "1/16", 2),
        (3.0 / 32.0, "1/8", 3),
        (3.0 / 16.0, "1/4", 4),
    ];
    for (f, name, tier) in midpoints {
        assert_eq!(late(f), (format!("{name} note late"), tier), "{f}");
        let (words, below) = late(f - 0.0001);
        assert_eq!(below, tier - 1, "just under {f}: {words}");
    }
}

#[test]
fn exactly_a_quarter_note_is_still_a_fraction_and_over_it_is_not() {
    assert_eq!(late(OVER), ("1/4 note late".into(), 4));
    assert_eq!(late(OVER + 0.001), ("over 1/4 note late".into(), 4));
    let early = note_fraction(-beats(OVER + 0.5));
    assert_eq!(early.words, "over 1/4 note early");
    assert_eq!((early.tier.get(), early.direction), (4, Direction::Early));
}

#[test]
fn a_figure_that_is_not_a_number_reads_on_the_beat() {
    assert_eq!(note_fraction(f64::NAN).words, "on the beat");
}

#[test]
fn a_spread_has_a_size_and_no_direction() {
    let rows = [
        (0.0, "±1/64 note"),
        (beats(ON_THE_BEAT) - 0.001, "±1/64 note"),
        (beats(GRID[0]), "±1/32 note"),
        (beats(3.0 / 64.0), "±1/16 note"),
        (beats(GRID[1]), "±1/16 note"),
        (beats(3.0 / 32.0), "±1/8 note"),
        (beats(GRID[2]), "±1/8 note"),
        (beats(3.0 / 16.0), "±1/4 note"),
        (beats(OVER), "±1/4 note"),
        (beats(OVER) + 0.01, "over ±1/4 note"),
    ];
    for (b, words) in rows {
        assert_eq!(spread_fraction(b).words, words, "{b} beats");
    }
}

#[test]
fn the_byline_is_the_signed_milliseconds_in_ten_millisecond_steps() {
    assert_eq!(byline(18.0), "+20 ms");
    assert_eq!(byline(-14.0), "-10 ms");
    assert_eq!(byline(-4.0), "0 ms");
}

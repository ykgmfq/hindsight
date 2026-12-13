//! The fixed intonation reference `melodic-pythagorean-a`, version 1 (research R10).
//!
//! A note's reference is equal temperament plus `1.955 cents x k`, where `k` is the note's
//! distance in fifths from A on the line of fifths, read from its written spelling. Sharps and
//! leading notes come out high, flats low, and the open strings fall where pure fifths tuned from
//! A put them.

use crate::score::model::{Pitch, Step};
use crate::types::Reference;

/// How much a pure fifth (701.955 cents) exceeds the tempered fifth, in cents.
pub(crate) const FIFTH_EXCESS_CENTS: f64 = 1.955;

/// Position of a spelling on the line of fifths, with A at 0: F=-1, C=0, G=1, D=2, A=3, E=4,
/// B=5 (all minus 3 so that A is 0), plus 7 per sharp.
pub(crate) fn fifths_from_a(step: Step, alter: i32) -> i32 {
    let letter = match step {
        Step::F => -1,
        Step::C => 0,
        Step::G => 1,
        Step::D => 2,
        Step::A => 3,
        Step::E => 4,
        Step::B => 5,
    };
    letter + 7 * alter - 3
}

/// The reference's departure from equal temperament for a written spelling, in cents.
pub(crate) fn offset_cents(step: Step, alter: i32) -> f64 {
    FIFTH_EXCESS_CENTS * f64::from(fifths_from_a(step, alter))
}

/// The reference pitch of a written note in absolute cents (MIDI number x 100, so A4 = 6900).
pub(crate) fn reference_cents(pitch: &Pitch) -> f64 {
    f64::from(pitch.midi) * 100.0 + offset_cents(pitch.step, pitch.alter)
}

/// The reference named in every report.
pub(crate) fn reference() -> Reference {
    Reference::melodic_pythagorean_a()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(step: Step, alter: i32, octave: i32) -> f64 {
        let p = Pitch::new(step, alter, octave);
        reference_cents(&p) - f64::from(p.midi) * 100.0
    }

    #[test]
    fn the_r10_examples() {
        let near = |a: f64, b: f64| (a - b).abs() < 0.06;
        assert!(near(dev(Step::C, 1, 4), 7.8), "C# {}", dev(Step::C, 1, 4));
        assert!(near(dev(Step::D, -1, 4), -15.6));
        assert!(near(dev(Step::F, 0, 3), -7.8));
        assert!(near(dev(Step::E, 0, 4), 2.0));
    }

    #[test]
    fn open_strings_sit_where_pure_fifths_from_a_put_them() {
        let near = |a: f64, b: f64| (a - b).abs() < 0.06;
        assert!(near(dev(Step::C, 0, 2), -5.9));
        assert!(near(dev(Step::G, 0, 2), -3.9));
        assert!(near(dev(Step::D, 0, 3), -2.0));
        assert!(near(dev(Step::A, 0, 3), 0.0));
    }

    #[test]
    fn a4_is_the_anchor_and_octaves_do_not_matter() {
        let a4 = Pitch::new(Step::A, 0, 4);
        assert_eq!(reference_cents(&a4), 6900.0);
        let a2 = Pitch::new(Step::A, 0, 2);
        assert_eq!(reference_cents(&a2), 4500.0);
        assert_eq!(dev(Step::E, 0, 2), dev(Step::E, 0, 5));
    }

    #[test]
    fn enharmonic_spellings_differ_by_the_pythagorean_comma() {
        // C# and Db are twelve fifths apart: 12 x 1.955 = 23.46 cents.
        let comma = dev(Step::C, 1, 4) - dev(Step::D, -1, 4);
        assert!((comma - 23.46).abs() < 0.01, "{comma}");
    }

    #[test]
    fn the_reference_constant() {
        let r = reference();
        assert_eq!((r.id.as_str(), r.version), ("melodic-pythagorean-a", 1));
    }
}

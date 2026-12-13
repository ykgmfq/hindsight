//! Derivations from the score's own markings (spec.md, Key entities: Score). Pure functions.

use super::model::{ExcludedReason, Fingering, Subdivision, TimeSignature};
use crate::types::Rational;
use num_rational::Ratio;

/// MIDI number of the open string: 1 = A3, 2 = D3, 3 = G2, 4 = C2.
pub(crate) fn open_string_midi(string: u8) -> Option<i32> {
    match string {
        1 => Some(57),
        2 => Some(50),
        3 => Some(43),
        4 => Some(36),
        _ => None,
    }
}

/// The name of a hand position for `x` semitones between the open string and the first finger
/// (closed hand). Half position is x = 1, first position x = 2, and so on; the "extended"
/// positions sit between the whole positions.
pub(crate) fn position_for_x(x: i32) -> String {
    const ROMAN: [&str; 12] = [
        "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII",
    ];
    if x <= 1 {
        return "half".to_string();
    }
    match x {
        2 => "I".to_string(),
        3 => "II".to_string(),
        4 => "II-ext".to_string(),
        5 => "III".to_string(),
        6 => "III-ext".to_string(),
        _ => {
            // From x = 7: IV, IV-ext, V, V-ext, VI, ...
            let k = (x - 7) / 2;
            let roman = ROMAN.get(3 + k as usize).copied().unwrap_or("XII+");
            if (x - 7) % 2 == 0 {
                roman.to_string()
            } else {
                format!("{roman}-ext")
            }
        }
    }
}

/// Position derived only when both string and fingering are marked (spec.md, Key entities: Score).
pub(crate) fn derive_position(
    string: Option<u8>,
    fingering: Option<Fingering>,
    midi: i32,
) -> Option<String> {
    let string = string?;
    let fingering = fingering?;
    let open = open_string_midi(string)?;
    match fingering {
        Fingering::Thumb => Some("thumb".to_string()),
        Fingering::Finger(0) => Some("open".to_string()),
        Fingering::Finger(f) => {
            let semitones = midi - open;
            Some(position_for_x(semitones - (f as i32 - 1)))
        }
    }
}

/// Subdivision of the beat of the time signature's denominator (ADR 0009).
pub(crate) fn subdivision(offset: Rational, ts: TimeSignature) -> Subdivision {
    let beat = ts.beat_length().0;
    let within = offset.0 - beat * (offset.0 / beat).floor();
    let frac = within / beat;
    let r = |n: i64, d: i64| Ratio::new(n, d);
    if frac == r(0, 1) {
        Subdivision::Beat
    } else if frac == r(1, 2) {
        Subdivision::Half
    } else if frac == r(1, 4) {
        Subdivision::Quarter
    } else if frac == r(3, 4) {
        Subdivision::ThreeQuarters
    } else if frac == r(1, 3) {
        Subdivision::Third
    } else if frac == r(2, 3) {
        Subdivision::TwoThirds
    } else {
        Subdivision::Other
    }
}

/// Why a note is aligned but never measured (spec.md, Key entities: Score): trills and tremolo,
/// harmonics.
pub(crate) fn excluded_reason(ornament: bool, harmonic: bool) -> Option<ExcludedReason> {
    if ornament {
        Some(ExcludedReason::Ornament)
    } else if harmonic {
        Some(ExcludedReason::Harmonic)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_names() {
        let names: Vec<_> = (0..=14).map(position_for_x).collect();
        assert_eq!(
            names,
            [
                "half", "half", "I", "II", "II-ext", "III", "III-ext", "IV", "IV-ext", "V",
                "V-ext", "VI", "VI-ext", "VII", "VII-ext"
            ]
        );
    }

    #[test]
    fn open_strings_and_thumb() {
        assert_eq!(
            derive_position(Some(3), Some(Fingering::Finger(0)), 43).as_deref(),
            Some("open")
        );
        assert_eq!(
            derive_position(Some(2), Some(Fingering::Thumb), 62).as_deref(),
            Some("thumb")
        );
        assert_eq!(derive_position(None, Some(Fingering::Finger(1)), 45), None);
        assert_eq!(derive_position(Some(1), None, 59), None);
        assert_eq!(
            derive_position(Some(9), Some(Fingering::Finger(1)), 59),
            None
        );
    }

    #[test]
    fn closed_hand_derivation() {
        // A string (A3 = 57): B3 with finger 1 is first position; C4 with finger 1 is second.
        assert_eq!(
            derive_position(Some(1), Some(Fingering::Finger(1)), 59).as_deref(),
            Some("I")
        );
        assert_eq!(
            derive_position(Some(1), Some(Fingering::Finger(1)), 60).as_deref(),
            Some("II")
        );
        // Finger 4 three semitones above finger 1: D4 (62) with finger 4 on the A string, so
        // x = 5 - 3 = 2.
        assert_eq!(
            derive_position(Some(1), Some(Fingering::Finger(4)), 62).as_deref(),
            Some("I")
        );
        assert_eq!(
            derive_position(Some(1), Some(Fingering::Finger(1)), 58).as_deref(),
            Some("half")
        );
        assert_eq!(
            derive_position(Some(1), Some(Fingering::Finger(1)), 64).as_deref(),
            Some("IV")
        );
    }

    #[test]
    fn every_subdivision() {
        let four_four = TimeSignature {
            beats: 4,
            beat_type: 4,
        };
        let s = |n, d| subdivision(Rational::new(n, d), four_four);
        assert_eq!(s(0, 1), Subdivision::Beat);
        assert_eq!(s(3, 1), Subdivision::Beat);
        assert_eq!(s(1, 2), Subdivision::Half);
        assert_eq!(s(5, 2), Subdivision::Half);
        assert_eq!(s(1, 4), Subdivision::Quarter);
        assert_eq!(s(7, 4), Subdivision::ThreeQuarters);
        assert_eq!(s(4, 3), Subdivision::Third);
        assert_eq!(s(5, 3), Subdivision::TwoThirds);
        assert_eq!(s(1, 5), Subdivision::Other);
        // In 6/8 the beat is an eighth note (half a quarter).
        let six_eight = TimeSignature {
            beats: 6,
            beat_type: 8,
        };
        assert_eq!(
            subdivision(Rational::new(1, 2), six_eight),
            Subdivision::Beat
        );
        assert_eq!(
            subdivision(Rational::new(3, 4), six_eight),
            Subdivision::Half
        );
    }

    #[test]
    fn exclusion_reasons() {
        assert_eq!(excluded_reason(true, true), Some(ExcludedReason::Ornament));
        assert_eq!(excluded_reason(false, true), Some(ExcludedReason::Harmonic));
        assert_eq!(excluded_reason(false, false), None);
    }
}

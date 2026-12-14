//! Staff geometry and the drawing of clefs, key signatures, time signatures and ledger lines
//! in system-local staff spaces; see `items.rs`.

use crate::geom::Point;
use crate::glyph::{Glyph, LEDGER_LINE_EXTENSION, LEDGER_LINE_THICKNESS, STAFF_LINE_THICKNESS};
use crate::items::{ItemTag, SysBuilder, TagKind};
use hindsight_core::{Clef, ClefSign, Step, TimeSignature, WrittenPitch};

/// Space after a clef, a key signature or a time signature.
const TRAILING_GAP: f32 = 1.0;
/// Space between two accidentals of a key signature.
const KEY_SPACING: f32 = 0.1;
/// Scale of the 8vb clef at change size (it has no change glyph).
const CHANGE_SCALE: f32 = 0.75;

/// The number of diatonic steps of a pitch above C0, counting only natural notes.
fn diatonic_index(step: Step, octave: i32) -> i32 {
    let s = match step {
        Step::C => 0,
        Step::D => 1,
        Step::E => 2,
        Step::F => 3,
        Step::G => 4,
        Step::A => 5,
        Step::B => 6,
    };
    octave * 7 + s
}

/// Staff position of a written pitch under a clef: 0 is the bottom line, each step is half a
/// staff space (a space is odd, a line even), negative below the staff.
pub fn staff_position(clef: &Clef, pitch: &WrittenPitch) -> i32 {
    let (step, octave) = match clef.sign {
        ClefSign::G => (Step::G, 4),
        ClefSign::F => (Step::F, 3),
        ClefSign::C => (Step::C, 4),
    };
    let reference = diatonic_index(step, octave + clef.octave_change);
    2 * (clef.line - 1) + diatonic_index(pitch.step, pitch.octave) - reference
}

/// y of a staff position: line k (position 2k) is at y = 4 - k.
pub fn y_of_pos(pos: i32) -> f32 {
    4.0 - pos as f32 * 0.5
}

/// Five staff lines from `x0` to `x1`.
pub fn staff_lines(x0: f32, x1: f32, b: &mut SysBuilder) {
    for k in 0..5 {
        let y = k as f32;
        b.line(
            Point { x: x0, y },
            Point { x: x1, y },
            STAFF_LINE_THICKNESS,
            ItemTag::new(TagKind::StaffLine),
        );
    }
}

/// Glyph and scale of a clef; only the treble clef has an 8vb form.
fn clef_glyph(clef: &Clef, change: bool) -> (Glyph, f32) {
    match (clef.sign, change) {
        (ClefSign::G, true) if clef.octave_change == -1 => (Glyph::GClef8vb, CHANGE_SCALE),
        (ClefSign::G, false) if clef.octave_change == -1 => (Glyph::GClef8vb, 1.0),
        (ClefSign::G, true) => (Glyph::GClefChange, 1.0),
        (ClefSign::G, false) => (Glyph::GClef, 1.0),
        (ClefSign::F, true) => (Glyph::FClefChange, 1.0),
        (ClefSign::F, false) => (Glyph::FClef, 1.0),
        (ClefSign::C, true) => (Glyph::CClefChange, 1.0),
        (ClefSign::C, false) => (Glyph::CClef, 1.0),
    }
}

/// Width taken by a clef (full size, or change size), glyph plus the gap after it.
pub fn clef_width(clef: &Clef, change: bool) -> f32 {
    let (glyph, scale) = clef_glyph(clef, change);
    glyph.bounds().width * scale + TRAILING_GAP
}

/// Draws a clef with its left edge at `x`; returns its width as [`clef_width`].
pub fn clef_items(clef: &Clef, x: f32, change: bool, measure: usize, b: &mut SysBuilder) -> f32 {
    let (glyph, scale) = clef_glyph(clef, change);
    // The SMuFL origin of a clef sits on the line it marks.
    let y = y_of_pos(2 * (clef.line - 1));
    b.glyph(
        glyph,
        x - glyph.bounds().x * scale,
        y,
        scale,
        ItemTag::owned(TagKind::Clef, measure, usize::MAX),
    );
    clef_width(clef, change)
}

/// Folds a position into the staff's range so that accidentals avoid ledger lines.
fn wrap_pos(mut p: i32) -> i32 {
    while p > 9 {
        p -= 7;
    }
    while p < 0 {
        p += 7;
    }
    p
}

/// Position of the first sharp (F) or flat (B) of a key signature under a clef.
fn key_start(clef: &Clef, sharps: bool) -> i32 {
    let (treble, bass, tenor) = if sharps { (8, 6, 2) } else { (4, 2, 5) };
    let (base, shift) = match clef.sign {
        ClefSign::G => (treble, 2 * (clef.line - 1) - 2),
        ClefSign::F => (bass, 2 * (clef.line - 1) - 6),
        // The tenor clef is the one C clef whose sharps start low, to stay inside the staff.
        ClefSign::C if clef.line == 4 => return tenor,
        ClefSign::C => (treble, 2 * clef.line),
    };
    wrap_pos(base + shift)
}

/// Staff positions of the accidentals of a key with `fifths` under `clef`, in drawing order.
pub fn key_positions(fifths: i32, clef: &Clef) -> Vec<i32> {
    const SHARP_STEPS: [i32; 6] = [-3, 4, -3, -3, 4, -3];
    const FLAT_STEPS: [i32; 6] = [3, -4, 3, -4, 3, -4];
    let sharps = fifths > 0;
    let steps = if sharps { SHARP_STEPS } else { FLAT_STEPS };
    let mut pos = key_start(clef, sharps);
    let mut out = Vec::new();
    for i in 0..fifths.unsigned_abs().min(7) as usize {
        if i > 0 {
            pos = wrap_pos(pos + steps[i - 1]);
        }
        out.push(pos);
    }
    out
}

/// Index range of the old key's accidentals that a change to `fifths` cancels with naturals.
fn cancelled(fifths: i32, previous: Option<i32>) -> std::ops::Range<usize> {
    let Some(old) = previous.filter(|p| *p != 0) else {
        return 0..0;
    };
    let old_n = old.unsigned_abs().min(7) as usize;
    let new_n = fifths.unsigned_abs().min(7) as usize;
    let from = if fifths.signum() == old.signum() {
        new_n
    } else {
        0
    };
    from.min(old_n)..old_n
}

/// Width of a glyph's ink in staff spaces.
fn glyph_width(g: Glyph) -> f32 {
    g.bounds().width
}

/// Width of a key signature, including cancelling naturals when `previous` is given.
pub fn key_width(fifths: i32, previous: Option<i32>) -> f32 {
    let naturals = cancelled(fifths, previous).len();
    let n = fifths.unsigned_abs().min(7) as usize;
    if naturals + n == 0 {
        return 0.0;
    }
    let accidental = if fifths > 0 {
        Glyph::AccidentalSharp
    } else {
        Glyph::AccidentalFlat
    };
    naturals as f32 * glyph_width(Glyph::AccidentalNatural)
        + n as f32 * glyph_width(accidental)
        + (naturals + n - 1) as f32 * KEY_SPACING
        + TRAILING_GAP
}

/// Draws a key signature; when `previous` is the key in force before and the change removes
/// accidentals, naturals for the removed ones come first. Returns the width as [`key_width`].
pub fn key_items(
    fifths: i32,
    previous: Option<i32>,
    clef: &Clef,
    x: f32,
    measure: usize,
    b: &mut SysBuilder,
) -> f32 {
    let tag = ItemTag::owned(TagKind::KeySig, measure, usize::MAX);
    let mut cx = x;
    let mut place = |glyph: Glyph, pos: i32, b: &mut SysBuilder| {
        b.glyph(glyph, cx - glyph.bounds().x, y_of_pos(pos), 1.0, tag);
        cx += glyph_width(glyph) + KEY_SPACING;
    };
    if let Some(old) = previous {
        let positions = key_positions(old, clef);
        for i in cancelled(fifths, previous) {
            place(Glyph::AccidentalNatural, positions[i], b);
        }
    }
    let accidental = if fifths > 0 {
        Glyph::AccidentalSharp
    } else {
        Glyph::AccidentalFlat
    };
    for pos in key_positions(fifths, clef) {
        place(accidental, pos, b);
    }
    key_width(fifths, previous)
}

/// The time-signature glyph of a decimal digit.
fn digit_glyph(d: u32) -> Glyph {
    [
        Glyph::TimeSig0,
        Glyph::TimeSig1,
        Glyph::TimeSig2,
        Glyph::TimeSig3,
        Glyph::TimeSig4,
        Glyph::TimeSig5,
        Glyph::TimeSig6,
        Glyph::TimeSig7,
        Glyph::TimeSig8,
        Glyph::TimeSig9,
    ][(d % 10) as usize]
}

/// Advance of a time-signature digit: its ink plus the left bearing on both sides.
fn digit_advance(g: Glyph) -> f32 {
    let b = g.bounds();
    b.width + 2.0 * b.x
}

/// The time-signature glyphs of a number, most significant digit first.
fn digits(n: u32) -> Vec<Glyph> {
    n.to_string()
        .bytes()
        .map(|c| digit_glyph(u32::from(c - b'0')))
        .collect()
}

/// Width of a number written with time-signature digits.
fn number_width(n: u32) -> f32 {
    digits(n).into_iter().map(digit_advance).sum()
}

/// Width of a time signature.
pub fn time_width(time: &TimeSignature) -> f32 {
    number_width(time.beats).max(number_width(time.beat_type)) + TRAILING_GAP
}

/// Draws a time signature as numerals; returns its width.
pub fn time_items(time: &TimeSignature, x: f32, measure: usize, b: &mut SysBuilder) -> f32 {
    let widest = number_width(time.beats).max(number_width(time.beat_type));
    let tag = ItemTag::owned(TagKind::TimeSig, measure, usize::MAX);
    // The digits are centred vertically on their origin: numerator on line 4, denominator on
    // line 2 of the staff (y = 1 and 3).
    // Nudged apart: the tallest digit is a little over two staff spaces high.
    for (n, y) in [(time.beats, 0.95), (time.beat_type, 3.05)] {
        let mut cx = x + (widest - number_width(n)) / 2.0;
        for g in digits(n) {
            b.glyph(g, cx, y, 1.0, tag);
            cx += digit_advance(g);
        }
    }
    time_width(time)
}

/// Ledger lines for a head at staff position `pos` whose glyph spans `[x, x + w]` (staff
/// spaces) at `scale`: one per line position outside the staff between the staff and `pos`
/// (position -2, -4, ... and 10, 12, ...), each extending the engraving default beyond the head
/// on both sides.
pub fn ledger_lines(
    pos: i32,
    x: f32,
    w: f32,
    scale: f32,
    measure: usize,
    element: usize,
    b: &mut SysBuilder,
) {
    let below = (pos..=-2).rev().filter(|p| p % 2 == 0);
    let above = (10..=pos).filter(|p| p % 2 == 0);
    let ext = LEDGER_LINE_EXTENSION * scale;
    for p in below.chain(above) {
        let y = y_of_pos(p);
        b.line(
            Point { x: x - ext, y },
            Point { x: x + w + ext, y },
            LEDGER_LINE_THICKNESS,
            ItemTag::owned(TagKind::Ledger, measure, element),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Item;

    const TREBLE: Clef = Clef {
        sign: ClefSign::G,
        line: 2,
        octave_change: 0,
    };
    const BASS: Clef = Clef {
        sign: ClefSign::F,
        line: 4,
        octave_change: 0,
    };
    const TENOR: Clef = Clef {
        sign: ClefSign::C,
        line: 4,
        octave_change: 0,
    };
    const ALTO: Clef = Clef {
        sign: ClefSign::C,
        line: 3,
        octave_change: 0,
    };
    const TREBLE_8VB: Clef = Clef {
        sign: ClefSign::G,
        line: 2,
        octave_change: -1,
    };

    /// A natural written pitch.
    fn p(step: Step, octave: i32) -> WrittenPitch {
        WrittenPitch {
            step,
            alter: 0,
            octave,
        }
    }

    /// The (glyph, x, y) of every item, which must all be glyphs.
    fn glyph_ys(b: &SysBuilder) -> Vec<(Glyph, f32, f32)> {
        b.items
            .iter()
            .map(|i| match i {
                Item::Glyph { glyph, origin, .. } => (*glyph, origin.x, origin.y),
                _ => panic!("glyph expected"),
            })
            .collect()
    }

    #[test]
    fn positions_per_clef() {
        // Treble: E4 bottom line, G4 second line, F5 top line, middle C on the first ledger line.
        assert_eq!(staff_position(&TREBLE, &p(Step::E, 4)), 0);
        assert_eq!(staff_position(&TREBLE, &p(Step::G, 4)), 2);
        assert_eq!(staff_position(&TREBLE, &p(Step::F, 5)), 8);
        assert_eq!(staff_position(&TREBLE, &p(Step::C, 4)), -2);
        // Bass: G2 bottom line, F3 fourth line, middle C one ledger line above.
        assert_eq!(staff_position(&BASS, &p(Step::G, 2)), 0);
        assert_eq!(staff_position(&BASS, &p(Step::F, 3)), 6);
        assert_eq!(staff_position(&BASS, &p(Step::C, 4)), 10);
        // Tenor: C4 on the fourth line; alto: C4 on the middle line.
        assert_eq!(staff_position(&TENOR, &p(Step::C, 4)), 6);
        assert_eq!(staff_position(&ALTO, &p(Step::C, 4)), 4);
        // Treble 8vb: G3 on the second line, middle C well above the staff.
        assert_eq!(staff_position(&TREBLE_8VB, &p(Step::G, 3)), 2);
        assert_eq!(staff_position(&TREBLE_8VB, &p(Step::C, 4)), 5);
    }

    #[test]
    fn y_of_position() {
        assert_eq!(y_of_pos(0), 4.0);
        assert_eq!(y_of_pos(2), 3.0);
        assert_eq!(y_of_pos(8), 0.0);
        assert_eq!(y_of_pos(-2), 5.0);
        assert_eq!(y_of_pos(5), 1.5);
    }

    #[test]
    fn five_staff_lines() {
        let mut b = SysBuilder::default();
        staff_lines(1.0, 9.0, &mut b);
        assert_eq!(b.items.len(), 5);
        for (k, item) in b.items.iter().enumerate() {
            let Item::Line { from, to, .. } = item else {
                panic!()
            };
            assert_eq!((from.x, to.x, from.y, to.y), (1.0, 9.0, k as f32, k as f32));
        }
        assert!(b.tags.iter().all(|t| t.kind == TagKind::StaffLine));
    }

    #[test]
    fn clefs_sit_on_their_line() {
        for (clef, y, glyph) in [
            (TREBLE, 3.0, Glyph::GClef),
            (BASS, 1.0, Glyph::FClef),
            (TENOR, 1.0, Glyph::CClef),
            (ALTO, 2.0, Glyph::CClef),
            (TREBLE_8VB, 3.0, Glyph::GClef8vb),
        ] {
            let mut b = SysBuilder::default();
            let w = clef_items(&clef, 2.0, false, 0, &mut b);
            assert_eq!(w, clef_width(&clef, false));
            let g = glyph_ys(&b);
            assert_eq!(g.len(), 1);
            assert_eq!((g[0].0, g[0].2), (glyph, y));
            assert!((w - (glyph.bounds().width + 1.0)).abs() < 1e-5);
        }
    }

    #[test]
    fn clef_change_is_smaller() {
        let mut b = SysBuilder::default();
        clef_items(&BASS, 0.0, true, 3, &mut b);
        clef_items(&TREBLE_8VB, 0.0, true, 3, &mut b);
        let g = glyph_ys(&b);
        assert_eq!(g[0].0, Glyph::FClefChange);
        assert_eq!(g[1].0, Glyph::GClef8vb);
        let Item::Glyph { staff_space, .. } = &b.items[1] else {
            panic!()
        };
        assert_eq!(*staff_space, 0.75);
        assert!(clef_width(&BASS, true) < clef_width(&BASS, false));
        assert!(clef_width(&TREBLE_8VB, true) < clef_width(&TREBLE_8VB, false));
        assert!(
            b.tags
                .iter()
                .all(|t| t.kind == TagKind::Clef && t.measure == 3)
        );
    }

    #[test]
    fn key_positions_by_hand() {
        // Treble sharps F5 C5 G5 D5 A4 E5 B4; flats B4 E5 A4 D5 G4 C5 F4.
        assert_eq!(key_positions(7, &TREBLE), [8, 5, 9, 6, 3, 7, 4]);
        assert_eq!(key_positions(-7, &TREBLE), [4, 7, 3, 6, 2, 5, 1]);
        assert_eq!(key_positions(3, &TREBLE_8VB), [8, 5, 9]);
        // Bass sharps F3 C3 G3 D3 A2 E3 B2; flats B2 E3 A2 D3 G2 C3 F3.
        assert_eq!(key_positions(7, &BASS), [6, 3, 7, 4, 1, 5, 2]);
        assert_eq!(key_positions(-7, &BASS), [2, 5, 1, 4, 0, 3, 6]);
        // Tenor: the zig-zag folded into the staff.
        assert_eq!(key_positions(7, &TENOR), [2, 6, 3, 0, 4, 8, 5]);
        assert_eq!(key_positions(-7, &TENOR), [5, 8, 4, 7, 3, 6, 2]);
        // Alto is the treble pattern one step lower.
        assert_eq!(key_positions(2, &ALTO), [7, 4]);
        assert_eq!(key_positions(-2, &ALTO), [3, 6]);
        assert!(key_positions(0, &TREBLE).is_empty());
    }

    #[test]
    fn key_signature_items_and_width() {
        let sharp = Glyph::AccidentalSharp.bounds().width;
        let mut b = SysBuilder::default();
        let w = key_items(2, None, &TREBLE, 1.0, 0, &mut b);
        assert!((w - (2.0 * sharp + 0.1 + 1.0)).abs() < 1e-5);
        assert_eq!(w, key_width(2, None));
        let g = glyph_ys(&b);
        assert_eq!(g.len(), 2);
        assert_eq!((g[0].0, g[0].1, g[0].2), (Glyph::AccidentalSharp, 1.0, 0.0));
        assert_eq!((g[1].1, g[1].2), (1.0 + sharp + 0.1, 1.5));
        assert_eq!(key_width(0, None), 0.0);
        assert_eq!(key_width(0, Some(0)), 0.0);
        let mut empty = SysBuilder::default();
        assert_eq!(key_items(0, None, &TREBLE, 0.0, 0, &mut empty), 0.0);
        assert!(empty.items.is_empty());
    }

    #[test]
    fn cancelling_naturals() {
        let nat = Glyph::AccidentalNatural.bounds().width;
        let flat = Glyph::AccidentalFlat.bounds().width;
        let sharp = Glyph::AccidentalSharp.bounds().width;
        // Two flats to none: both cancelled, at the old positions B4 and E5.
        let mut b = SysBuilder::default();
        let w = key_items(0, Some(-2), &TREBLE, 0.0, 0, &mut b);
        let g = glyph_ys(&b);
        assert_eq!(
            g.iter().map(|x| x.0).collect::<Vec<_>>(),
            [Glyph::AccidentalNatural; 2]
        );
        assert_eq!((g[0].2, g[1].2), (y_of_pos(4), y_of_pos(7)));
        assert!((w - (2.0 * nat + 0.1 + 1.0)).abs() < 1e-5 && w == key_width(0, Some(-2)));
        // Three sharps to one: the second and third are cancelled, then one new sharp.
        let mut b = SysBuilder::default();
        let w = key_items(1, Some(3), &TREBLE, 0.0, 0, &mut b);
        let g = glyph_ys(&b);
        assert_eq!(
            g.iter().map(|x| x.0).collect::<Vec<_>>(),
            [
                Glyph::AccidentalNatural,
                Glyph::AccidentalNatural,
                Glyph::AccidentalSharp
            ]
        );
        assert_eq!(
            (g[0].2, g[1].2, g[2].2),
            (y_of_pos(5), y_of_pos(9), y_of_pos(8))
        );
        assert!((w - (2.0 * nat + sharp + 0.2 + 1.0)).abs() < 1e-5 && w == key_width(1, Some(3)));
        // Sign change: all old cancelled before the new key.
        assert!((key_width(-1, Some(2)) - (2.0 * nat + flat + 0.2 + 1.0)).abs() < 1e-5);
        // More accidentals of the same sign, or no previous key: nothing cancelled.
        assert_eq!(key_width(3, Some(1)), key_width(3, None));
        assert_eq!(key_width(2, Some(0)), key_width(2, None));
    }

    #[test]
    fn time_signature_numerals() {
        let mut b = SysBuilder::default();
        let w = time_items(
            &TimeSignature {
                beats: 3,
                beat_type: 4,
            },
            2.0,
            1,
            &mut b,
        );
        let adv3 = Glyph::TimeSig3.bounds().width + 0.16;
        let adv4 = Glyph::TimeSig4.bounds().width + 0.16;
        assert!((w - (adv3.max(adv4) + 1.0)).abs() < 1e-5);
        let g = glyph_ys(&b);
        assert_eq!((g[0].0, g[0].2), (Glyph::TimeSig3, 0.95));
        assert_eq!((g[1].0, g[1].2), (Glyph::TimeSig4, 3.05));
        // The narrower numeral is centred on the wider one.
        assert!((g[0].1 - (2.0 + (adv4 - adv3) / 2.0)).abs() < 1e-5);
        assert_eq!(g[1].1, 2.0);
    }

    #[test]
    fn multi_digit_numerals_side_by_side() {
        let ts = TimeSignature {
            beats: 12,
            beat_type: 8,
        };
        let mut b = SysBuilder::default();
        let w = time_items(&ts, 0.0, 0, &mut b);
        assert_eq!(w, time_width(&ts));
        let g = glyph_ys(&b);
        assert_eq!(g.len(), 3);
        assert_eq!(
            (g[0].0, g[1].0, g[2].0),
            (Glyph::TimeSig1, Glyph::TimeSig2, Glyph::TimeSig8)
        );
        assert_eq!(g[0].1, 0.0);
        assert!((g[1].1 - (Glyph::TimeSig1.bounds().width + 0.16)).abs() < 1e-5);
        let two = number_width(12);
        assert!((g[2].1 - (two - number_width(8)) / 2.0).abs() < 1e-5);
        assert!((w - (two + 1.0)).abs() < 1e-5);
    }

    /// The y of every ledger line drawn for a head at `pos`, after checking tags and extent.
    fn ledger_ys(pos: i32) -> Vec<f32> {
        let mut b = SysBuilder::default();
        ledger_lines(pos, 5.0, 1.18, 1.0, 2, 7, &mut b);
        assert!(
            b.tags
                .iter()
                .all(|t| *t == ItemTag::owned(TagKind::Ledger, 2, 7))
        );
        b.items
            .iter()
            .map(|i| match i {
                Item::Line {
                    from,
                    to,
                    thickness,
                    ..
                } => {
                    assert_eq!(from.y, to.y);
                    assert!((from.x - 4.6).abs() < 1e-5 && (to.x - 6.58).abs() < 1e-5);
                    assert_eq!(*thickness, LEDGER_LINE_THICKNESS);
                    from.y
                }
                _ => panic!(),
            })
            .collect()
    }

    #[test]
    fn ledger_line_counts() {
        // Inside the staff and in the first space below or above: none.
        for pos in [0, 4, 8, -1, 9] {
            assert!(ledger_ys(pos).is_empty(), "{pos}");
        }
        assert_eq!(ledger_ys(-2), [5.0]); // middle C in treble sits on a ledger line
        assert_eq!(ledger_ys(-3), [5.0]);
        assert_eq!(ledger_ys(-6), [5.0, 6.0, 7.0]);
        assert_eq!(ledger_ys(10), [-1.0]);
        assert_eq!(ledger_ys(11), [-1.0]);
        assert_eq!(ledger_ys(13), [-1.0, -2.0]);
    }

    #[test]
    fn grace_ledger_lines_extend_less() {
        let mut b = SysBuilder::default();
        ledger_lines(-2, 0.0, 0.708, 0.6, 0, 0, &mut b);
        let Item::Line { from, to, .. } = &b.items[0] else {
            panic!()
        };
        assert!((from.x + 0.24).abs() < 1e-5 && (to.x - 0.948).abs() < 1e-5);
    }
}

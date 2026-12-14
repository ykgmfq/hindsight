//! Clef, key and time in force, and accidental memory.

use crate::Glyph;
use hindsight_core::{Accidental, Attributes, Clef, ClefSign, NoteHead, Step, TimeSignature};
use std::collections::BTreeMap;

/// The state a measure walk carries.
#[derive(Clone, Debug, PartialEq)]
pub struct Context {
    /// Clef in force.
    pub clef: Clef,
    /// Key signature in force, as a number of fifths.
    pub key: i32,
    /// Time signature in force, if any has been given.
    pub time: Option<TimeSignature>,
    /// Per-measure memory: (step, octave) -> alteration of the last accidental on it.
    memory: BTreeMap<(u8, i32), i32>,
}

impl Default for Context {
    fn default() -> Self {
        Context::new()
    }
}

/// Letters in the order sharps are added to a key signature (as step indices, C = 0).
const SHARP_ORDER: [u8; 7] = [3, 0, 4, 1, 5, 2, 6];
/// Letters in the order flats are added.
const FLAT_ORDER: [u8; 7] = [6, 2, 5, 1, 4, 0, 3];

/// The index of a step, C = 0.
fn step_index(step: Step) -> u8 {
    match step {
        Step::C => 0,
        Step::D => 1,
        Step::E => 2,
        Step::F => 3,
        Step::G => 4,
        Step::A => 5,
        Step::B => 6,
    }
}

/// The glyph for an alteration; `None` outside -2..=2.
fn glyph_for_alter(alter: i32) -> Option<Glyph> {
    match alter {
        0 => Some(Glyph::AccidentalNatural),
        1 => Some(Glyph::AccidentalSharp),
        2 => Some(Glyph::AccidentalDoubleSharp),
        -1 => Some(Glyph::AccidentalFlat),
        -2 => Some(Glyph::AccidentalDoubleFlat),
        _ => None,
    }
}

impl Context {
    /// Bass clef, no key signature, no time signature, empty memory.
    pub fn new() -> Context {
        Context {
            clef: Clef {
                sign: ClefSign::F,
                line: 4,
                octave_change: 0,
            },
            key: 0,
            time: None,
            memory: BTreeMap::new(),
        }
    }

    /// Apply changed attributes (a `None` field leaves that part as it is).
    pub fn apply(&mut self, attributes: &Attributes) {
        if let Some(clef) = attributes.clef {
            self.clef = clef;
        }
        if let Some(key) = &attributes.key {
            self.key = key.fifths;
        }
        if let Some(time) = attributes.time {
            self.time = Some(time);
        }
    }

    /// Forget the accidentals of the previous measure.
    pub fn start_measure(&mut self) {
        self.memory.clear();
    }

    /// The alteration a head on `step`/`octave` has without an accidental: the last accidental
    /// on that step and octave in this measure, else the key signature's.
    pub fn expected_alter(&self, step: Step, octave: i32) -> i32 {
        let index = step_index(step);
        if let Some(&alter) = self.memory.get(&(index, octave)) {
            return alter;
        }
        // Clamped: a key beyond seven accidentals adds no further letters.
        let count = self.key.unsigned_abs().min(7) as usize;
        let (order, alter) = if self.key > 0 {
            (&SHARP_ORDER, 1)
        } else {
            (&FLAT_ORDER, -1)
        };
        if order[..count].contains(&index) {
            alter
        } else {
            0
        }
    }

    /// The accidental glyph to draw for `head`, updating the memory.
    /// - A printed accidental is drawn as written (`Other` as the glyph matching `alter`).
    /// - Without one, a head whose `alter` differs from `expected_alter` gets the matching
    ///   accidental (alter 0 natural, 1 sharp, 2 double sharp, -1 flat, -2 double flat; other
    ///   values none).
    /// - A tied continuation (`head.continuation`) never gets a derived accidental.
    pub fn accidental_for(&mut self, head: &NoteHead) -> Option<Glyph> {
        let (step, octave, alter) = (head.written.step, head.written.octave, head.written.alter);
        let key = (step_index(step), octave);
        if let Some(printed) = head.accidental {
            self.memory.insert(key, alter);
            return match printed {
                Accidental::Natural => Some(Glyph::AccidentalNatural),
                Accidental::Sharp => Some(Glyph::AccidentalSharp),
                Accidental::Flat => Some(Glyph::AccidentalFlat),
                Accidental::DoubleSharp => Some(Glyph::AccidentalDoubleSharp),
                Accidental::FlatFlat => Some(Glyph::AccidentalDoubleFlat),
                Accidental::NaturalSharp => Some(Glyph::AccidentalNaturalSharp),
                Accidental::NaturalFlat => Some(Glyph::AccidentalNaturalFlat),
                Accidental::Other => glyph_for_alter(alter),
            };
        }
        if head.continuation {
            return None;
        }
        let expected = self.expected_alter(step, octave);
        if alter == expected {
            return None;
        }
        self.memory.insert(key, alter);
        glyph_for_alter(alter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hindsight_core::{KeySignature, WrittenPitch};

    /// A head without a printed accidental that is not a tied continuation.
    fn head(step: Step, alter: i32, octave: i32) -> NoteHead {
        NoteHead {
            written: WrittenPitch {
                step,
                alter,
                octave,
            },
            accidental: None,
            tie_start: false,
            tie_stop: false,
            note_id: String::new(),
            continuation: false,
            string: None,
            fingering: None,
        }
    }

    /// `h` with a printed accidental.
    fn printed(mut h: NoteHead, accidental: Accidental) -> NoteHead {
        h.accidental = Some(accidental);
        h
    }

    /// A fresh context with the given key signature.
    fn keyed(fifths: i32) -> Context {
        let mut c = Context::new();
        c.apply(&Attributes {
            key: Some(KeySignature { fifths, mode: None }),
            ..Attributes::default()
        });
        c
    }

    #[test]
    fn defaults_to_bass_clef() {
        let c = Context::new();
        assert_eq!(c.clef.sign, ClefSign::F);
        assert_eq!(c.clef.line, 4);
        assert_eq!(c.key, 0);
        assert_eq!(c.time, None);
    }

    #[test]
    fn key_signature_expectations() {
        let g = keyed(1);
        assert_eq!(g.expected_alter(Step::F, 2), 1);
        assert_eq!(g.expected_alter(Step::C, 3), 0);
        let d_flat = keyed(-5);
        for (step, alter) in [
            (Step::B, -1),
            (Step::E, -1),
            (Step::A, -1),
            (Step::D, -1),
            (Step::G, -1),
            (Step::C, 0),
            (Step::F, 0),
        ] {
            assert_eq!(d_flat.expected_alter(step, 3), alter, "{step:?}");
        }
        assert_eq!(keyed(9).expected_alter(Step::B, 3), 1);
        assert_eq!(keyed(-9).expected_alter(Step::F, 3), -1);
    }

    #[test]
    fn key_signature_accidentals() {
        let mut g = keyed(1);
        assert_eq!(g.accidental_for(&head(Step::F, 1, 2)), None);
        assert_eq!(
            g.accidental_for(&head(Step::F, 0, 3)),
            Some(Glyph::AccidentalNatural)
        );
        let mut c = Context::new();
        assert_eq!(
            c.accidental_for(&head(Step::C, 1, 3)),
            Some(Glyph::AccidentalSharp)
        );
    }

    #[test]
    fn memory_within_a_measure() {
        let mut c = Context::new();
        assert_eq!(
            c.accidental_for(&head(Step::F, 1, 2)),
            Some(Glyph::AccidentalSharp)
        );
        assert_eq!(c.accidental_for(&head(Step::F, 1, 2)), None);
        assert_eq!(c.expected_alter(Step::F, 2), 1);
        // Another octave is unaffected.
        assert_eq!(c.expected_alter(Step::F, 3), 0);
        assert_eq!(c.accidental_for(&head(Step::F, 0, 3)), None);
        assert_eq!(
            c.accidental_for(&head(Step::F, 0, 2)),
            Some(Glyph::AccidentalNatural)
        );
        assert_eq!(c.accidental_for(&head(Step::F, 0, 2)), None);
    }

    #[test]
    fn start_measure_resets_memory() {
        let mut c = Context::new();
        c.accidental_for(&head(Step::F, 1, 2));
        c.start_measure();
        assert_eq!(c.expected_alter(Step::F, 2), 0);
        assert_eq!(
            c.accidental_for(&head(Step::F, 1, 2)),
            Some(Glyph::AccidentalSharp)
        );
    }

    #[test]
    fn tied_continuation_is_never_derived() {
        let mut c = Context::new();
        c.accidental_for(&head(Step::F, 1, 2));
        c.start_measure();
        let mut tied = head(Step::F, 1, 2);
        tied.continuation = true;
        assert_eq!(c.accidental_for(&tied), None);
        // No memory change either.
        assert_eq!(c.expected_alter(Step::F, 2), 0);
    }

    #[test]
    fn printed_accidentals_are_always_drawn() {
        let mut g = keyed(1);
        assert_eq!(
            g.accidental_for(&printed(head(Step::F, 1, 2), Accidental::Sharp)),
            Some(Glyph::AccidentalSharp)
        );
        assert_eq!(
            g.accidental_for(&printed(head(Step::F, 1, 2), Accidental::Sharp)),
            Some(Glyph::AccidentalSharp)
        );
        let mut c = Context::new();
        assert_eq!(
            c.accidental_for(&printed(head(Step::C, 0, 3), Accidental::Natural)),
            Some(Glyph::AccidentalNatural)
        );
        let cases = [
            (Accidental::Flat, Glyph::AccidentalFlat),
            (Accidental::DoubleSharp, Glyph::AccidentalDoubleSharp),
            (Accidental::FlatFlat, Glyph::AccidentalDoubleFlat),
            (Accidental::NaturalSharp, Glyph::AccidentalNaturalSharp),
            (Accidental::NaturalFlat, Glyph::AccidentalNaturalFlat),
        ];
        for (acc, glyph) in cases {
            assert_eq!(
                c.accidental_for(&printed(head(Step::D, 0, 3), acc)),
                Some(glyph)
            );
        }
    }

    #[test]
    fn printed_accidental_updates_memory() {
        let mut c = Context::new();
        c.accidental_for(&printed(head(Step::F, 1, 2), Accidental::NaturalSharp));
        assert_eq!(c.expected_alter(Step::F, 2), 1);
        assert_eq!(c.accidental_for(&head(Step::F, 1, 2)), None);
    }

    #[test]
    fn other_follows_alter() {
        let mut c = Context::new();
        assert_eq!(
            c.accidental_for(&printed(head(Step::E, 1, 3), Accidental::Other)),
            Some(Glyph::AccidentalSharp)
        );
        assert_eq!(
            c.accidental_for(&printed(head(Step::E, 0, 3), Accidental::Other)),
            Some(Glyph::AccidentalNatural)
        );
        assert_eq!(
            c.accidental_for(&printed(head(Step::E, 3, 3), Accidental::Other)),
            None
        );
    }

    #[test]
    fn apply_keeps_unchanged_parts() {
        let mut c = Context::new();
        let treble = Clef {
            sign: ClefSign::G,
            line: 2,
            octave_change: -1,
        };
        let time = TimeSignature {
            beats: 3,
            beat_type: 4,
        };
        c.apply(&Attributes {
            clef: Some(treble),
            key: Some(KeySignature {
                fifths: -2,
                mode: None,
            }),
            time: Some(time),
        });
        c.apply(&Attributes {
            key: Some(KeySignature {
                fifths: 3,
                mode: None,
            }),
            ..Attributes::default()
        });
        assert_eq!(c.clef, treble);
        assert_eq!(c.key, 3);
        assert_eq!(c.time, Some(time));
        c.apply(&Attributes::default());
        assert_eq!((c.clef, c.key, c.time), (treble, 3, Some(time)));
    }

    #[test]
    fn double_sharp_and_double_flat() {
        let mut c = Context::new();
        assert_eq!(
            c.accidental_for(&head(Step::G, 2, 2)),
            Some(Glyph::AccidentalDoubleSharp)
        );
        assert_eq!(c.accidental_for(&head(Step::G, 2, 2)), None);
        assert_eq!(
            c.accidental_for(&head(Step::A, -2, 2)),
            Some(Glyph::AccidentalDoubleFlat)
        );
        // An alteration with no glyph is recorded but not drawn.
        assert_eq!(c.accidental_for(&head(Step::B, 3, 2)), None);
        assert_eq!(c.expected_alter(Step::B, 2), 3);
    }
}

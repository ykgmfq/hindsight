//! Clef, key and time in force, and accidental memory (research R8, FR-006).

use crate::Glyph;
use hindsight_core::{Attributes, Clef, NoteHead, Step, TimeSignature};
use std::collections::BTreeMap;

/// The state a measure walk carries.
#[derive(Clone, Debug, PartialEq)]
pub struct Context {
    /// Clef in force (default: bass clef, F on line 4).
    pub clef: Clef,
    /// Key signature in force as fifths (default 0).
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

impl Context {
    /// Bass clef, no key signature, no time signature, empty memory.
    pub fn new() -> Context {
        todo!("context")
    }

    /// Apply changed attributes (a `None` field leaves that part as it is).
    pub fn apply(&mut self, attributes: &Attributes) {
        let _ = attributes;
        todo!("context")
    }

    /// Forget the accidentals of the previous measure.
    pub fn start_measure(&mut self) {
        todo!("context")
    }

    /// The alteration a head on `step`/`octave` has without an accidental: the last accidental
    /// on that step and octave in this measure, else the key signature's.
    pub fn expected_alter(&self, step: Step, octave: i32) -> i32 {
        let _ = (step, octave);
        todo!("context")
    }

    /// The accidental glyph to draw for `head`, updating the memory.
    /// - A printed accidental is drawn as written (`Other` as the glyph matching `alter`).
    /// - Without one, a head whose `alter` differs from `expected_alter` gets the matching
    ///   accidental (alter 0 natural, 1 sharp, 2 double sharp, -1 flat, -2 double flat; other
    ///   values none).
    /// - A tied continuation (`head.continuation`) never gets a derived accidental.
    pub fn accidental_for(&mut self, head: &NoteHead) -> Option<Glyph> {
        let _ = head;
        todo!("context")
    }
}

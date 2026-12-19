//! What each figure of a note's details shows: a symbol, a note symbol and a short text, and the
//! plain words that are its tooltip and its announced text. Widget-free; `ui::symbol_icon` draws
//! what it is given. The rules and the wording are those of the detail-symbols contract.

use hindsight_core::MatchStatus;
use hindsight_notation::Role;

use crate::i18n::{ntr, tr};
use crate::present::format;
use crate::present::onset::{self, Direction};

/// A shape that stands for a status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    /// A check mark.
    Correct,
    /// A solid ring.
    WrongPitch,
    /// A dashed ring.
    Missed,
}

impl Symbol {
    /// The palette role the symbol is drawn in, the same as its mark on the notation.
    pub fn role(self) -> Role {
        match self {
            Symbol::Correct => Role::Ink,
            Symbol::WrongPitch | Symbol::Missed => Role::Attention,
        }
    }
}

/// The half-width of the cents scale: a value this far from the target sits on an end.
pub const CENTS_SPAN: f64 = 50.0;
/// The distance between two ticks of the cents scale.
pub const CENTS_TICK: f64 = 10.0;
/// The half-width of the onset scale, in whole notes: the largest grid fraction.
pub const ONSET_SPAN: f64 = onset::OVER;

/// What a scale measures; it fixes the span and the ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleKind {
    /// Pitch deviation, flat to the left and sharp to the right.
    Cents,
    /// Onset deviation, early to the left and late to the right.
    Onset,
}

/// A value on a scale with the target in the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub kind: ScaleKind,
    /// From -1 (left end) to +1 (right end); 0 is the target.
    pub position: f64,
    /// The true value lies past an end; `position` is then exactly -1 or +1.
    pub beyond: bool,
}

impl Scale {
    /// The tick positions of `kind`, from the left end to the right end, without the target.
    pub fn ticks(kind: ScaleKind) -> Vec<f64> {
        let right: Vec<f64> = match kind {
            ScaleKind::Cents => {
                let count = (CENTS_SPAN / CENTS_TICK).round() as usize;
                (1..=count)
                    .map(|k| k as f64 * CENTS_TICK / CENTS_SPAN)
                    .collect()
            }
            ScaleKind::Onset => onset::GRID.iter().map(|f| f / ONSET_SPAN).collect(),
        };
        right
            .iter()
            .rev()
            .map(|p| -p)
            .chain(right.iter().copied())
            .collect()
    }

    /// The palette role of the value marker: the direction's, and `Ink` on the target.
    pub fn role(&self) -> Role {
        match (self.kind, self.position) {
            (_, 0.0) => Role::Ink,
            (ScaleKind::Cents, p) if p > 0.0 => Role::Sharp,
            (ScaleKind::Cents, _) => Role::Flat,
            (ScaleKind::Onset, p) if p > 0.0 => Role::Late,
            (ScaleKind::Onset, _) => Role::Early,
        }
    }
}

/// The note values of the onset grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteValue {
    Quarter,
    Eighth,
    Sixteenth,
    ThirtySecond,
}

/// One figure of the details, ready to draw and to say.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// The scale with the value's marker, for the cents and the onset.
    pub scale: Option<Scale>,
    pub symbol: Option<Symbol>,
    pub note: Option<NoteValue>,
    /// A ">" between the symbol and the note symbol: the deviation is more than the note value.
    pub over: bool,
    /// The text beside the symbols; may be empty.
    pub text: String,
    /// The tooltip, the accessible description and the announced text; empty with no figure.
    pub words: String,
}

impl Cell {
    /// The cell of a figure the engine did not give.
    fn missing() -> Cell {
        Cell {
            scale: None,
            symbol: None,
            note: None,
            over: false,
            text: "\u{2013}".to_string(),
            words: String::new(),
        }
    }

    /// What is read aloud: the words, or the dash where there is no figure.
    pub fn spoken(&self) -> &str {
        if self.words.is_empty() {
            &self.text
        } else {
            &self.words
        }
    }
}

/// The pitch deviation in cents, to whole cents. The marker follows the rounded value.
pub fn cents_cell(cents: Option<f64>) -> Cell {
    let Some(v) = cents.filter(|v| v.is_finite()) else {
        return Cell::missing();
    };
    let r = format::cents_step(v);
    let n = r.unsigned_abs() as u32;
    let words = match r {
        0 => ntr("{value} cent", "{value} cents", n),
        r if r > 0 => ntr("{value} cent sharp", "{value} cents sharp", n),
        _ => ntr("{value} cent flat", "{value} cents flat", n),
    };
    let r = r as f64;
    Cell {
        scale: Some(Scale {
            kind: ScaleKind::Cents,
            position: (r / CENTS_SPAN).clamp(-1.0, 1.0),
            beyond: r.abs() > CENTS_SPAN,
        }),
        symbol: None,
        note: None,
        over: false,
        text: format::cents(v),
        words: words.replace("{value}", &n.to_string()),
    }
}

/// The onset deviation in the engine's quarter-note beats.
pub fn onset_cell(beats: Option<f64>) -> Cell {
    let Some(beats) = beats.filter(|v| v.is_finite()) else {
        return Cell::missing();
    };
    let figure = onset::note_fraction(beats);
    let sign = match figure.direction {
        Direction::Early => -1.0,
        Direction::Late => 1.0,
    };
    // The marker sits on the rounded grid value, so on a tick; over a quarter note it sits on
    // the end, and "on the beat" is the target.
    let (magnitude, beyond) = match (figure.note, figure.over) {
        (_, true) => (1.0, true),
        (Some(note), false) => (onset::GRID[onset::grid_index(note)] / ONSET_SPAN, false),
        (None, false) => (0.0, false),
    };
    // Over a quarter note is drawn as ">" before a quarter note.
    let note = if figure.over {
        Some(NoteValue::Quarter)
    } else {
        figure.note
    };
    Cell {
        scale: Some(Scale {
            kind: ScaleKind::Onset,
            position: sign * magnitude,
            beyond,
        }),
        symbol: None,
        note,
        over: figure.over,
        text: String::new(),
        words: figure.words,
    }
}

/// The status of a played note.
pub fn status_cell(status: MatchStatus) -> Cell {
    let (symbol, word) = match status {
        MatchStatus::Correct => (Symbol::Correct, tr("Correct")),
        MatchStatus::WrongPitch => (Symbol::WrongPitch, tr("Wrong pitch")),
    };
    word_cell(symbol, word)
}

/// The status of a note that was not played.
pub fn missed_cell() -> Cell {
    word_cell(Symbol::Missed, tr("Missed"))
}

/// A status: its symbol, and its word as text and as words.
fn word_cell(symbol: Symbol, word: String) -> Cell {
    Cell {
        scale: None,
        symbol: Some(symbol),
        note: None,
        over: false,
        text: word.clone(),
        words: word,
    }
}

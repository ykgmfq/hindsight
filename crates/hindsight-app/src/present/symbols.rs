//! What each figure of a note's details shows: a symbol, a note symbol and a short text, and the
//! plain words that are its tooltip and its announced text. Widget-free; `ui::symbol_icon` draws
//! what it is given. The rules and the wording are those of the detail-symbols contract.

use hindsight_core::MatchStatus;
use hindsight_notation::Role;

use crate::i18n::{ntr, tr};
use crate::present::format;
use crate::present::onset::{self, Direction};

/// A shape that stands for a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    /// Triangle up: the pitch is above the reference.
    Sharp,
    /// Triangle down: the pitch is below the reference.
    Flat,
    /// Chevron left: the onset is before the beat.
    Early,
    /// Chevron right: the onset is after the beat.
    Late,
    /// A dot: a figure that rounds to zero, or "on the beat".
    Neutral,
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
            Symbol::Sharp => Role::Sharp,
            Symbol::Flat => Role::Flat,
            Symbol::Early => Role::Early,
            Symbol::Late => Role::Late,
            Symbol::Neutral | Symbol::Correct => Role::Ink,
            Symbol::WrongPitch | Symbol::Missed => Role::Attention,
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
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

/// The pitch deviation in cents, to whole cents. The symbol follows the rounded value.
pub fn cents_cell(cents: Option<f64>) -> Cell {
    let Some(v) = cents.filter(|v| v.is_finite()) else {
        return Cell::missing();
    };
    let r = format::cents_step(v);
    let n = r.unsigned_abs() as u32;
    let (symbol, words) = match r {
        0 => (Symbol::Neutral, ntr("{value} cent", "{value} cents", n)),
        r if r > 0 => (
            Symbol::Sharp,
            ntr("{value} cent sharp", "{value} cents sharp", n),
        ),
        _ => (
            Symbol::Flat,
            ntr("{value} cent flat", "{value} cents flat", n),
        ),
    };
    Cell {
        symbol: Some(symbol),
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
    let on_the_beat = figure.note.is_none() && !figure.over;
    let symbol = match figure.direction {
        _ if on_the_beat => Symbol::Neutral,
        Direction::Early => Symbol::Early,
        Direction::Late => Symbol::Late,
    };
    // Over a quarter note is drawn as ">" before a quarter note.
    let note = if figure.over {
        Some(NoteValue::Quarter)
    } else {
        figure.note
    };
    Cell {
        symbol: Some(symbol),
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
        symbol: Some(symbol),
        note: None,
        over: false,
        text: word.clone(),
        words: word,
    }
}

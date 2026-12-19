//! What each figure of a note's details shows: a scale with a marker or a status symbol with its
//! word, and the plain words that are its tooltip and its announced text. Widget-free;
//! `ui::scale_gauge` and `ui::symbol_icon` draw what they are given. The rules and the wording are
//! those of FR-038 and FR-039 of the desktop app spec.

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

/// The ticks on each side of the cents scale: one per fifth of the span, for every range.
pub const CENTS_STEPS: u8 = 5;
/// The cents span of the narrow range.
pub const CENTS_SPAN_NARROW: f64 = 25.0;
/// The cents span of the normal range.
pub const CENTS_SPAN_NORMAL: f64 = 50.0;
/// The cents span of the wide range.
pub const CENTS_SPAN_WIDE: f64 = 100.0;
/// The ticks on each side of the narrow onset scale: 1/32, 1/16 and 1/8 note.
pub const ONSET_STEPS_NARROW: u8 = 3;
/// The ticks on each side of the normal onset scale: 1/32, 1/16, 1/8 and 1/4 note.
pub const ONSET_STEPS_NORMAL: u8 = 4;
/// The outermost value of the narrow onset range, in whole notes.
pub const ONSET_OUTERMOST_NARROW: f64 = onset::GRID[2];
/// The outermost value of the normal onset range, in whole notes.
pub const ONSET_OUTERMOST_NORMAL: f64 = onset::OVER;

/// How far the cents scale reaches: its outermost value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CentsRange {
    /// 25 cents either way.
    Narrow,
    /// 50 cents either way.
    #[default]
    Normal,
    /// 100 cents either way.
    Wide,
}

impl CentsRange {
    /// The outermost value, in cents.
    pub fn span(self) -> f64 {
        match self {
            CentsRange::Narrow => CENTS_SPAN_NARROW,
            CentsRange::Normal => CENTS_SPAN_NORMAL,
            CentsRange::Wide => CENTS_SPAN_WIDE,
        }
    }

    /// The ticks on each side of the target.
    pub fn steps(self) -> u8 {
        CENTS_STEPS
    }
}

/// How far the onset scale reaches: its outermost value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OnsetRange {
    /// 1/8 note either way.
    Narrow,
    /// 1/4 note either way.
    #[default]
    Normal,
}

impl OnsetRange {
    /// The outermost value, in whole notes.
    pub fn outermost(self) -> f64 {
        match self {
            OnsetRange::Narrow => ONSET_OUTERMOST_NARROW,
            OnsetRange::Normal => ONSET_OUTERMOST_NORMAL,
        }
    }

    /// The ticks on each side of the target.
    pub fn steps(self) -> u8 {
        match self {
            OnsetRange::Narrow => ONSET_STEPS_NARROW,
            OnsetRange::Normal => ONSET_STEPS_NORMAL,
        }
    }
}

/// What a scale measures; it fixes the sign's meaning and the marker's colour.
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
    /// The ticks on each side of the target, so the gauge draws any range.
    pub steps: u8,
}

impl Scale {
    /// The tick positions, from the left end to the right end, without the target. Both scales
    /// are evenly spaced: the cents one because it is linear, the onset one because each tick is
    /// one doubling.
    pub fn ticks(_kind: ScaleKind, steps: u8) -> Vec<f64> {
        let right: Vec<f64> = (1..=steps)
            .map(|k| f64::from(k) / f64::from(steps))
            .collect();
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

/// One figure of the details, ready to draw and to say.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// The scale with the value's marker, for the cents and the onset.
    pub scale: Option<Scale>,
    pub symbol: Option<Symbol>,
    /// The status word, or the dash of a missing figure; empty for a scale.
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
pub fn cents_cell(cents: Option<f64>, range: CentsRange) -> Cell {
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
    let span = range.span();
    Cell {
        scale: Some(Scale {
            kind: ScaleKind::Cents,
            position: (r / span).clamp(-1.0, 1.0),
            beyond: r.abs() > span,
            steps: range.steps(),
        }),
        symbol: None,
        text: String::new(),
        words: words.replace("{value}", &n.to_string()),
    }
}

/// The onset deviation in the engine's quarter-note beats. `milliseconds` is given only while the
/// preference is on; it is added to the words, never to the scale.
pub fn onset_cell(beats: Option<f64>, range: OnsetRange, milliseconds: Option<f64>) -> Cell {
    let Some(beats) = beats.filter(|v| v.is_finite()) else {
        return Cell::missing();
    };
    let figure = onset::note_fraction(beats);
    let sign = match figure.direction {
        Direction::Early => -1.0,
        Direction::Late => 1.0,
    };
    let steps = range.steps();
    // The marker sits on the rounded grid value, so on a tick, one equal step per doubling; "on
    // the beat" is the target; a value past the range's outermost sits on the end.
    let (magnitude, beyond) = match (figure.note, figure.over) {
        (_, true) => (1.0, true),
        (Some(note), false) => {
            let tick = onset::grid_index(note) + 1;
            if tick > usize::from(steps) {
                (1.0, true)
            } else {
                (tick as f64 / f64::from(steps), false)
            }
        }
        (None, false) => (0.0, false),
    };
    let words = match milliseconds.filter(|v| v.is_finite()) {
        Some(ms) => format!("{}, {}", figure.words, format::ms_magnitude_text(ms)),
        None => figure.words,
    };
    Cell {
        scale: Some(Scale {
            kind: ScaleKind::Onset,
            position: sign * magnitude,
            beyond,
            steps,
        }),
        symbol: None,
        text: String::new(),
        words,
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
        text: word.clone(),
        words: word,
    }
}

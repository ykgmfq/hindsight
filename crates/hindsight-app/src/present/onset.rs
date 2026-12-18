//! A note's onset deviation against the written music: the engine's figure in quarter-note beats
//! becomes a fraction of a whole note with its direction, the tier of its mark, and the spread of
//! a group. The rules and wording are those of the onset contract.

use hindsight_notation::Tier;

use crate::i18n::tr;
use crate::present::format;

/// Below this many whole notes a deviation reads "on the beat", with no direction and no fraction.
pub const ON_THE_BEAT: f64 = 1.0 / 64.0;

/// The fractions of a whole note a deviation is rounded to, finest first. A deviation goes to the
/// nearest of them by the arithmetic midpoints; a midpoint itself goes to the coarser one.
pub const GRID: [f64; 4] = [1.0 / 32.0, 1.0 / 16.0, 1.0 / 8.0, 1.0 / 4.0];

/// Above this many whole notes the wording names no fraction.
pub const OVER: f64 = 1.0 / 4.0;

/// How the deviation relates to the beat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Early,
    Late,
}

/// One note's onset deviation, ready to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnsetFigure {
    /// The size of the mark, 1 (smallest) to 4.
    pub tier: Tier,
    /// The sign of the figure. The words leave it out for "on the beat", the mark keeps it, and a
    /// zero counts as late.
    pub direction: Direction,
    /// "about 1/16 note late", "on the beat", "over 1/4 note early".
    pub words: String,
}

/// A group's spread of onset deviations, a size without direction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpreadFigure {
    /// "±1/16 note", "±1/64 note", "over ±1/4 note".
    pub words: String,
}

/// Where a magnitude in whole notes falls on the grid.
enum Size {
    /// Under [`ON_THE_BEAT`].
    OnTheBeat,
    /// Index into [`GRID`].
    Grid(usize),
    /// Over [`OVER`].
    Over,
}

/// The size of `whole_notes`. A figure that is not a number counts as on the beat.
fn size(whole_notes: f64) -> Size {
    let f = whole_notes.abs();
    if f.is_nan() || f < ON_THE_BEAT {
        Size::OnTheBeat
    } else if f > OVER {
        Size::Over
    } else {
        let at_or_past = GRID.windows(2).filter(|w| f >= f64::midpoint(w[0], w[1]));
        Size::Grid(at_or_past.count())
    }
}

/// A grid fraction as written: `1/16`.
fn fraction_text(index: usize) -> String {
    format!("1/{}", (1.0 / GRID[index]).round() as u32)
}

/// The onset deviation of one note, `beats` in quarter notes (early negative, late positive).
///
/// The caller shows no onset figure for a note the engine gave no figure for.
pub fn note_fraction(beats: f64) -> OnsetFigure {
    let direction = if beats < 0.0 {
        Direction::Early
    } else {
        Direction::Late
    };
    let template = |early: String, late: String| match direction {
        Direction::Early => early,
        Direction::Late => late,
    };
    let (tier, words) = match size(beats / 4.0) {
        Size::OnTheBeat => (1, tr("on the beat")),
        Size::Grid(i) => (
            i as u8 + 1,
            template(
                tr("about {fraction} note early"),
                tr("about {fraction} note late"),
            )
            .replace("{fraction}", &fraction_text(i)),
        ),
        Size::Over => (
            4,
            template(tr("over 1/4 note early"), tr("over 1/4 note late")),
        ),
    };
    OnsetFigure {
        tier: Tier::new(tier).expect("tiers 1 to 4"),
        direction,
        words,
    }
}

/// The spread of a group's onset deviations, `beats` in quarter notes.
pub fn spread_fraction(beats: f64) -> SpreadFigure {
    let words = match size(beats / 4.0) {
        Size::OnTheBeat => tr("±1/64 note"),
        Size::Grid(i) => tr("±{fraction} note").replace("{fraction}", &fraction_text(i)),
        Size::Over => tr("over ±1/4 note"),
    };
    SpreadFigure { words }
}

/// The engine's milliseconds as a byline under a fraction: `+18 ms`.
pub fn byline(ms: f64) -> String {
    format::ms_text(ms)
}

//! Barlines, repeats and ending brackets (research R9). System-local staff spaces.

use crate::items::SysBuilder;
use hindsight_core::{Barline, EndingType};

/// Width of the barline drawn between two measures of one system: `end` is the previous
/// measure's `barline_right`, `start` the next measure's `barline_left`. Combines them: an end
/// repeat and a start repeat make one `:||:`; a repeat wins over a plain, double or final style;
/// otherwise `light-light` is double, `light-heavy` final and anything else thin.
pub fn boundary_width(end: Option<&Barline>, start: Option<&Barline>) -> f32 {
    let _ = (end, start);
    todo!("barlines")
}

/// Draw that barline with its left edge at `x` (staff lines from y = 0 to 4, repeat dots in
/// the two middle spaces); returns its width as [`boundary_width`].
pub fn boundary_items(
    x: f32,
    end: Option<&Barline>,
    start: Option<&Barline>,
    measure: usize,
    b: &mut SysBuilder,
) -> f32 {
    let _ = (x, end, start, measure, b);
    todo!("barlines")
}

/// The barline at the end of a system (or of the score): only the end side, drawn in full
/// (an end repeat keeps its dots). Width = `boundary_width(end, None)`.
pub fn end_items(x: f32, end: Option<&Barline>, measure: usize, b: &mut SysBuilder) -> f32 {
    boundary_items(x, end, None, measure, b)
}

/// The start side only, drawn after clef and key at a system start (and at the score's start):
/// a start repeat, drawn in full; nothing otherwise. Returns the width (0 when nothing).
pub fn start_items(x: f32, start: Option<&Barline>, measure: usize, b: &mut SysBuilder) -> f32 {
    boundary_items(x, None, start.filter(|s| s.repeat.is_some()), measure, b)
}

/// Width of [`start_items`].
pub fn start_width(start: Option<&Barline>) -> f32 {
    let _ = start;
    todo!("barlines")
}

/// One part of an ending bracket within a system.
#[derive(Clone, Debug, PartialEq)]
pub struct EndingPart {
    /// Left and right x of the part.
    pub x0: f32,
    pub x1: f32,
    /// Numbers to print ("1.", "1, 2."); printed only when `show_numbers`.
    pub numbers: Vec<u32>,
    pub show_numbers: bool,
    /// The part starts at the bracket's start (draws a down hook on the left), and ends at the
    /// bracket's end.
    pub starts_here: bool,
    pub ends_here: bool,
    /// How the bracket ends when `ends_here`: `Stop` closes it with a hook, `Discontinue` leaves
    /// it open.
    pub end_kind: EndingType,
    /// Index of the measure that owns the part (for tags).
    pub measure: usize,
}

/// Draw one bracket part with its horizontal line at local `y` (above the staff, negative),
/// hooks 1.5 staff spaces long, and the numbers as a text item at its left.
pub fn ending_items(part: &EndingPart, y: f32, b: &mut SysBuilder) {
    let _ = (part, y, b);
    todo!("barlines")
}

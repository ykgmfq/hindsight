//! Staff geometry and the drawing of clefs, key signatures, time signatures and ledger lines
//! (research R8). System-local staff spaces; see `items.rs`.

use crate::items::SysBuilder;
use hindsight_core::{Clef, TimeSignature, WrittenPitch};

/// Staff position of a written pitch under a clef: 0 is the bottom line, each step is half a
/// staff space (a space is odd, a line even), negative below the staff.
pub fn staff_position(clef: &Clef, pitch: &WrittenPitch) -> i32 {
    let _ = (clef, pitch);
    todo!("staff")
}

/// y of a staff position: line k (position 2k) is at y = 4 - k.
pub fn y_of_pos(pos: i32) -> f32 {
    4.0 - pos as f32 * 0.5
}

/// Five staff lines from `x0` to `x1`.
pub fn staff_lines(x0: f32, x1: f32, b: &mut SysBuilder) {
    let _ = (x0, x1, b);
    todo!("staff")
}

/// Width taken by a clef (full size, or change size), glyph plus the gap after it.
pub fn clef_width(clef: &Clef, change: bool) -> f32 {
    let _ = (clef, change);
    todo!("staff")
}

/// Draw a clef with its left edge at `x`; returns its width as [`clef_width`].
pub fn clef_items(clef: &Clef, x: f32, change: bool, measure: usize, b: &mut SysBuilder) -> f32 {
    let _ = (clef, x, change, measure, b);
    todo!("staff")
}

/// Width of a key signature, including cancelling naturals when `previous` is given.
pub fn key_width(fifths: i32, previous: Option<i32>) -> f32 {
    let _ = (fifths, previous);
    todo!("staff")
}

/// Draw a key signature; when `previous` is the key in force before and the change removes
/// accidentals, naturals for the removed ones come first. Returns the width as [`key_width`].
pub fn key_items(
    fifths: i32,
    previous: Option<i32>,
    clef: &Clef,
    x: f32,
    measure: usize,
    b: &mut SysBuilder,
) -> f32 {
    let _ = (fifths, previous, clef, x, measure, b);
    todo!("staff")
}

/// Width of a time signature.
pub fn time_width(time: &TimeSignature) -> f32 {
    let _ = time;
    todo!("staff")
}

/// Draw a time signature as numerals; returns its width.
pub fn time_items(time: &TimeSignature, x: f32, measure: usize, b: &mut SysBuilder) -> f32 {
    let _ = (time, x, measure, b);
    todo!("staff")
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
    let _ = (pos, x, w, scale, measure, element, b);
    todo!("staff")
}

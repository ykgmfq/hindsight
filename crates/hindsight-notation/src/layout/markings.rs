//! Fingerings and string numerals above their heads: beyond the skyline of what is already
//! drawn, below the room reserved for marks. System-local staff spaces.

use super::skyline::Skyline;
use super::text;
use crate::items::{ItemTag, SysBuilder, TagKind};
use crate::{Align, Glyph, Role};
use hindsight_core::{Fingering, NoteHead};

/// Size of a string numeral.
pub(super) const STRING_SIZE: f32 = 1.1;
/// Gap between stacked markings and to the skyline.
const GAP: f32 = 0.3;
/// Widest fingering glyph, for the skyline range.
const FINGER_W: f32 = 0.9;

/// The Roman numeral of a cello string, or `None` for a string number outside the four strings.
fn numeral(string: u8) -> Option<&'static str> {
    match string {
        1 => Some("I"),
        2 => Some("II"),
        3 => Some("III"),
        4 => Some("IV"),
        _ => None,
    }
}

/// The glyph of a fingering, or `None` for a finger number that has none.
fn finger_glyph(f: Fingering) -> Option<Glyph> {
    match f {
        Fingering::Finger(0) => Some(Glyph::Fingering0),
        Fingering::Finger(1) => Some(Glyph::Fingering1),
        Fingering::Finger(2) => Some(Glyph::Fingering2),
        Fingering::Finger(3) => Some(Glyph::Fingering3),
        Fingering::Finger(4) => Some(Glyph::Fingering4),
        Fingering::Finger(_) => None,
        Fingering::Thumb => Some(Glyph::StringsThumbPosition),
    }
}

/// Width of the string numeral of a head, if it has one that is drawn.
pub(super) fn text_width(h: &NoteHead) -> Option<f32> {
    if h.continuation {
        return None;
    }
    h.string
        .and_then(numeral)
        .map(|n| text::estimate_width(n, STRING_SIZE))
}

/// A head's markings to place.
pub(super) struct MarkReq {
    pub cx: f32,
    pub measure: usize,
    pub element: usize,
    pub head: usize,
    pub string: Option<u8>,
    pub fingering: Option<Fingering>,
}

/// Places the markings of one head: the fingering nearest the head, the string numeral above it.
pub(super) fn place(r: &MarkReq, sky: &mut Skyline, b: &mut SysBuilder) {
    let mut tag = ItemTag::owned(TagKind::Marking, r.measure, r.element);
    tag.head = r.head;
    let finger = r.fingering.and_then(finger_glyph);
    let numeral = r.string.and_then(numeral);
    let mut cursor = f32::INFINITY;
    if let Some(g) = finger {
        let bb = g.bounds();
        let top = sky.top_over(r.cx - FINGER_W / 2.0, r.cx + FINGER_W / 2.0);
        let bottom = top - GAP;
        let oy = bottom - bb.y - bb.height;
        let first = b.items.len();
        b.glyph(g, r.cx - (bb.x + bb.width / 2.0), oy, 1.0, tag);
        cursor = oy + bb.y - GAP;
        for item in &b.items[first..] {
            super::systems::sky_add(sky, item);
        }
    }
    if let Some(n) = numeral {
        let w = text::estimate_width(n, STRING_SIZE);
        let h = text::FRAME_HEIGHT_EM * STRING_SIZE;
        let top = sky.top_over(r.cx - w / 2.0, r.cx + w / 2.0) - GAP;
        let bottom = cursor.min(top);
        let first = b.items.len();
        b.push(
            text::text_item(
                n,
                STRING_SIZE,
                r.cx,
                bottom - h / 2.0,
                Align::Center,
                Role::Ink,
            ),
            tag,
        );
        for item in &b.items[first..] {
            super::systems::sky_add(sky, item);
        }
    }
}

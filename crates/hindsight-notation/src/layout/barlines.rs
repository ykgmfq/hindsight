//! Barlines, repeats and ending brackets, in system-local staff spaces.

use crate::geom::Point;
use crate::glyph::{
    BARLINE_SEPARATION, Glyph, REPEAT_DOT_SEPARATION, THICK_BARLINE_THICKNESS,
    THIN_BARLINE_THICKNESS, THIN_THICK_BARLINE_SEPARATION,
};
use crate::items::{ItemTag, SysBuilder, TagKind};
use crate::layout::text::text_item;
use crate::{Align, Role};
use hindsight_core::{Barline, EndingType};

/// Length of an ending bracket's hooks.
const HOOK_LENGTH: f32 = 1.5;
/// Ending brackets are drawn lighter than `BRACKET_THICKNESS`, which suits a bracket glyph.
const BRACKET_LINE: f32 = THIN_BARLINE_THICKNESS;
/// Font size of the ending numbers.
const NUMBER_SIZE: f32 = 1.2;

/// One piece of a barline, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Dots,
    Thin,
    Thick,
}

/// The pieces of the barline that joins `end` and `start`. A repeat on either side wins over
/// any style; an end repeat puts its dots left of the bars, a start repeat right of them.
fn parts(end: Option<&Barline>, start: Option<&Barline>) -> Vec<Part> {
    let end_repeat = end.is_some_and(|b| b.repeat.is_some());
    let start_repeat = start.is_some_and(|b| b.repeat.is_some());
    match (end_repeat, start_repeat) {
        (true, true) => vec![Part::Dots, Part::Thin, Part::Thin, Part::Dots],
        (true, false) => vec![Part::Dots, Part::Thin, Part::Thick],
        (false, true) => vec![Part::Thick, Part::Thin, Part::Dots],
        (false, false) => {
            let style = |b: Option<&Barline>, s: &str| {
                b.and_then(|b| b.style.as_deref()).is_some_and(|x| x == s)
            };
            let is = |s: &str| style(end, s) || style(start, s);
            if is("light-heavy") {
                vec![Part::Thin, Part::Thick]
            } else if is("light-light") {
                vec![Part::Thin, Part::Thin]
            } else {
                vec![Part::Thin]
            }
        }
    }
}

/// Width of one piece of a barline.
fn part_width(p: Part) -> f32 {
    match p {
        Part::Dots => Glyph::RepeatDot.bounds().width,
        Part::Thin => THIN_BARLINE_THICKNESS,
        Part::Thick => THICK_BARLINE_THICKNESS,
    }
}

/// Clear space between two neighbouring pieces.
fn gap(a: Part, b: Part) -> f32 {
    match (a, b) {
        (Part::Dots, _) | (_, Part::Dots) => REPEAT_DOT_SEPARATION,
        (Part::Thin, Part::Thin) => BARLINE_SEPARATION,
        _ => THIN_THICK_BARLINE_SEPARATION,
    }
}

/// Total width of the pieces and the gaps between them.
fn parts_width(parts: &[Part]) -> f32 {
    let widths: f32 = parts.iter().map(|p| part_width(*p)).sum();
    let gaps: f32 = parts.windows(2).map(|w| gap(w[0], w[1])).sum();
    widths + gaps
}

/// Width of the barline drawn between two measures of one system: `end` is the previous
/// measure's `barline_right`, `start` the next measure's `barline_left`. Combines them: an end
/// repeat and a start repeat make one `:||:`; a repeat wins over a plain, double or final style;
/// otherwise `light-light` is double, `light-heavy` final and anything else thin.
pub fn boundary_width(end: Option<&Barline>, start: Option<&Barline>) -> f32 {
    parts_width(&parts(end, start))
}

/// Draws that barline across the staff with its left edge at `x`; returns its width as
/// [`boundary_width`].
pub fn boundary_items(
    x: f32,
    end: Option<&Barline>,
    start: Option<&Barline>,
    measure: usize,
    b: &mut SysBuilder,
) -> f32 {
    let tag = ItemTag::owned(TagKind::Barline, measure, usize::MAX);
    let all = parts(end, start);
    let mut cx = x;
    for (i, part) in all.iter().enumerate() {
        if i > 0 {
            cx += gap(all[i - 1], *part);
        }
        let w = part_width(*part);
        match part {
            Part::Dots => {
                for y in [1.5, 2.5] {
                    b.glyph(
                        Glyph::RepeatDot,
                        cx - Glyph::RepeatDot.bounds().x,
                        y,
                        1.0,
                        tag,
                    );
                }
            }
            Part::Thin | Part::Thick => b.line(
                Point {
                    x: cx + w / 2.0,
                    y: 0.0,
                },
                Point {
                    x: cx + w / 2.0,
                    y: 4.0,
                },
                w,
                tag,
            ),
        }
        cx += w;
    }
    parts_width(&all)
}

/// The barline at the end of a system (or of the score): only the end side, drawn in full
/// (an end repeat keeps its dots). Width = `boundary_width(end, None)`.
pub fn end_items(x: f32, end: Option<&Barline>, measure: usize, b: &mut SysBuilder) -> f32 {
    boundary_items(x, end, None, measure, b)
}

/// The start side only, drawn after clef and key at a system start (and at the score's start):
/// a start repeat, drawn in full; nothing otherwise. Returns the width (0 when nothing).
pub fn start_items(x: f32, start: Option<&Barline>, measure: usize, b: &mut SysBuilder) -> f32 {
    match start.filter(|s| s.repeat.is_some()) {
        Some(s) => boundary_items(x, None, Some(s), measure, b),
        None => 0.0,
    }
}

/// Width of [`start_items`].
pub fn start_width(start: Option<&Barline>) -> f32 {
    match start.filter(|s| s.repeat.is_some()) {
        Some(s) => boundary_width(None, Some(s)),
        None => 0.0,
    }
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

/// "1." or "1, 2." for the numbers of an ending.
fn number_label(numbers: &[u32]) -> String {
    let joined: Vec<String> = numbers.iter().map(u32::to_string).collect();
    format!("{}.", joined.join(", "))
}

/// Draws one bracket part with its horizontal line at local `y` (above the staff, so negative)
/// and the numbers as a text item at its left.
pub fn ending_items(part: &EndingPart, y: f32, b: &mut SysBuilder) {
    let tag = ItemTag::owned(TagKind::Ending, part.measure, usize::MAX);
    b.line(
        Point { x: part.x0, y },
        Point { x: part.x1, y },
        BRACKET_LINE,
        tag,
    );
    if part.starts_here {
        b.line(
            Point { x: part.x0, y },
            Point {
                x: part.x0,
                y: y + HOOK_LENGTH,
            },
            BRACKET_LINE,
            tag,
        );
    }
    if part.ends_here && part.end_kind == EndingType::Stop {
        b.line(
            Point { x: part.x1, y },
            Point {
                x: part.x1,
                y: y + HOOK_LENGTH,
            },
            BRACKET_LINE,
            tag,
        );
    }
    if part.show_numbers && !part.numbers.is_empty() {
        b.push(
            text_item(
                &number_label(&part.numbers),
                NUMBER_SIZE,
                part.x0 + 0.4,
                y + 0.9,
                Align::Start,
                Role::Ink,
            ),
            ItemTag::owned(TagKind::Text, part.measure, usize::MAX),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Item;
    use hindsight_core::{RepeatDirection, RepeatMark};

    /// A barline with the given style.
    fn style(s: &str) -> Barline {
        Barline {
            style: Some(s.to_string()),
            ..Barline::default()
        }
    }

    /// A barline with a repeat sign.
    fn repeat(direction: RepeatDirection) -> Barline {
        Barline {
            repeat: Some(RepeatMark {
                direction,
                times: None,
            }),
            ..Barline::default()
        }
    }

    /// Bars as (centre x, thickness), dots as (left edge x, y), and the width.
    type Drawn = (Vec<(f32, f32)>, Vec<(f32, f32)>, f32);

    /// Draws the boundary at x = 10 and returns what was drawn, after checking tags and width.
    fn draw(end: Option<&Barline>, start: Option<&Barline>) -> Drawn {
        let mut b = SysBuilder::default();
        let w = boundary_items(10.0, end, start, 4, &mut b);
        assert_eq!(w, boundary_width(end, start));
        assert!(
            b.tags
                .iter()
                .all(|t| *t == ItemTag::owned(TagKind::Barline, 4, usize::MAX))
        );
        let (mut bars, mut dots) = (vec![], vec![]);
        for i in &b.items {
            match i {
                Item::Line {
                    from,
                    to,
                    thickness,
                    ..
                } => {
                    assert_eq!((from.x, from.y, to.x, to.y), (from.x, 0.0, from.x, 4.0));
                    bars.push((from.x, *thickness));
                }
                Item::Glyph { glyph, origin, .. } => {
                    assert_eq!(*glyph, Glyph::RepeatDot);
                    dots.push((origin.x, origin.y));
                }
                _ => panic!(),
            }
        }
        (bars, dots, w)
    }

    /// Whether two numbers are equal within float noise.
    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    #[test]
    fn plain_double_and_final() {
        let (bars, dots, w) = draw(None, None);
        assert!(dots.is_empty() && close(w, 0.16));
        assert!(close(bars[0].0, 10.08) && close(bars[0].1, 0.16));
        let (_, _, w) = draw(Some(&style("regular")), Some(&style("dashed")));
        assert!(close(w, 0.16));
        let (bars, _, w) = draw(Some(&style("light-light")), None);
        assert!(close(w, 0.16 + 0.4 + 0.16));
        assert!(close(bars[0].0, 10.08) && close(bars[1].0, 10.0 + 0.16 + 0.4 + 0.08));
        let (bars, _, w) = draw(Some(&style("light-heavy")), None);
        assert!(close(w, 0.16 + 0.4 + 0.5));
        assert!(close(bars[1].0, 10.0 + 0.56 + 0.25) && close(bars[1].1, 0.5));
        // A style on the start side counts too.
        assert!(close(
            boundary_width(None, Some(&style("light-light"))),
            0.72
        ));
    }

    #[test]
    fn end_repeat_is_dots_thin_thick() {
        let end = repeat(RepeatDirection::Backward);
        let (bars, dots, w) = draw(Some(&end), None);
        assert!(close(w, 0.4 + 0.16 + 0.16 + 0.4 + 0.5));
        assert_eq!(dots, [(10.0, 1.5), (10.0, 2.5)]);
        assert!(close(bars[0].0, 10.0 + 0.56 + 0.08) && close(bars[0].1, 0.16));
        assert!(close(bars[1].0, 10.0 + 0.72 + 0.4 + 0.25) && close(bars[1].1, 0.5));
        // A repeat wins over a final style.
        let both = Barline {
            style: Some("light-heavy".into()),
            ..end.clone()
        };
        assert_eq!(boundary_width(Some(&both), None), w);
        let (_, _, w2) = end_items_width(&end);
        assert_eq!(w2, w);
    }

    /// Draws only the end side and returns the width in the shape of [`Drawn`].
    fn end_items_width(end: &Barline) -> ((), (), f32) {
        let mut b = SysBuilder::default();
        ((), (), end_items(0.0, Some(end), 0, &mut b))
    }

    #[test]
    fn start_repeat_is_thick_thin_dots() {
        let start = repeat(RepeatDirection::Forward);
        let (bars, dots, w) = draw(None, Some(&start));
        assert!(close(w, 0.5 + 0.4 + 0.16 + 0.16 + 0.4));
        assert!(close(bars[0].0, 10.25) && close(bars[0].1, 0.5));
        assert!(close(bars[1].0, 10.0 + 0.9 + 0.08) && close(bars[1].1, 0.16));
        assert!(close(dots[0].0, 10.0 + 0.9 + 0.16 + 0.16) && dots.len() == 2);
        // The dots end at the right edge of the barline.
        assert!(close(dots[0].0 + 0.4, 10.0 + w));
    }

    #[test]
    fn both_repeats_make_one_double_repeat() {
        let end = repeat(RepeatDirection::Backward);
        let start = repeat(RepeatDirection::Forward);
        let (bars, dots, w) = draw(Some(&end), Some(&start));
        assert!(close(w, 0.4 + 0.16 + 0.16 + 0.4 + 0.16 + 0.16 + 0.4));
        assert_eq!(bars.len(), 2);
        assert_eq!(dots.len(), 4);
        assert!(close(bars[1].0 - bars[0].0, 0.16 + 0.4));
        assert!(close(dots[2].0 + 0.4, 10.0 + w));
    }

    #[test]
    fn dots_do_not_touch_the_bar() {
        let (bars, dots, _) = draw(Some(&repeat(RepeatDirection::Backward)), None);
        let dot_right = dots[0].0 + 0.4;
        let bar_left = bars[0].0 - bars[0].1 / 2.0;
        assert!(close(bar_left - dot_right, REPEAT_DOT_SEPARATION));
    }

    #[test]
    fn start_side_only() {
        let start = repeat(RepeatDirection::Forward);
        assert!(close(start_width(Some(&start)), 1.62));
        let mut b = SysBuilder::default();
        assert!(close(start_items(3.0, Some(&start), 2, &mut b), 1.62));
        assert_eq!(b.items.len(), 4);
        // Without a repeat nothing is drawn, whatever the style.
        let mut b = SysBuilder::default();
        assert_eq!(
            start_items(3.0, Some(&style("light-heavy")), 2, &mut b),
            0.0
        );
        assert_eq!(start_items(3.0, None, 2, &mut b), 0.0);
        assert!(b.items.is_empty());
        assert_eq!(start_width(Some(&style("light-heavy"))), 0.0);
        assert_eq!(start_width(None), 0.0);
    }

    /// An ending bracket part in measure 3 with the numbers 1 and 2.
    fn part(starts_here: bool, ends_here: bool, end_kind: EndingType) -> EndingPart {
        EndingPart {
            x0: 5.0,
            x1: 20.0,
            numbers: vec![1, 2],
            show_numbers: true,
            starts_here,
            ends_here,
            end_kind,
            measure: 3,
        }
    }

    /// The (x1, y1, x2, y2) of every line item.
    fn lines(b: &SysBuilder) -> Vec<(f32, f32, f32, f32)> {
        b.items
            .iter()
            .filter_map(|i| match i {
                Item::Line { from, to, .. } => Some((from.x, from.y, to.x, to.y)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn closed_bracket_has_both_hooks_and_numbers() {
        let mut b = SysBuilder::default();
        ending_items(&part(true, true, EndingType::Stop), -2.0, &mut b);
        assert_eq!(
            lines(&b),
            [
                (5.0, -2.0, 20.0, -2.0),
                (5.0, -2.0, 5.0, -0.5),
                (20.0, -2.0, 20.0, -0.5)
            ]
        );
        let Item::Text {
            text,
            frame,
            size,
            align,
            ..
        } = &b.items[3]
        else {
            panic!()
        };
        assert_eq!(text, "1, 2.");
        assert_eq!((*size, *align), (1.2, Align::Start));
        assert!(close(frame.x, 5.4) && close(frame.y + frame.height / 2.0, -1.1));
        assert_eq!(b.tags[3].kind, TagKind::Text);
        assert!(
            b.tags[..3]
                .iter()
                .all(|t| *t == ItemTag::owned(TagKind::Ending, 3, usize::MAX))
        );
    }

    #[test]
    fn discontinued_and_continued_parts_are_open() {
        let mut b = SysBuilder::default();
        ending_items(&part(true, true, EndingType::Discontinue), -2.0, &mut b);
        assert_eq!(lines(&b).len(), 2);
        // A continuation part: no left hook, no right hook, no numbers.
        let mut cont = part(false, false, EndingType::Stop);
        cont.show_numbers = false;
        let mut b = SysBuilder::default();
        ending_items(&cont, -2.0, &mut b);
        assert_eq!(b.items.len(), 1);
        // The last part of a bracket closes it.
        cont.ends_here = true;
        let mut b = SysBuilder::default();
        ending_items(&cont, -2.0, &mut b);
        assert_eq!(
            lines(&b),
            [(5.0, -2.0, 20.0, -2.0), (20.0, -2.0, 20.0, -0.5)]
        );
    }

    #[test]
    fn single_number_label() {
        assert_eq!(number_label(&[1]), "1.");
        assert_eq!(number_label(&[1, 2, 3]), "1, 2, 3.");
    }
}

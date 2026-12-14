//! Text frames: the renderer cannot measure the painter's font, so it estimates the extent and
//! reserves a frame the painter must fit the text into.

use crate::geom::Rect;
use crate::{Align, Item, Role};

/// Frame height in em.
pub const FRAME_HEIGHT_EM: f32 = 1.3;

/// Estimated width of `text` at `size`: a narrow advance per scalar value in the Latin and nearby
/// ranges, a full em for wider scripts, plus a small margin.
pub fn estimate_width(text: &str, size: f32) -> f32 {
    let em: f32 = text
        .chars()
        .map(|c| if (c as u32) < 0x800 { 0.6 } else { 1.0 })
        .sum();
    (em + 0.2) * size
}

/// The frame of `text`: `anchor_x` is the left edge for `Start`, the centre for `Center` and the
/// right edge for `End`; `y_center` is the vertical centre.
pub fn frame(text: &str, size: f32, anchor_x: f32, y_center: f32, align: Align) -> Rect {
    let width = estimate_width(text, size);
    let x = match align {
        Align::Start => anchor_x,
        Align::Center => anchor_x - width / 2.0,
        Align::End => anchor_x - width,
    };
    let height = FRAME_HEIGHT_EM * size;
    Rect {
        x,
        y: y_center - height / 2.0,
        width,
        height,
    }
}

/// A text item with its frame, anchored as in [`frame`].
pub fn text_item(
    text: &str,
    size: f32,
    anchor_x: f32,
    y_center: f32,
    align: Align,
    role: Role,
) -> Item {
    Item::Text {
        text: text.to_string(),
        frame: frame(text, size, anchor_x, y_center, align),
        size,
        align,
        role,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_digits_and_cjk() {
        // "IV": 2 × 0.6 + 0.2 = 1.4 em.
        assert!((estimate_width("IV", 10.0) - 14.0).abs() < 1e-4);
        assert!((estimate_width("12", 10.0) - 14.0).abs() < 1e-4);
        // Three CJK characters: 3 × 1.0 + 0.2 = 3.2 em.
        assert!((estimate_width("跳躍後", 10.0) - 32.0).abs() < 1e-4);
        assert!((estimate_width("", 10.0) - 2.0).abs() < 1e-4);
    }

    #[test]
    fn frames_follow_the_alignment() {
        let w = estimate_width("ab", 10.0);
        assert_eq!(frame("ab", 10.0, 50.0, 20.0, Align::Start).x, 50.0);
        assert!((frame("ab", 10.0, 50.0, 20.0, Align::Center).x - (50.0 - w / 2.0)).abs() < 1e-4);
        assert!((frame("ab", 10.0, 50.0, 20.0, Align::End).x - (50.0 - w)).abs() < 1e-4);
        let f = frame("ab", 10.0, 50.0, 20.0, Align::Start);
        assert!((f.height - 13.0).abs() < 1e-4 && (f.y + f.height / 2.0 - 20.0).abs() < 1e-4);
    }
}

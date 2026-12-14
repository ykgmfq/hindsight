//! `draw_marks` (research R12).

use crate::{Layout, Mark, MarkLayer};

/// Never changes the layout and never panics. Linear in the number of marks.
pub fn draw_marks(layout: &Layout, marks: &[Mark]) -> MarkLayer {
    let _ = (layout, marks);
    todo!("marks")
}

//! `svg()` (research R14).

use crate::{Layout, MarkLayer, SvgOptions};

/// A self-contained SVG document, byte-identical for identical input. For tests and review.
pub fn svg(layout: &Layout, marks: Option<&MarkLayer>, options: &SvgOptions) -> String {
    let _ = (layout, marks, options);
    todo!("svg")
}

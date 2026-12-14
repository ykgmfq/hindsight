//! Raster overlap check (research R15), compiled only with `test-hooks`.

use crate::{Layout, MarkLayer};

/// Two overlapping items.
#[derive(Clone, Debug, PartialEq)]
pub struct Overlap {
    /// System index.
    pub system: usize,
    /// Indices into the system's items (notation) or the mark layer's items for that system.
    pub a: ItemRef,
    pub b: ItemRef,
}

/// An item of the notation or of the mark layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemRef {
    Notation(usize),
    Mark(usize),
}

/// Every pair of items whose rasters share a pixel, except pairs joined by design.
pub fn overlaps(layout: &Layout, marks: Option<&MarkLayer>) -> Vec<Overlap> {
    let _ = (layout, marks);
    todo!("check")
}

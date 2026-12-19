//! Cutting laid-out systems into pages for the full-screen score, and keeping the player's place
//! when the pages are cut again. The rules are those of FR-037 of the desktop app spec.

use std::ops::Range;

use crate::i18n::ntr;

/// Where one laid-out system sits, in the order of the layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemSpan {
    /// The first measure of the system.
    pub first_measure: usize,
    /// The top edge of the system's bounds.
    pub top: f32,
    /// The bottom edge of the system's bounds.
    pub bottom: f32,
}

/// The pages of one layout: runs of system indices.
///
/// The ranges are non-empty, consecutive and together cover every system once. With no systems
/// there are no ranges.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pages {
    pub ranges: Vec<Range<usize>>,
}

impl Pages {
    /// How many pages there are.
    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    /// Whether there is no page at all.
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }
}

/// Which page is shown out of how many, for "Page {n} of {m}".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    /// Zero-based.
    pub index: usize,
    pub of: usize,
}

impl Page {
    /// "Page 3 of 12".
    pub fn text(&self) -> String {
        ntr("Page {n} of {m}", "Page {n} of {m}", self.of as u32)
            .replace("{n}", &(self.index + 1).to_string())
            .replace("{m}", &self.of.to_string())
    }
}

/// Fills pages greedily with whole systems: a page starts at system `a` and takes the following
/// systems `b` while `bottom(b) - top(a) <= height`. A page holds at least one system, so a
/// system taller than `height` stands alone.
pub fn paginate(spans: &[SystemSpan], height: f32) -> Pages {
    let mut ranges = Vec::new();
    let mut start = 0;
    while start < spans.len() {
        let top = spans[start].top;
        let mut end = start + 1;
        while end < spans.len() && spans[end].bottom - top <= height {
            end += 1;
        }
        ranges.push(start..end);
        start = end;
    }
    Pages { ranges }
}

/// The index of the page that holds the system whose first measure is the greatest one not above
/// `measure`. A measure before the first system maps to page 0, one after the last to the last
/// page; with no pages the answer is 0.
pub fn page_of_measure(pages: &Pages, spans: &[SystemSpan], measure: usize) -> usize {
    let system = spans
        .iter()
        .rposition(|s| s.first_measure <= measure)
        .unwrap_or(0);
    pages
        .ranges
        .iter()
        .position(|r| r.contains(&system))
        .unwrap_or(0)
}

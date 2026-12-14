//! SMuFL glyphs with Bravura outlines, and Bravura's engraving defaults, in staff spaces.

#[rustfmt::skip]
mod table;

use crate::geom::{PathCmd, Point, Rect};

pub use table::{
    ALL, BARLINE_SEPARATION, BEAM_THICKNESS, BRACKET_THICKNESS, BRAVURA_VERSION, Glyph,
    LEDGER_LINE_EXTENSION, LEDGER_LINE_THICKNESS, REPEAT_DOT_SEPARATION, STAFF_LINE_THICKNESS,
    STEM_THICKNESS, THICK_BARLINE_THICKNESS, THIN_BARLINE_THICKNESS, THIN_THICK_BARLINE_SEPARATION,
    TIE_ENDPOINT_THICKNESS, TIE_MIDPOINT_THICKNESS,
};

impl Glyph {
    /// Outline in staff spaces, y down, relative to the glyph origin.
    pub fn outline(self) -> &'static [PathCmd] {
        table::outline(self)
    }

    /// Bounding box in staff spaces, relative to the glyph origin.
    pub fn bounds(self) -> Rect {
        table::bounds(self)
    }

    /// The SMuFL name, e.g. "noteheadBlack".
    pub fn smufl_name(self) -> &'static str {
        table::smufl_name(self)
    }

    /// Where a stem pointing up attaches (south-east corner of the head).
    pub fn stem_up_se(self) -> Option<Point> {
        table::stem_up_se(self)
    }

    /// Where a stem pointing down attaches (north-west corner of the head).
    pub fn stem_down_nw(self) -> Option<Point> {
        table::stem_down_nw(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::path_bounds;

    #[test]
    fn every_glyph_has_an_outline_within_its_metadata_box() {
        const TOL: f32 = 0.01;
        for g in ALL {
            assert!(!g.outline().is_empty(), "{}", g.smufl_name());
            let b = g.bounds();
            let o = path_bounds(g.outline()).expect("non-empty outline has bounds");
            assert!(o.x >= b.x - TOL, "{} left", g.smufl_name());
            assert!(o.y >= b.y - TOL, "{} top", g.smufl_name());
            assert!(
                o.x + o.width <= b.x + b.width + TOL,
                "{} right",
                g.smufl_name()
            );
            assert!(
                o.y + o.height <= b.y + b.height + TOL,
                "{} bottom",
                g.smufl_name()
            );
        }
    }

    #[test]
    fn names_are_unique_and_smufl_cased() {
        assert_eq!(Glyph::NoteheadBlack.smufl_name(), "noteheadBlack");
        assert_eq!(Glyph::GClef8vb.smufl_name(), "gClef8vb");
        let mut names: Vec<_> = ALL.iter().map(|g| g.smufl_name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), ALL.len());
    }

    #[test]
    fn black_notehead_is_about_one_and_a_bit_staff_spaces_wide() {
        // Bravura's noteheadBlack bBox: 1.18 x 1.0 staff spaces.
        let b = Glyph::NoteheadBlack.bounds();
        assert!((b.width - 1.18).abs() < 0.01 && (b.height - 1.0).abs() < 0.01);
        assert!(Glyph::NoteheadBlack.stem_up_se().is_some());
    }

    #[test]
    fn engraving_defaults_are_bravuras() {
        assert_eq!(STAFF_LINE_THICKNESS, 0.13);
        assert_eq!(BEAM_THICKNESS, 0.5);
    }
}

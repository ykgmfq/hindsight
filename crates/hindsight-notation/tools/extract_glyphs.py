# /// script
# requires-python = ">=3.11"
# dependencies = ["fontTools==4.*"]
# ///
"""Generates src/glyph/table.rs from a pinned Bravura release.

Usage (from the repository root):

    uv run crates/hindsight-notation/tools/extract_glyphs.py \
        --font path/to/Bravura.otf --metadata path/to/Bravura.json

Download both files from the release named below.  The font is not checked in.
Both files are verified against the SHA-256 constants below before anything is read.
Output is byte-stable: fixed glyph order, fixed decimals, no timestamp.

Units: staff spaces (font units / 250), y down, relative to the glyph origin.
"""

import argparse
import hashlib
import io
import json
import sys
from pathlib import Path

from fontTools.pens.basePen import BasePen
from fontTools.pens.boundsPen import BoundsPen
from fontTools.ttLib import TTFont

# ---------------------------------------------------------------------------
# Pinned release.  The hashes were computed on first download (trust on first use).
# ---------------------------------------------------------------------------
BRAVURA_VERSION = "1.482"
RELEASE_URL = "https://github.com/steinbergmedia/bravura/releases/tag/bravura-1.482"
DOWNLOAD_BASE = "https://github.com/steinbergmedia/bravura/releases/download/bravura-1.482/"
FONT_FILE = "Bravura.otf"
METADATA_FILE = "Bravura.json"
FONT_SHA256 = "cdf0f893ee1fdb64b7f6713d71ee0dcfc349c0ac01429a8e451b01a9e79f5f3b"
METADATA_SHA256 = "489fb4d734fc0b72a3cc601b50ebdf0bf8c57802ab9893e52ce030b86bf2ce11"

STAFF_SPACE_UNITS_DIVISOR = 4  # one staff space is a quarter of the em
DECIMALS = 3
BOUNDS_TOLERANCE = 0.002  # staff spaces; metadata rounds to 3 decimals

# (SMuFL name, code point).  The order is the order of the enum, ALL and the table.
# The font names its glyphs by code point, so names are mapped here; every mapping is
# checked against the bounding box in the metadata, which differs between glyphs.
GLYPHS = [
    ("gClef", 0xE050),
    ("fClef", 0xE062),
    ("cClef", 0xE05C),
    ("gClef8vb", 0xE052),
    ("gClefChange", 0xE07A),
    ("fClefChange", 0xE07C),
    ("cClefChange", 0xE07B),
    ("noteheadDoubleWhole", 0xE0A0),
    ("noteheadWhole", 0xE0A2),
    ("noteheadHalf", 0xE0A3),
    ("noteheadBlack", 0xE0A4),
    ("flag8thUp", 0xE240),
    ("flag16thUp", 0xE242),
    ("flag32ndUp", 0xE244),
    ("flag64thUp", 0xE246),
    ("flag128thUp", 0xE248),
    ("flag8thDown", 0xE241),
    ("flag16thDown", 0xE243),
    ("flag32ndDown", 0xE245),
    ("flag64thDown", 0xE247),
    ("flag128thDown", 0xE249),
    ("restDoubleWhole", 0xE4E2),
    ("restWhole", 0xE4E3),
    ("restHalf", 0xE4E4),
    ("restQuarter", 0xE4E5),
    ("rest8th", 0xE4E6),
    ("rest16th", 0xE4E7),
    ("rest32nd", 0xE4E8),
    ("rest64th", 0xE4E9),
    ("rest128th", 0xE4EA),
    ("accidentalSharp", 0xE262),
    ("accidentalFlat", 0xE260),
    ("accidentalNatural", 0xE261),
    ("accidentalDoubleSharp", 0xE263),
    ("accidentalDoubleFlat", 0xE264),
    ("accidentalNaturalSharp", 0xE268),
    ("accidentalNaturalFlat", 0xE267),
    *[(f"timeSig{i}", 0xE080 + i) for i in range(10)],
    ("augmentationDot", 0xE1E7),
    ("repeatDot", 0xE044),
    *[(f"fingering{i}", 0xED10 + i) for i in range(5)],
    ("stringsThumbPosition", 0xE624),
]

# (Rust constant name, engravingDefaults key), in this order.
ENGRAVING = [
    ("STAFF_LINE_THICKNESS", "staffLineThickness"),
    ("STEM_THICKNESS", "stemThickness"),
    ("BEAM_THICKNESS", "beamThickness"),
    ("LEDGER_LINE_THICKNESS", "legerLineThickness"),
    ("LEDGER_LINE_EXTENSION", "legerLineExtension"),
    ("THIN_BARLINE_THICKNESS", "thinBarlineThickness"),
    ("THICK_BARLINE_THICKNESS", "thickBarlineThickness"),
    ("BARLINE_SEPARATION", "barlineSeparation"),
    ("THIN_THICK_BARLINE_SEPARATION", "thinThickBarlineSeparation"),
    ("REPEAT_DOT_SEPARATION", "repeatBarlineDotSeparation"),
    ("TIE_MIDPOINT_THICKNESS", "tieMidpointThickness"),
    ("TIE_ENDPOINT_THICKNESS", "tieEndpointThickness"),
    ("BRACKET_THICKNESS", "bracketThickness"),
]


def fail(message):
    sys.exit(f"extract_glyphs.py: {message}")


def read_verified(path, expected, what):
    data = Path(path).read_bytes()
    actual = hashlib.sha256(data).hexdigest()
    if actual != expected:
        fail(
            f"{what} {path}: SHA-256 is {actual}, expected {expected} "
            f"(Bravura {BRAVURA_VERSION}, {RELEASE_URL})"
        )
    return data


def num(value):
    text = f"{value:.{DECIMALS}f}"
    if text.startswith("-") and float(text) == 0.0:
        text = text[1:]
    return text


class StaffSpacePen(BasePen):
    """Collects an outline as ('M'|'L'|'C'|'Z', coordinates...) in staff spaces, y down."""

    def __init__(self, glyph_set, divisor):
        super().__init__(glyph_set)
        self.divisor = divisor
        self.cmds = []

    def _p(self, pt):
        return (pt[0] / self.divisor, -pt[1] / self.divisor)

    def _moveTo(self, pt):
        self.cmds.append(("M", *self._p(pt)))

    def _lineTo(self, pt):
        self.cmds.append(("L", *self._p(pt)))

    def _curveToOne(self, p1, p2, p3):
        self.cmds.append(("C", *self._p(p1), *self._p(p2), *self._p(p3)))

    def _qCurveToOne(self, q, p):
        # Raise to a cubic: c1 = p0 + 2/3 (q - p0), c2 = p + 2/3 (q - p).
        p0 = self._getCurrentPoint()
        c1 = (p0[0] + 2.0 * (q[0] - p0[0]) / 3.0, p0[1] + 2.0 * (q[1] - p0[1]) / 3.0)
        c2 = (p[0] + 2.0 * (q[0] - p[0]) / 3.0, p[1] + 2.0 * (q[1] - p[1]) / 3.0)
        self.cmds.append(("C", *self._p(c1), *self._p(c2), *self._p(p)))

    def _closePath(self):
        self.cmds.append(("Z",))

    def _endPath(self):
        # An open contour is filled as if closed.
        self.cmds.append(("Z",))


def variant_name(smufl):
    return smufl[0].upper() + smufl[1:]


def const_name(smufl):
    out = []
    for i, ch in enumerate(smufl):
        if i and ch.isupper() and not smufl[i - 1].isupper():
            out.append("_")
        out.append(ch.upper())
    return "".join(out)


def cmd_source(cmd):
    kind = cmd[0]
    if kind == "Z":
        return "Z"
    return f"{kind.lower()}({', '.join(num(v) for v in cmd[1:])})"


def extract(font_bytes, meta_bytes):
    font = TTFont(io.BytesIO(font_bytes))
    meta = json.loads(meta_bytes)

    if meta["fontName"] != "Bravura" or meta["fontVersion"] != float(BRAVURA_VERSION):
        fail(f"metadata is {meta['fontName']} {meta['fontVersion']}, expected Bravura {BRAVURA_VERSION}")
    upem = font["head"].unitsPerEm
    if upem % STAFF_SPACE_UNITS_DIVISOR:
        fail(f"unitsPerEm {upem} is not divisible by {STAFF_SPACE_UNITS_DIVISOR}")
    divisor = upem // STAFF_SPACE_UNITS_DIVISOR  # 250 for Bravura
    cmap = font.getBestCmap()
    glyph_set = font.getGlyphSet()

    names = [n for n, _ in GLYPHS]
    if len(set(names)) != len(names) or len({c for _, c in GLYPHS}) != len(GLYPHS):
        fail("duplicate glyph in GLYPHS")

    glyphs = []
    for smufl, codepoint in GLYPHS:
        if codepoint not in cmap:
            fail(f"{smufl}: U+{codepoint:04X} is not in the font")
        font_name = cmap[codepoint]
        box = meta["glyphBBoxes"].get(smufl)
        if box is None:
            fail(f"{smufl}: no glyphBBoxes entry in the metadata")

        pen = StaffSpacePen(glyph_set, divisor)
        glyph_set[font_name].draw(pen)
        if not pen.cmds:
            fail(f"{smufl}: empty outline")

        # Cross-check the name to code point mapping against the metadata's box.
        bounds_pen = BoundsPen(glyph_set)
        glyph_set[font_name].draw(bounds_pen)
        x0, y0, x1, y1 = (v / divisor for v in bounds_pen.bounds)
        (sw_x, sw_y), (ne_x, ne_y) = box["bBoxSW"], box["bBoxNE"]
        for got, want, what in ((x0, sw_x, "left"), (y0, sw_y, "bottom"), (x1, ne_x, "right"), (y1, ne_y, "top")):
            if abs(got - want) > BOUNDS_TOLERANCE:
                fail(f"{smufl}: outline {what} {got:.3f} differs from glyphBBoxes {want} (wrong code point?)")

        anchors = meta["glyphsWithAnchors"].get(smufl, {})
        glyphs.append(
            {
                "smufl": smufl,
                "variant": variant_name(smufl),
                "const": const_name(smufl),
                # y flips: the metadata's y is up.
                "bounds": (sw_x, -ne_y, ne_x - sw_x, ne_y - sw_y),
                "stem_up_se": anchors.get("stemUpSE"),
                "stem_down_nw": anchors.get("stemDownNW"),
                "cmds": pen.cmds,
            }
        )

    engraving = {}
    for const, key in ENGRAVING:
        engraving[const] = meta["engravingDefaults"][key]
    return glyphs, engraving


def render(glyphs, engraving):
    n = len(glyphs)
    out = []
    w = out.append
    w("// @generated by crates/hindsight-notation/tools/extract_glyphs.py, do not edit.\n")
    w(f"// Glyph outlines and metrics from Bravura {BRAVURA_VERSION} ({RELEASE_URL}).\n")
    w("// Bravura is licensed under the SIL Open Font License 1.1, see BRAVURA-OFL.txt.\n")
    w('// Copyright (c) 2015, Steinberg Media Technologies GmbH, with Reserved Font Name "Bravura".\n')
    w("//\n")
    w("// Units: staff spaces, y down, relative to the glyph origin.\n")
    w("\n")
    w("// Declare the module with `#[rustfmt::skip]`: the data lines are longer than rustfmt wants.\n")
    w("#![allow(dead_code, clippy::approx_constant)]\n")
    w("\n")
    w("use crate::geom::{PathCmd, Point, Rect};\n")
    w("\n")
    w(f'/// The Bravura release the table was generated from.\npub const BRAVURA_VERSION: &str = "{BRAVURA_VERSION}";\n')
    w("\n")
    w("/// A glyph of the table, named by its SMuFL name.\n")
    w("#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]\n")
    w("pub enum Glyph {\n")
    for g in glyphs:
        w(f"    {g['variant']},\n")
    w("}\n\n")
    w("/// Every glyph, in declaration order (the order of `GLYPHS`).\n")
    w(f"pub const ALL: [Glyph; {n}] = [\n")
    for g in glyphs:
        w(f"    Glyph::{g['variant']},\n")
    w("];\n\n")
    w("/// Data of one glyph.\n")
    w("#[derive(Clone, Copy, Debug)]\n")
    w("pub struct GlyphData {\n")
    w("    /// The SMuFL name.\n    pub name: &'static str,\n")
    w("    /// Bounding box (`glyphBBoxes`).\n    pub bounds: Rect,\n")
    w("    /// `stemUpSE` anchor, where the font has one.\n    pub stem_up_se: Option<Point>,\n")
    w("    /// `stemDownNW` anchor, where the font has one.\n    pub stem_down_nw: Option<Point>,\n")
    w("    /// Outline as path commands.\n    pub outline: &'static [PathCmd],\n")
    w("}\n\n")
    w("/// Data of every glyph, indexed by `Glyph as usize`.\n")
    w(f"pub static GLYPHS: [GlyphData; {n}] = [\n")
    for g in glyphs:
        x, y, width, height = g["bounds"]

        def anchor(a):
            return "None" if a is None else f"Some(pt({num(a[0])}, {num(-a[1])}))"

        w("    GlyphData {\n")
        w(f'        name: "{g["smufl"]}",\n')
        w(f"        bounds: Rect {{ x: {num(x)}, y: {num(y)}, width: {num(width)}, height: {num(height)} }},\n")
        w(f"        stem_up_se: {anchor(g['stem_up_se'])},\n")
        w(f"        stem_down_nw: {anchor(g['stem_down_nw'])},\n")
        w(f"        outline: &OUTLINE_{g['const']},\n")
        w("    },\n")
    w("];\n\n")
    w("/// Outline of `glyph`.\n")
    w("pub fn outline(glyph: Glyph) -> &'static [PathCmd] {\n    GLYPHS[glyph as usize].outline\n}\n\n")
    w("/// Bounding box of `glyph`.\n")
    w("pub fn bounds(glyph: Glyph) -> Rect {\n    GLYPHS[glyph as usize].bounds\n}\n\n")
    w("/// SMuFL name of `glyph`.\n")
    w("pub fn smufl_name(glyph: Glyph) -> &'static str {\n    GLYPHS[glyph as usize].name\n}\n\n")
    w("/// `stemUpSE` anchor of `glyph`, if any.\n")
    w("pub fn stem_up_se(glyph: Glyph) -> Option<Point> {\n    GLYPHS[glyph as usize].stem_up_se\n}\n\n")
    w("/// `stemDownNW` anchor of `glyph`, if any.\n")
    w("pub fn stem_down_nw(glyph: Glyph) -> Option<Point> {\n    GLYPHS[glyph as usize].stem_down_nw\n}\n\n")
    w("// Bravura `engravingDefaults`, in staff spaces.\n")
    for const, key in ENGRAVING:
        w(f"/// `{key}`.\npub const {const}: f32 = {num(engraving[const])};\n")
    w("\n")
    w("// Constructors for the outline statics below.\n")
    w("const Z: PathCmd = PathCmd::Close;\n")
    w("const fn pt(x: f32, y: f32) -> Point {\n    Point { x, y }\n}\n")
    w("const fn m(x: f32, y: f32) -> PathCmd {\n    PathCmd::MoveTo(pt(x, y))\n}\n")
    w("const fn l(x: f32, y: f32) -> PathCmd {\n    PathCmd::LineTo(pt(x, y))\n}\n")
    w("const fn c(x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) -> PathCmd {\n")
    w("    PathCmd::CubicTo(pt(x1, y1), pt(x2, y2), pt(x, y))\n}\n")
    for g in glyphs:
        cmds = g["cmds"]
        w(f"\n// {g['smufl']}\n")
        w(f"static OUTLINE_{g['const']}: [PathCmd; {len(cmds)}] = [\n")
        for cmd in cmds:
            w(f"    {cmd_source(cmd)},\n")
        w("];\n")
    return "".join(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--font", required=True, help=f"{FONT_FILE} of Bravura {BRAVURA_VERSION}")
    parser.add_argument("--metadata", required=True, help=f"{METADATA_FILE} of Bravura {BRAVURA_VERSION}")
    parser.add_argument(
        "--out",
        default=str(Path(__file__).resolve().parent.parent / "src" / "glyph" / "table.rs"),
        help="output file (default: ../src/glyph/table.rs next to this script)",
    )
    args = parser.parse_args()

    font_bytes = read_verified(args.font, FONT_SHA256, "font")
    meta_bytes = read_verified(args.metadata, METADATA_SHA256, "metadata")
    glyphs, engraving = extract(font_bytes, meta_bytes)
    text = render(glyphs, engraving)
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    with open(args.out, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print(f"wrote {args.out}: {len(glyphs)} glyphs, Bravura {BRAVURA_VERSION}", file=sys.stderr)


if __name__ == "__main__":
    main()

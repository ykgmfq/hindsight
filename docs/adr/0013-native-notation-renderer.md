# 0013. A native, GTK-free notation renderer with Bravura outlines and generic marks

- Status: Accepted
- Date: 2026-12-14
- Feature: 004-notation-renderer

## Context
The desktop app shows the cello part as notation and marks single notes on it (desktop FR-004, FR-016).
The marks are per note, so every drawn head must carry the engine's own note id, and a mark must never collide with fingerings, beams or ties.
The constitution allows no second process or scripting layer for this (ADR 0002).
The notation set is small: one staff, monophonic writing with occasional chords.

## Decision
The score is drawn by a library crate, `hindsight-notation`, that turns the engine's `Notation` into a display list and knows nothing of GTK.
The app paints the list.
The crate has no runtime dependency but `hindsight-core` (for the `Notation` types) and does no I/O, font loading or drawing.

- **Glyphs** are SMuFL outlines from Bravura (SIL OFL 1.1), extracted once by a build-time `uv` script into a checked-in table, with the licence text shipped alongside.
  The script reads a local copy of a pinned Bravura release and checks its SHA-256, so the same release always gives the same table.
  The font itself is not checked in.
- **Marks** are generic: shape, size tier, colour role and an optional label.
  The renderer places and draws them but never sees a report, cents or milliseconds (the app owns their meaning).
- **API** names follow the spec's terms (`LayoutRequest`, `NoteEntry`, `Mark`, `draw_marks`).
- **Marks avoid the notation by skyline.**
  Layout records the top and bottom outline of every system, built from the same shapes that are drawn.
  Marks sit a gap beyond it, and room for the largest marks is reserved from the notation alone, so drawing marks never moves a note.
- **Output is deterministic**, byte for byte, across platforms: no hash-map iteration in output, no `libm` functions (the one logarithm the spacing needs is computed from exactly rounded operations), fixed number formatting in the SVG writer.
- **Text** is drawn by the app inside frames the renderer reserves (ADR 0014).

## Alternatives considered
- **OpenSheetMusicDisplay in WebKitGTK**: it re-parses the MusicXML, its notes carry no MusicXML `id`, so marks would need a guessed mapping that breaks on tied and grace notes.
  It also adds a separate web process, a message channel and JavaScript glue.
- **Verovio**: the same second-parser and mapping problem, plus a C++ build dependency and SVG rendering through librsvg.
- **LilyPond or MuseScore as a subprocess**: a second process, and image output with no per-note hit regions.
- **Loading Bravura at runtime through Pango and fontconfig**: private font registration is fiddly in GTK 4, and shaping adds nothing for single glyphs.
  Outlines also take the widget's colour and scale on any display.
- **Layout in `hindsight-core` or in the app crate**: the first mixes presentation into the engine, the second needs GTK to build and test, and the boundary would hold by convention only.
- **The app draws marks at anchors given by the renderer**: geometry would be split across two crates, room would be guessed, and goldens would not show what the player sees.
- **A fixed band above and below each system, or bounding boxes, for marks**: marks would float far from low notes, and a sloped beam's box would push them out.
- **A types-only feature in `hindsight-core`**: avoids linking FFmpeg, but changes the engine, which this feature does not.
  It can be added later without touching this crate's API.
- **Parsing the font at runtime (`ttf-parser`), or another font such as Leland or Petaluma**: a dependency and an asset to ship; Bravura is the SMuFL reference font with the fullest metadata.
- **Checking the font in**: about 500 KB of binary the build never reads.
- **Rounding output to a coarse grid, or fixed-point arithmetic, for determinism**: rounding hides differences but a value near a boundary can still flip; fixed point is heavy.
- **PNG goldens**: they depend on the rasteriser version.
- **`kurbo`, `lyon` or `tiny-skia` at runtime**: the crate needs only cubic Béziers, flattening and bounds, a few dozen lines.
  `tiny-skia` is used only by the tests' overlap check, behind a feature.

## Consequences
- Every note entry carries the engine's note id, so marks need no matching step.
- The crate builds and tests without GTK, and CI needs no display.
- The crate links FFmpeg through `hindsight-core`; the app does anyway.
- The notation set is fixed: anything outside it (dynamics, slurs, lyrics) is not drawn, and adding it is new layout work.
- Goldens compare byte for byte; any drawing change shows as an SVG diff, reviewed in the commit.
  Re-blessing them needs a cellist review (`crates/hindsight-notation/tests/manual/cellist-review.md`).
- The overlap check rasterises items independently of the skyline code, so placement is not tested against itself.
- A layout change can move marks, so mark goldens are reviewed with it.

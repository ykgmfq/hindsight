# 0014. Text is drawn by the painter inside frames the renderer reserves

- Status: Accepted
- Date: 2026-12-14
- Feature: 004-notation-renderer

## Context
The notation carries a little text: measure numbers, ending numbers, tuplet numbers, string numerals and the jump labels the app passes in (already translated).
The renderer loads no fonts and does no I/O (ADR 0013), so it cannot measure text in the font the app will use.
Marks and notation must still never overlap, whatever font and script the painter ends up with.

## Decision
Every text item carries a frame, a rectangle the renderer reserved for it, plus its font size and alignment.
The painter draws the text in the system font, vertically centred in the frame, and shrinks it until it fits.
Overlap checks and mark placement treat the frame as the item's extent, never the text shape.

The renderer sizes the frame from an estimate, counted in Unicode scalar values so no shaping is needed:
0.6 em per character below U+0800, 1.0 em for all others (CJK and other wide scripts), plus 0.2 em, and 1.3 em of height.
The estimate is generous on purpose, so shrinking stays rare and slight.

Fingerings and the thumb sign are glyph outlines, not text.

## Alternatives considered
- **An estimated width and no frame**: a real font can be wider than the estimate and overlap neighbouring marks, so the no-overlap guarantee would depend on the painter's font.
- **Text drawn as outlines from a bundled font**: needs a text font covering the script of every translation of the jump labels, and a second font to ship and license.
- **Measuring text in the renderer through a font library**: breaks the no-I/O, no-font rule and ties the renderer to a toolkit.

## Consequences
- The no-overlap guarantee holds for any font, because it is a property of the frames.
- Painters must implement shrink-to-fit; a painter that does not can overflow its frame.
- The SVG export writes `<text>` centred in the frame and can outline the frames for debugging.
- Text can look smaller than its nominal size where the estimate was too small for a wide script.

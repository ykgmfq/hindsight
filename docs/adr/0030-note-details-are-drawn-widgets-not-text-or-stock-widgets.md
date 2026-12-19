# 0030. The note details are drawn by small widgets, not written as text or built from stock widgets

- Status: Accepted
- Date: 2026-12-19
- Feature: 002-desktop-app

## Context
The selected note's details must read at a glance (FR-038): the cents and the onset each on a scale with a target marker, and the match status as a symbol.
Direction must not rest on colour alone (FR-030), and the look must follow the system's light, dark and high-contrast styles.
The first design wrote symbols as characters (▲ ▼ ◀ ▶ ✓ ○ ◌) and note values as Unicode music symbols.

## Decision
`ScaleGauge` and `SymbolIcon` paint their shapes with the toolkit's snapshot, in the notation's palette hues, in a fixed width in `em` so they follow the text scale.
A gauge is a line with ticks, an end-stop at each end, a hollow ring fixed at the middle as the target and a filled disc as the note's value.
Direction is the disc's side of the target, and "on target" is a disc inside a ring, so neither relies on hue.
The widgets are presentation-only accessibles: the words live on the cell as its tooltip, accessible description and announced text, built by a pure module that knows nothing of widgets.
The marker sits at the shown, rounded figure, so marker, tooltip, announced text and the notation's mark tier always agree.

## Alternatives considered
- **Characters in labels**: the Unicode sixteenth and thirty-second note symbols are missing from many fonts and show as empty boxes, and ✓ ○ ◌ come from different fallback fonts and sit at different heights.
- **A bundled symbol font**: a second font to license and load for a handful of shapes.
- **Pre-rendered images**: cannot follow the style's hues or the text scale.
- **The stock `LevelBar` or `Scale`**: neither draws a fixed target ring and a value marker, and both bring their own focus and an accessible value that would announce a number the words already give.
- **Scales on the notation itself, in place of the triangles and chevrons**: a scale on every note would crowd the notation, so it keeps its marks.

## Consequences
- No system font and no new dependency is needed for the details.
- Every hue of the markers, the line, the ticks and the target must reach 3:1 contrast on the details' card background in each style, not only on the notation's background; a palette test checks it.
- The scale cannot show single cents apart (about a pixel each); the tooltip gives the exact amount.
- The exact amount is available by hover, keyboard focus and screen reader only, so a touch-only player has no exact figure in the details (see [0031](0031-note-details-show-the-selected-notes-playings.md)).

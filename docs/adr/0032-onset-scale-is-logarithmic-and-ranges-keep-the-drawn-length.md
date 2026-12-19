# 0032. The onset scale is logarithmic, and a range option changes only the outermost value

- Status: Accepted
- Date: 2026-12-19
- Feature: 002-desktop-app

## Context
The onset deviation is shown against the written music as a note fraction rounded to 1/32, 1/16, 1/8 or 1/4 note, and "on the beat" under 1/64 (FR-036).
The first scale was linear in note fraction, which crowded the small deviations that matter most against the target, with ticks at 12.5 %, 25 %, 50 % and 100 % of the half-width.
Players differ in how finely they want to read, but a range option must not change how long a scale is drawn, since the scale fills and breaks by width (see [0031](0031-note-details-show-the-selected-notes-playings.md)).

## Decision
- **The onset scale is logarithmic.**
  The target stands for 1/64 note or less.
  Each tick is one doubling and one equal step further out, so with `n` ticks per side the grid step with index `i` (1/32 is 0) sits at `(i + 1) / n`.
  The marker snaps to the tick of the rounded step, so it agrees with the tooltip, the chevron's tier on the notation and the announced text.
- **The cents scale stays linear**, with the marker at the whole-cent value.
- **Ranges are presets of the outermost value.**
  Two session settings in Preferences: cents narrow ±25, normal ±50 (default), wide ±100, with five ticks per side; onset narrow ±1/8 (three ticks) and normal ±1/4 (four ticks), with no wide option.
  The drawn length is the same for every option, so a narrower range spreads the ticks further apart.
- **Nothing else follows the range**: the rounding, the notation's mark tiers and the tooltips are independent of it, and a value past the outermost sits at the end-stop with its true amount in the tooltip.

## Alternatives considered
- **A linear onset scale**: crowds the small deviations and does not match how the figures are rounded.
- **One combined preset for both scales**: cannot give the onset scale two options and the cents scale three, and the two ranges are chosen by different habits.
- **A range that scales the drawn length**: makes the scale's width depend on a setting as well as on the pane, so the break before a scale ([0031](0031-note-details-show-the-selected-notes-playings.md)) would move with it.
- **A continuous, unsnapped onset marker**: it would disagree with the tooltip's rounded fraction, and in a pane clicked through quickly the position is read as a tick.

## Consequences
- The cut-offs, the tick counts and the spans are named presentation constants, adjustable from the usability test.
- Changing a range redraws every shown scale at once and changes nothing the engine reports.
- A new option means a new tick count in the gauge's data, not new drawing code.

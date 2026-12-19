# 0027. The take page is one view with a side panel

- Status: Accepted
- Date: 2026-12-18
- Feature: 002-desktop-app
- Supersedes: [0022](0022-notes-table-is-the-screen-reader-view-of-the-notation.md)

## Context
ADR 0022 gave every report a Notes table beside the notation and a Summary page, so the take page was three views and the player had to switch between them to read one take.
Players asked for a take that reads at a glance: the notation, the concert pitch, and a few plain figures (FR-034, FR-035).
The table duplicated the canvas's details, and a second path to the same values is what 0022's own consequences said had to be kept in step.

## Decision
- The take page is the notation with an `adw::OverlaySplitView` side panel on its start side, inside an `adw::BreakpointBin`.
  The panel holds three tiles (concert pitch, tempo, accuracy), a few small facts, an **About this analysis** button and the selected note's details.
- F9 and a header toggle hide the panel.
  Below 720 sp it starts hidden and opens over the notation.
  While it is hidden the header shows the concert pitch and one line under the notation shows the selected note's details.
- The Notes table and the Summary page are removed.
- The canvas stays the single focusable widget with its roving selection (arrows by note and system, Home and End).
  Selecting a note updates the details and calls `Accessible::announce` with the note's full text, as in 0022.
  That is now the only screen-reader route to exact deviations.

## Alternatives considered
- **Keep the Notes table behind a menu entry**: keeps the second path 0022 had to synchronise, for a view few players open.
- **One accessible child per note**, as 0022 deferred: still thousands of objects and unproven in Orca.
  Revisit only if the manual check below fails.
- **`NavigationSplitView` or `GtkPaned`**: the first hides the notation when narrow instead of overlaying it, the second does not adapt.

## Consequences
- One view, one path to each value; a test asserts the announced text.
- Whether Orca speaks each note's pitch, measure, beat, string, position, cents, milliseconds and status is a manual check recorded in `tests/manual/hig-review.md`, since nothing else now exposes them.
- All figures in the panel and in the header pass the ear-training gate like every other figure.

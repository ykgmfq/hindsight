# 0022. A Notes table, not per-note accessibles, is the screen-reader view of the notation

- Status: Superseded by [0027](0027-take-page-is-one-view-with-a-side-panel.md)
- Date: 2026-12-15
- Feature: 002-desktop-app

## Context
The score is one custom-drawn widget with thousands of glyphs, and each analysed note carries a deviation mark.
The exact deviation in cents and milliseconds must be available to screen-reader users (FR-016), and every function must work from the keyboard (FR-030).
GTK has no cheap way to expose thousands of drawn glyphs as separate accessible objects.

## Decision
The score canvas is a single focusable widget with a roving selection.
Left and Right move by note, Up and Down by system, Home and End to the first and last note, and a click selects the note under the pointer.

The selected note's pitch, measure, beat, string, position, cents, milliseconds and status appear in a details panel built from labelled libadwaita rows, and are announced with `Accessible::announce`.

Every report also has a **Notes** view: a `GtkColumnView` table of every analysed note with the same values.
It is the complete screen-reader equivalent of the canvas, and its selection and the canvas selection stay in step.

## Alternatives considered
- **One accessible child per note**, through custom `GtkAccessible` implementations (possible since GTK 4.10): thousands of objects for a 3,000-note score, and an unproven experience in Orca.
  It stays open as a later improvement if the table proves insufficient.

## Consequences
- Screen-reader users read deviations from a table, which screen readers handle well, and the canvas needs no per-glyph accessibility tree.
- Two views must show the same values, so the details panel and the table read the same report entries, and a test asserts the announced text.
- Whether Orca reads the table well is a manual check; it cannot be automated.

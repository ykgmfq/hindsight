# 0031. The note details show only the selected note's playings, with no text beside the scales

- Status: Accepted
- Date: 2026-12-19
- Feature: 002-desktop-app

## Context
A player clicks or arrows through the notes of a take, reading each one's details.
A note can have been played several times, and every playing must be listed (FR-016).
Figures written beside the scales change width with every note ("+17", "-3") and make the details jump.

## Decision
- **Slots built once per take.**
  The details host is built once, with as many playing slots as the most playings any note of the take has (at least 1).
  Selecting a note fills the slots of its playings and hides the others, so the details are as large as the playings they show.
  The tiles above and the notation do not move.
- **The empty state** ("Select a note to see how it was played") is a label in the same host, shown when no note is selected.
- **A missing value keeps its row** and shows a dash.
- **No text beside the scales.**
  The exact amount is only the cell's tooltip (hover and keyboard focus), its accessible description and the announced text; the milliseconds switch adds to those and changes nothing visible.
- **A scale never shrinks.**
  In the open panel it fills the width of its row; in a narrow pane the label and the status word move to the next line first, and where the break falls depends only on the width, so it is the same for every note.
- **The one-line version under the notation** (panel hidden) shows the same cells in small form and wraps onto a second row where it must, so no scale is dropped.

## Alternatives considered
- **A fixed pane height with blank rows for unused slots, capped and scrolling beyond the cap**: designed first and not kept, because blank rows waste space in the common take and the player prefers details that are as large as what they show.
- **One playing at a time with a pass switcher**: loses the side-by-side comparison of repeats.
- **A popover for the details**: an extra step for something meant to be read at a glance.
- **A figure beside each scale, or one line of exact figures above the playings**: more text on a pane meant to be read by shape, or a second place to read the same value.
- **Squeezing the scale in a narrow pane**: the marker's place is the amount, so a shortened scale misleads.

## Consequences
- The height of the details follows the selected note; the tiles and the notation keep their place.
- A new report (Analyse Again) builds a new host, so the slot count follows the report.
- Hidden slots carry no figure, tooltip or words, so the ear-training gate has nothing new to cover.
- A touch-only player has no exact figure in the details, since the amount is in the tooltip and the screen-reader text.

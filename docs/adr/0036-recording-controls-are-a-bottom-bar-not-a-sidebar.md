# 0036. Recording controls are a bottom bar, not a sidebar

- Status: Accepted
- Date: 2026-12-20
- Feature: 002-desktop-app

## Context
While a recording runs the player reads the score and plays, and must not be shown anything derived from the performance (Principle I).
The app needs somewhere to put the word "Recording", the elapsed time, **Stop** and **Discard**.
The take page already has a start-side panel ([0027](0027-take-page-is-one-view-with-a-side-panel.md)), so a second panel for the recording was an obvious thing to reach for.

## Decision
In a wide window the controls sit in a bar along the bottom edge of the Score view, under the notation, which stays where it is.
In a narrow window the bar gives way to a recording page that replaces the score and shows only the elapsed time and the same controls.
The narrow case switches at the same width as the view switcher moving to the bottom, so the app has one narrow breakpoint.
While a recording runs every other function is insensitive, not hidden.

## Alternatives considered
- **A start-side panel on the Score view**: the GNOME Human Interface Guidelines use a sidebar for navigation or related content, not for the controls of a mode.

## Consequences
- The notation does not move when recording starts or ends, so the player keeps their place.
- A recording is controlled from one place in both layouts, and nothing in the bar can carry a level, waveform or pitch.
- A future change that wants a sidebar for recording must first change the HIG reasoning above.

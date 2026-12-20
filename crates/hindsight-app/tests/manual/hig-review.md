# Manual review checklist: GNOME HIG, Orca and the deviation-mark usability test

Run these against a release build (`cargo run --release -p hindsight-app`).
Each item passes or is recorded as a finding.
SC-011 is met when the HIG review ends with no open findings.

## 1. HIG review (SC-011, FR-028)

Reviewer: ____  Date: ____  Build: ____  GNOME / libadwaita: ____

### Window structure
- [ ] The window is an `AdwApplicationWindow` with an `AdwHeaderBar` on each pane, and no custom title bar.
- [ ] The primary menu holds only Preferences, Keyboard Shortcuts and About.
- [ ] Each header bar holds the actions of its own pane (Open Score…, Add Takes…, Analyse Again).
- [ ] The empty state is an `AdwStatusPage` with one suggested action.
- [ ] Titles and button labels use header capitalisation, and labels that open a dialog or chooser end in an ellipsis.

### Navigation
- [ ] There is no list of scores: the score page fills the window, and a take opens as a pushed page with a back button.
- [ ] The score page's view switcher shows in the header when wide and in the bottom bar when narrow.
- [ ] Back, Escape and the window's close button behave as in other GNOME apps, and no function is reachable only by a gesture.

### Dialogs
- [ ] Every dialog is an `AdwAlertDialog` or `AdwPreferencesDialog`, with a default and a cancel response.
- [ ] Preferences holds the ear-training switch and the milliseconds switch, both reachable with no score loaded.
- [ ] Destructive responses (Quit) are marked destructive and are not the default.
- [ ] Dialog titles and body text are plain sentences, with no technical terms or engine codes.
- [ ] Errors name the file and the problem, and say whether anything was added.
- [ ] Toasts and banners carry only information that is safe to miss, and nothing the player must act on disappears by itself.

### File choosers
- [ ] Choosers are `GtkFileDialog` and so portal-aware, with the filters named in the spec.
- [ ] Takes allow multiple selection, and scores allow one file.
- [ ] No path or file name is typed into the app.

### Adaptive layout (FR-029, SC-012)
- [ ] At 360 px wide, every function is reachable, nothing is clipped, and only the score canvas scrolls sideways.
- [ ] The score page's switcher moves to the bottom bar when narrow.
- [ ] At the system's largest text scale, labels wrap or truncate with a tooltip, and no control overlaps.
- [ ] Tables and banners reflow rather than scroll.

### Take page side panel (FR-034, FR-035, FR-029)
- [ ] The notation fills the page, and the panel sits on its start side with the three tiles above the selected note's details.
- [ ] The concert pitch is the first tile, larger than the others, and is visible without scrolling or selecting anything.
- [ ] F9 and the header toggle show and hide the panel, and both stay in step.
- [ ] While the panel is hidden, the header shows "A4 ≈ … Hz" and one line under the notation shows the selected note's details.
- [ ] Below 720 sp the panel starts hidden and opens over the notation, and Escape or the toggle closes it.
- [ ] At 360 px the notation and every function stay usable with the panel open or closed.
- [ ] No tile carries its meaning by colour alone: each has a word or figure and a phrase, and each is labelled for screen readers.
- [ ] **About this analysis** opens a dialog with the versions, the comparison and the earlier reports.
- [ ] With ear training on and the take unrated, neither the panel nor the header shows any figure.

### Keyboard (FR-030)
- [ ] Every function can be done with the keyboard alone, using the shortcuts in the spec.
- [ ] Tab and Shift+Tab visit every control in reading order, and focus is always visible.
- [ ] No keyboard trap, in the canvas or any dialog.
- [ ] Ctrl+? shows a shortcuts window that lists every shortcut.
- [ ] Escape closes dialogs and clears the canvas selection.

### Accessibility
- [ ] Every control has an accessible name, and icon-only buttons have a tooltip and a label.
- [ ] State changes (analysis stage, take state, selected note) are announced.
- [ ] Meaning is never carried by colour alone: sharp and flat differ by shape, early and late by shape and side.
- [ ] Marks and text keep a contrast of at least 3:1 in the light, dark and high-contrast styles.
- [ ] Animations stop when the system disables them.

### Style
- [ ] The app follows the system light, dark and high-contrast styles and the accent colour, and a change applies at once.
- [ ] It uses only libadwaita's standard widgets and style classes, with no custom CSS that overrides the theme.
- [ ] Spacing, icon names and symbolic icons follow the HIG, and no icon is a bitmap.
- [ ] The score canvas takes its ink and accent from the style, and not from fixed colours.

### Findings
| # | Area | Finding | Status |
|---|---|---|---|
| | | | |

## 2. Orca check of announced note details (FR-016, FR-030)

Run with Orca on, on an analysed take.
The canvas selection is the only route to exact deviations, so this check must pass (ADR 0027).

- [ ] Opening the take page announces the notation and the panel's tiles, concert pitch first.
- [ ] On the canvas, ← and → announce each note's pitch, measure, beat, string, position, cents, onset as a fraction of a note ("1/16 note late") and status in one reading, with no milliseconds.
- [ ] ↑ and ↓ move by system, and Home and End go to the first and last note, each announced.
- [ ] The cents are announced with their sign and unit, and the onset with its direction ("early" or "late", none for "on the beat"); both match the details in the panel to the whole cent and the same fraction.
- [ ] With *Show milliseconds beside note fractions* switched on in Preferences, the next announcement ends with the milliseconds (for example "+20 ms", in steps of 10), and with it off the milliseconds are gone again.
- [ ] With the panel hidden, the announcement and the line under the notation are the same text.
- [ ] Notes are read in the order of the score.
- [ ] With ear training on and the take unrated, nothing announces a figure, a mark or an outcome.

## 3. Usability test of the deviation marks (SC-008)

Target: at least 9 of 10 players answer all four questions correctly, without help.

### Setup
- Ten players who read cello notation, none of whom has seen the marks before.
- One analysed take whose report holds at least eight notes spread over the four size tiers, in all four directions (sharp, flat, early, late).
- Ear training off.
- The player gets no legend and no explanation beyond the task text below.

### Script
1. Read the player this text: "The marks show how this take differed from the score. I will name a note. Find it, and tell me whether it was sharp or flat, and early or late."
2. Name each of four notes by measure and beat, and start a timer.
3. The player may select a note and read the details panel.
4. Record for each note whether the player found it, said sharp or flat correctly, and said early or late correctly.
5. A player passes if all four notes are answered correctly with no help from you.
6. Note any hesitation, wrong guess and remark about size.

### Record
| Player | Note 1 | Note 2 | Note 3 | Note 4 | Pass | Remarks |
|---|---|---|---|---|---|---|
| 1 | | | | | | |
| 2 | | | | | | |
| 3 | | | | | | |
| 4 | | | | | | |
| 5 | | | | | | |
| 6 | | | | | | |
| 7 | | | | | | |
| 8 | | | | | | |
| 9 | | | | | | |
| 10 | | | | | | |

Passes: ___ of 10.

### Tuning
If fewer than 9 pass, change the tier cut-offs (`ON_THE_BEAT`, `GRID`, `OVER`) in `crates/hindsight-app/src/present/onset.rs`, or the mark shapes, and repeat with new players.
Record the final cut-offs in the spec (`specs/002-desktop-app/spec.md`, Deviation marks).

## 4. Full-screen score on a real desktop (FR-037)

The headless test compositor cannot show these.
Run on GNOME with the fixture score `suite_prelude.musicxml` (several pages at the window size), and check each item below.

- [ ] F11 and the **Full Screen** header button fill the screen with one page and a one-line status (title, review status, "Page n of m"); nothing else is on screen, and the page does not move by itself over a minute.
- [ ] The page keys, the click zones and a touch tap all turn the page, and the first and last pages stop quietly.
- [ ] The compositor's own full-screen key ends the mode, and leaving by Escape or F11 restores the window as it was.
- [ ] While the mode is on, `gnome-session-inhibit --list` shows an idle inhibitor (GNOME lists it as `mutter: idle-inhibit`, because GTK asks the compositor over Wayland, so it does not name Hindsight; close other apps that hold one, such as a playing video), and after leaving the list is empty.
- [ ] A foot pedal or page turner that sends Page Down, Page Up or arrow keys turns the pages.
- [ ] With Orca on, entering and each turn announce "Page n of m", and nothing else on the page is read.
- [X] In the Flatpak build the same idle hold appears (checked 2026-12-19 on GNOME: one idle inhibitor while fullscreen, none after leaving; the Wayland socket is enough, so the manifest needs no new permission; record the result for [006-delivery](../../../../specs/006-delivery/spec.md)).
- [ ] At 360 px wide the header has no Full Screen button and F11 still works.

## 5. Symbols in the note details (FR-038, FR-039)

The headless test compositor cannot show these.
Run on an analysed take with a flat or sharp note, an early or late note, a wrong-pitch note and a missed note, and check each item below.

- [ ] Hovering a figure in the details shows its words as a tooltip ("17 cents flat", "1/16 note early", "Wrong pitch"), and so does pressing Tab until the figure has focus.
- [ ] Orca reads the words of each figure and not the scales or the names of the symbols (no "scale", "triangle", "chevron", "dot" or "ring"), in the panel and in the line under the notation; blank slots are not read and take no focus.
- [ ] The status symbols are legible and keep their colours in the light, dark and high-contrast styles, on the panel's rows and under the notation. No text stands beside a scale.
- [ ] The scales (cents and onset) show the line, the ticks, the hollow target ring in the middle and the filled value marker in the light, dark and high-contrast styles; the target ring and the ticks stay visible, and a marker on the target reads as a filled ring.
- [ ] The scales and the symbols follow the text scale (try 150 % and 200 %), and no row is cut off; at the largest scale the target ring and the marker still tell apart.
- [ ] At 360 px wide the line under the notation shows both small scales, wrapping onto a second row rather than dropping one or reaching past the window.
- [ ] A value past an end of the range in use (cents beyond the span, an onset past 1/8 note on the narrow range or past 1/4 note on the normal one) puts the marker on that end with the heavier end-stop, and the tooltip keeps the true amount.
- [ ] Clicking quickly through notes at a real frame rate moves nothing but the details area: the tiles and the notation keep their place, and the details show one block per playing of the selected note, whether it was played once, several times or missed, and the prompt with nothing selected.
- [ ] Resizing the window by hand from wide to 360 px moves the label and the status word onto the next line before any scale is shortened, and the break falls at the same width for every note.
- [ ] The three cents ranges (narrow, normal, wide) and the two onset ranges (narrow, normal) in Preferences change only the tick spacing; the scales keep their length and stay readable at a large text scale and in the dark and high-contrast styles.
- [ ] With the milliseconds switch on, the tooltip of an onset on keyboard focus reads the fraction and the milliseconds, and nothing visible changes size.
- [ ] A note played twice shows a pair of scales for each playing.
- [ ] They show with no Bravura or music font installed on the system.
- [ ] No figure carries a decimal: cents are whole, milliseconds are in steps of ten and percentages are whole, in the details, the Overview, the About dialog's comparison and the Score page's progress.
- [ ] Touch only: a tooltip needs hover or focus, so a touch-only player does not see the words of a direction symbol; the status keeps its word. Note any trouble reading the symbols without the tooltip for the usability test (SC-008).

## 6. Recording on a real desktop (FR-040, FR-003)

The headless test compositor has no audio input and cannot drive the save chooser.
Run on GNOME with a real input and the fixture score `scale_g_major.musicxml`, and check each item below.

- [ ] **Record** in the header, then play a few notes: the bar shows "Recording", the elapsed time, the limit, **Stop** and **Discard**, and no meter, level, waveform, pitch or cursor appears.
- [ ] **Stop** opens the system save chooser with a name made from the score's title and the time and an `.opus` filter; after saving, the Takes view shows the file as a take and its report reads as for a chosen file.
- [ ] At 360 px wide, while recording, the page shows only the elapsed time, **Stop** and **Discard**, and **Stop** works by keyboard.
- [ ] With Orca on, the start and the stop are announced (not every second), and **Stop** and **Discard** are reachable by Tab.
- [ ] Disable or unplug the input mid-recording: the app says so and offers what was captured for saving.
- [ ] Cancelling the chooser asks "Discard this recording?"; **Keep** returns to the chooser.
- [ ] Quitting while recording names the recording as lost, and Cancel leaves it running.

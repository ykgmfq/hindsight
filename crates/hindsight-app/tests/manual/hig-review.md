# Manual review checklist: GNOME HIG, Orca and the deviation-mark usability test

Run these against a release build (`cargo run --release -p hindsight-app`) with the scenarios of [quickstart.md](../../../../specs/002-desktop-app/quickstart.md) section 3.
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
- [ ] The sidebar and content follow the split-view pattern, and a take opens as a pushed page with a back button.
- [ ] The view switcher shows in the header when wide and in the bottom bar when narrow.
- [ ] Back, Escape and the window's close button behave as in other GNOME apps, and no function is reachable only by a gesture.

### Dialogs
- [ ] Every dialog is an `AdwAlertDialog` or `AdwPreferencesDialog`, with a default and a cancel response.
- [ ] Destructive responses (Quit) are marked destructive and are not the default.
- [ ] Dialog titles and body text are plain sentences, with no technical terms or engine codes.
- [ ] Errors name the file and the problem, and say whether anything was added.
- [ ] Toasts and banners carry only information that is safe to miss, and nothing the player must act on disappears by itself.

### File choosers
- [ ] Choosers are `GtkFileDialog` and so portal-aware, with the filters named in the contract.
- [ ] Takes allow multiple selection, and scores allow one file.
- [ ] No path or file name is typed into the app.

### Adaptive layout (FR-029, SC-012)
- [ ] At 360 px wide, every function is reachable, nothing is clipped, and only the score canvas scrolls sideways.
- [ ] The split view collapses below 600 sp, and the switcher moves to the bottom bar.
- [ ] At the system's largest text scale, labels wrap or truncate with a tooltip, and no control overlaps.
- [ ] Tables and banners reflow rather than scroll.

### Keyboard (FR-030)
- [ ] Every function can be done with the keyboard alone, using the shortcuts in the contract.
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

## 2. Orca check of the Notes table (FR-030)

Run with Orca on, in the Notation and Notes views of an analysed take.

- [ ] Opening the Notes view announces the table and its column headers.
- [ ] Moving by row announces measure, note, cents, ms and status in one reading.
- [ ] The cents and ms values are announced with their sign and unit, and match the details panel to ±0.1 cent and ±1 ms.
- [ ] The row order is the order in the score.
- [ ] On the canvas, ← and → announce each note's pitch, measure, beat, and deviations.
- [ ] Selecting a row and selecting the same note on the canvas give the same announcement.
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
If fewer than 9 pass, change the tier cut-offs in `crates/hindsight-app/src/present/marks.rs` (initial 5, 15, 30 cents and 20, 50, 100 ms), or the mark shapes, and repeat with new players.
Record the final cut-offs in the contract (`contracts/ui.md`, Deviation marks) and in research R6.

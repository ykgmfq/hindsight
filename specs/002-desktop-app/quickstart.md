# Quickstart: validating the revision

Build and run only in the devcontainer or Flatpak (project rule). In the devcontainer, `cargo`, `python` and `pip` come from the environment on `PATH`.

## 1. Automated checks

```text
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace            # includes tests/present/glance.rs, tests/marks.rs, tests/gate.rs
cargo test -p hindsight-app --test ui   # private headless compositor (ADR 0024)
tools/update-pot.sh && git diff --exit-code po/hindsight-app.pot
```

Expected: all green, including `tests/present/onset.rs`, `tests/present/pages.rs` and `tests/ui/fullscreen.rs`; this feature adds no engine change, so the public-API snapshot of `hindsight-core` matches the one on main.

## 2. One loaded score (FR-033, FR-009, SC-014)

Launch the app with the fixture score in `crates/hindsight-core/tests/fixtures` (as the UI walkthrough test does).

1. With no score: the empty state offers **Open Score…** (no engine is running yet). Open the fixture. Its page appears; there is no list of scores anywhere.
2. Open the same file again: the app says it is already loaded and nothing changes.
3. Add a take and let it analyse. Open a second, different score: the **Replace Score?** dialog names the take, rating and report counts. **Cancel**: everything is as before.
4. Repeat and choose **Replace**: the new score is shown, the old take is gone, and reopening the first file shows it with no takes.
5. Open a file that is not MusicXML while a score with takes is loaded: the error appears and the loaded score and its take are untouched.
6. With an analysis running, replace: the dialog says it will stop, and no result of it shows afterwards.

## 3. Take page (FR-034, FR-035, SC-013, SC-015)

1. Open an analysed take. The notation fills the page; the side panel is on the left with three tiles, the first reading "A4 ≈ … Hz", then the small print, **About this analysis**, and "Select a note to see its exact figures".
2. Select a note by click and by arrow keys: its figures appear below the tiles; the tiles and the notation do not move.
3. Press **F9** and use the header toggle: the panel hides, the header shows "A4 ≈ … Hz", and selecting a note shows its details in one line under the notation.
4. Narrow the window below about 720 px: the panel starts hidden and opens over the notation. At 360 px the notation and all functions stay usable.
5. Open **About this analysis**: versions, comparison and earlier reports are there. Press **Analyse Again** (Ctrl+R): a one-sentence comparison appears under the tiles.
6. Open a low-confidence take (the fixture with a different piece): only the status, reason and concert pitch show, no marks.
7. Switch ear training on, add a take: neither the panel nor the header shows any figure until it is rated.
8. Confirm there is no Notes view and that Alt+1 to Alt+3 switch views only on the score page.

## 3a. Onset as a note fraction (FR-036, SC-008)

1. Select a note with a clear timing error: the details read the figure as a scale with its marker left of the target and a sixteenth-note symbol, not milliseconds, and its tooltip reads "1/16 note early", and the notation's chevron size matches the tier in the [onset contract](contracts/onset-presentation.md).
2. A note within 1/64 note reads "on the beat" and its chevron is the smallest.
3. Open Preferences and switch on the milliseconds: every shown note gains the byline (to the nearest 10 ms, for example "20 ms") at once, and so does the announced text. Switch it off: they go.
4. In the Overview each group's rhythm line shows the mean as a fraction with direction and the spread as "±…", with the milliseconds as a byline only while the switch is on.
5. With ear training on and a take unrated, neither the fraction nor the byline shows.

## 3c. Scales, symbols and restrained numbers (FR-038, FR-039)

1. Select a note played flat, early and with the wrong pitch (the fixture take has one). The details show the cents as a scale with the marker left of the target and a signed whole number, the onset as a scale with the marker left of the target and a note symbol, and the status as a ring with the word "Wrong pitch". Each scale has a ring at the middle, ticks and no labels; the cents ticks are every 10 cents and the onset ticks are at 1/32, 1/16, 1/8 and 1/4. No "early", "flat" or "about" is written, and no figure has a decimal. The notation's triangles and chevrons are as before.
2. Hover each cents and onset cell (scale and figure): the tooltip reads "17 cents flat" and "1/16 note early". Press Tab until a cell has focus: the same tooltip shows. With Orca on, the note's selection announces the words ("17 cents flat", "1/16 note early", "Wrong pitch") and no names of scales, markers or symbols.
3. Select a note within 1/64 note and under half a cent: both scales have the marker inside the target ring, the cents read "0" without a sign, the onset has no note symbol, and the tooltips read "on the beat" and "0 cents".
4. Select a note over 1/4 note late: the onset scale has its marker on the right end with the end-stop drawn heavier, followed by ">" and a quarter note, and a cents figure past ±50 does the same on its scale with the true number beside it; the tooltip reads "over 1/4 note late".
5. Hide the side panel (F9): the one-line version under the notation shows the same cells with both scales in small form, and at 360 px and a large text scale the line wraps onto a second row without dropping a scale. Select a note played twice: each playing has its own pair of scales. Switch the system to dark and to high contrast: the markers take the notation's hues, and the line, ticks and target stay readable on the details' background.
6. Open the Overview and **About this analysis**: cents, tuning offset and percentages have no decimals, and the Overview's rhythm lines keep the written fractions. Run a take on a machine without the Bravura font installed: the note symbols still show (they are drawn).

## 3b. Full-screen score (FR-037)

1. Open the fixture score with enough measures to need several pages at the window size. Scroll the Score view down so that a later system is at the top. The header offers **Full Screen**; on the Takes and Overview views it is not shown, and F11 does nothing there or on a Take page.
2. Press **F11**: the window fills the screen and shows one page, which holds the system that was at the top. At the bottom edge a quiet line reads the title, the review status and "Page n of m", and nothing else is on screen: no header, no marks, no selection.
3. Turn with → Page Down Space, back with ← Page Up, jump with Home and End; click or tap the right part and the left part of the screen. On the first and last pages the matching turn does nothing. Leave the pointer and the keys alone for a minute: the page does not move.
4. Try Ctrl+O, Ctrl+Shift+O, Ctrl+, F10 and Alt+2: nothing opens. Ctrl+Q still asks as before when takes exist.
5. Open a score marked `unreviewed`, then `checked` (use the review dialog before entering): the status line shows each wording.
6. Change the window size (leave full screen first, resize, enter again) or raise the system's text scale: the page shown is the one that holds the measure that was at its top.
7. Leave with **Escape**, with F11 and with the compositor's own full-screen key: the Score view is back, scrolled to the system that holds the first measure of the page last read, and the window is as it was before (not fullscreen, unless it was).
8. While in the mode, check that the screen does not blank (`gnome-session-inhibit --list` names the app), and that it is released after leaving.
9. With Orca on: entering and each turn announce "Page n of m".

## 4. Manual checks (cannot be automated)

With Orca on: select notes with the arrow keys and confirm each note's pitch, measure, beat, string, position, cents, milliseconds and status are spoken (now the only route to exact deviations, FR-016). Record the result in `tests/manual/hig-review.md`, with the HIG review of the new panel (SC-011). Add: a real full-screen run on GNOME (steps 2 to 8 of section 3b, which the headless compositor cannot show), the idle hold, and a foot pedal or page turner that sends keys.

## 5. Usability checks (SC-013, SC-015)

Ten players look at an analysed take for 10 seconds: at least 9 name the concert pitch and say whether the tempo rushed or dragged, and at least 9 say what the marks are measured against. Adjust `STEADY_DRIFT_PERCENT` and the tile phrases from the result.

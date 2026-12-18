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

Expected: all green, including `tests/present/onset.rs`; this feature adds no engine change, so the public-API snapshot of `hindsight-core` matches the one on main.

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

1. Select a note with a clear timing error: the details read the figure as a fraction ("about 1/16 note late"), not milliseconds, and the chevron's size matches the tier in the [onset contract](contracts/onset-presentation.md).
2. A note within 1/64 note reads "on the beat" and its chevron is the smallest.
3. Open Preferences and switch on the milliseconds: every shown note gains the "18 ms" byline at once, and so does the announced text. Switch it off: they go.
4. In the Overview each group's rhythm line shows the mean as a fraction with direction and the spread as "±…", with the milliseconds as a byline only while the switch is on.
5. With ear training on and a take unrated, neither the fraction nor the byline shows.

## 4. Manual checks (cannot be automated)

With Orca on: select notes with the arrow keys and confirm each note's pitch, measure, beat, string, position, cents, milliseconds and status are spoken (now the only route to exact deviations, FR-016). Record the result in `tests/manual/hig-review.md`, with the HIG review of the new panel (SC-011).

## 5. Usability checks (SC-013, SC-015)

Ten players look at an analysed take for 10 seconds: at least 9 name the concert pitch and say whether the tempo rushed or dragged, and at least 9 say what the marks are measured against. Adjust `STEADY_DRIFT_PERCENT` and the tile phrases from the result.

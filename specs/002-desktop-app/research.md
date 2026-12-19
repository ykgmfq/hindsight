# Research: one loaded score and a glanceable take page

All unknowns from the plan's Technical Context are settled here. Nothing is left open.

## R1. How a score is replaced

**Decision**: **An engine lives exactly as long as its score.** Every open creates a new `Engine` (same configuration, ear-training setting taken from the session) and imports the file into it as a **staged** score. When the import succeeds and the player confirms (a confirmation is needed only when the loaded score has takes), `Session::commit_staged` makes the staged engine the loaded one, shuts the old engine down and clears every session cache (score, notation, report history, attach queue, media failures, polling). The session holds no engine while no score is loaded, so the empty state has no worker thread and no work directory, and closing the window shuts down the one live engine.

**Rationale**:
- The engine has no delete operation, and the engine is in-memory by design (ADR 0008). Hiding a replaced score in the app is not safe: `aggregate_report` for the new score would not see the old takes, but reopening the same file would return `DuplicateScore` and bring the old takes back, which contradicts FR-033 and the "lost for good" assumption.
- One path for every open, with no special case for "the first score".
- Swapping engines gives the spec's behaviour for free: a failed or cancelled open leaves the loaded engine untouched (FR-033), the old running analysis is cancelled by `Engine::shutdown`, stored copies of recordings are deleted with the old work directory, and reopening a file starts that score afresh.
- Staging also makes "already loaded" (FR-009) a plain comparison of the staged score's `source.sha256` with the loaded one's, so the engine's duplicate and name-clash paths are no longer needed in the app.
- No engine API change, so the public-API snapshot test, the schema and the CLI stay as they are.

**Alternatives considered**:
- *Add `Engine::remove_score`.* Correct and small in the store, but it is an API change (version, contract, schema, CLI parity, snapshot test) for a GUI-only convenience, and it must also cancel a running analysis of a removed take. The spec says an engine change needed by the app is a separate feature.
- *Hide the old score in the app.* Rejected: leaks through duplicate import and the overall report, as above.
- *Restart the same engine in place.* Not possible; `Engine::shutdown` is final.

**Consequences**:
- The decision is recorded as ADR 0028 (an engine lives exactly as long as its score), beside ADR 0008, which it refines.
- `Session.engine` becomes part of a `Loaded { engine, summary }` slot. `engine()` returns `Result<Engine>` (a clone of the `Arc` handle, or an error "no score loaded"). About 30 call sites in `src` and about 60 in tests change mechanically from `.engine` to `.engine()?` or an equivalent. Pages exist only while a score is loaded, so their call sites cannot meet the error in practice.
- Tasks that started on the old engine (attaching media, polling) must not report into the new one. The session carries a **generation** counter; async tasks capture it and drop their result if it changed.
- The ear-training setting belongs to the player, not to a score, so the **session** owns it. `set_ear_training` stores it and writes it to the loaded engine, if any; every new engine is created with it. The Preferences dialog (today built over an `&Engine`) and the gate read it from the session, so it works with no score loaded and survives a replacement.

## R2. The side panel widget and its narrow behaviour

**Decision**: `adw::OverlaySplitView` with `sidebar-position: start`, wrapped in an `adw::BreakpointBin` whose breakpoint (`max-width: 720sp`) sets `collapsed` on the split view and hides the sidebar. A `gtk::ToggleButton` in the take page's header bar is bound to `show-sidebar`; **F9** is a page-scoped action toggling the same property. The sidebar width follows libadwaita's defaults (about 30%, 240 to 360 px).

**Rationale**: this is the pattern GNOME's own document viewer uses and what FR-028 asks for. `OverlaySplitView` already does "beside when wide, over the notation when narrow", so FR-029 needs no custom layout code. `BreakpointBin` is used because the take page is pushed onto a navigation view at run time and a window-level breakpoint cannot name a widget that does not exist yet.

**Alternatives considered**:
- *`NavigationSplitView`* (what the removed score sidebar used): collapsing turns the sidebar into a separate navigation page, which hides the notation instead of overlaying it.
- *`gtk::Paned`*: no adaptive behaviour, not HIG.
- *Stacking above and below the notation* (an earlier draft): rejected by the player in favour of the panel on the left.

## R3. The inferred concert pitch

**Decision**: `a4_hz = 440 · 2^(tuning_offset_cents / 1200)`, rounded to the nearest whole Hz and shown as "A4 ≈ 436 Hz". The engine documents the offset as "the player's A relative to A4 = 440 Hz", so a positive offset is sharp and the formula needs no sign handling. No comparison to 440 appears in the text, as requested.

**Rationale**: the engine already gives the offset (within 3 cents of ground truth on fixtures, engine spec SC), and 3 cents is under 1 Hz at A4, so whole Hz is within the engine's own accuracy. The conversion is presentation only and is covered by unit tests.

**Alternatives considered**: showing cents (rejected by the player), one decimal (false precision).

**Gating**: the value is read from the same `TakeReport` as every figure and passes `present::gate`, including in the header line shown while the panel is hidden. With ear training on and no rating, neither shows it (FR-023).

## R4. Wording thresholds for the tiles

**Decision**: the tiles use named constants in `present::glance`, in one place, as the spec says ("a presentation threshold … adjustable from the usability test"):
- `STEADY_DRIFT_PERCENT = 3.0`: a take is "Steady" when the largest absolute drift over any section pass is below it. Otherwise it is "Rushing" (positive drift: `(end/start − 1)·100`, the engine's definition) or "Dragging" (negative), named for the pass with the largest absolute drift, for example "in the second section".
- `MIN_NOTES_FOR_TILE = 8`: with fewer matched notes (for tempo) or fewer written notes (for accuracy) the tile says "Too few notes to say" instead of a verdict.
- Accuracy is `correct` of `correct + wrong_pitch + missed` written notes; its phrase names the largest departure ("4 missed, 2 wrong pitch") and extras ("plus 2 extra") only when non-zero.
- The left-out line sums `excluded.*`, names the non-zero reasons and is absent when the sum is zero.

**Rationale**: all inputs are fields the engine already reports (`tempo.section_passes[].drift_percent`, `counts.*`), so no engine change and no new analysis. Choosing a single dominant departure keeps each tile to "one large figure and one short phrase" (FR-034).

**Alternatives considered**: percentage accuracy (hides the n the player can count), a per-section tempo list (a table, excluded by FR-034).

## R5. Screen-reader access without the Notes table

**Decision**: the roving-selection canvas stays the single focusable widget (arrows by note and system, Home/End); selecting a note updates the details list in the panel and calls `Accessible::announce` with the note's full text, exactly as today. While the panel is hidden, one label under the notation carries the same text. A new ADR 0027 records this and supersedes 0022; the manual Orca check in `tests/manual` is extended to cover announced details, since it is now the only route.

**Rationale**: the announcement path already exists and is tested by asserting the announced text; removing the table removes a second path, not the first. FR-016 states the requirement without the table.

**Alternatives considered**: one accessible child per note (ADR 0022's own deferred option) — still thousands of objects and unproven in Orca; revisit only if the manual check fails.

## R6. "About this analysis"

**Decision**: an `adw::Dialog` opened from a button in the panel. It holds three groups built from the code that exists today: the versions row ("Analysis … · Reference … · Decoder …"), the comparison with the previous report, and the "Previous reports" list (each row opens that report). The one-sentence comparison also shows under the tiles after Analyse Again.

**Rationale**: it moves the dense material behind one button instead of deleting FR-020's content, and reuses `compare.rs`, `SectionKind::Comparison` and `SectionKind::History` logic.

**Alternatives considered**: a popover (too small for the report list), keeping the rows in the panel (the density the player asked to remove).

## R7. What happens to the score list's helpers and tests

**Decision**: `review_status_words`, `provenance_words` and `inconsistent_words` are used by the score page, so they move to `ui/score_words.rs` unchanged. UI tests that select scores in the list are rewritten to open a score and read the loaded one; tests of the Notes table and of the Summary sections are deleted or replaced by tests of `present::glance` and of the panel.

**Rationale**: removing a widget must not drop its words, and tests should follow behaviour (loaded score, panel contents), not the deleted widgets.

## R8. Onset deviation as a note fraction

**Decision**: the app does not compute timing in beats. The engine gives it: `ReportNote.onset_deviation_beats` per note and `GroupStat.rhythm_beats` per group (quarter notes at the note's local tempo, early negative, late positive; engine API 2.1.0, analysis 1.2.0, FR-029 of 001, ADR 0027 of the engine). The new `present::onset` divides by 4 for whole notes, rounds to the 1/32, 1/16, 1/8, 1/4 grid by arithmetic midpoints, reads "on the beat" under 1/64 and "over 1/4 note" above 1/4 (written without "about", FR-036; in the details the fraction is shown as a note symbol, R14 and R17) ([contract](contracts/onset-presentation.md)). Mark tiers use the same function, so a mark and its text agree. A Preferences switch (`show_milliseconds`, owned by the session beside `ear_training`, off by default) adds the engine's milliseconds as a byline.

**Rationale**:
- The engine's figure uses the tempo of the fitted curve at that note, so a fast passage and a slow one with the same millisecond error give different fractions, which is what the player reads in the score. Converting in the app with one global tempo would be wrong in a run with drift.
- One module owns the cut-offs, so they are adjustable from the usability test (SC-008) in one line, and the marks, details, announced text and Overview cannot drift apart.
- The group mean and spread use the engine's own beats statistic, which is computed over the notes' beats values, so a group agrees with the notes in it.
- Both the fraction and the byline are figures from the report and pass the ear-training gate unchanged.

**Alternatives considered**:
- *Convert milliseconds with the take's tempo in the app.* Rejected: wrong under tempo drift, and the engine already gives the right figure.
- *Show milliseconds only, as before.* Rejected by the player (FR-036).
- *Round the fraction on a geometric grid (midpoints at the square root of the neighbours).* More correct for musical intervals but harder to explain and test; the arithmetic midpoints are within the usability test's tuning.

**Consequences**:
- `format::ms*` stays for the byline and for `compare.rs` (which only compares rounded milliseconds to say whether deviations differ, and shows no figure).
- Findings keep the engine's wording, so a timing finding may still quote milliseconds (Assumptions); this is accepted.
- The test helpers that build reports (`tests/support/reports.rs`) already carry the beats fields from the engine change.

## R9. Cutting the notation into pages

**Decision**: a page is a run of whole systems. The pure function `present::pages::paginate(spans, height)` takes one `SystemSpan { first_measure, top, bottom }` per laid-out system, in order, and the height of the page area, and returns the page ranges. It fills greedily: a page starts at system `a` and takes every following system `b` while `bottom(b) − top(a) <= height`. A page always holds at least one system, so a system taller than the screen (a huge text scale on a small display) gets its own page and is clipped at the bottom rather than refused. A page is drawn with its first system's top at the top of the page area; space left below the last system stays empty.
The place survives a re-cut by an **anchor**: the first measure of the page last shown. After any new layout (the window or screen size changed, the text scale changed) the current page is the one whose systems contain the anchor measure; a turn sets the anchor to the new page's first measure. So a resize never jumps to page 1 and never turns a page by itself (FR-003).
`page_of_measure(pages, spans, measure)` and the status text "Page n of m" come from the same module.

**Rationale**:
- Whole systems keep every staff line and its notes intact; cutting at a fixed pixel height would split systems.
- The layout already wraps systems to the width and draws at the one fixed size that follows the system's text scale (FR-004), so pagination needs no layout change and no zoom.
- The anchor is by measure because system boundaries differ between the Score view's layout and the full-screen layout (different widths), while measure numbers are the same in both. It is the same mapping that carries the place into and out of the mode (FR-037).
- Pure and index-based, so it is tested without GTK.

**Alternatives considered**:
- *Fixed-height pages cut through systems*: rejected (split staves).
- *Shrinking the notation to fit a tall system*: rejected, since the notation has no zoom and the size is the player's text scale; the case needs a scale far beyond normal.
- *Balancing systems over the pages to leave no empty space*: rejected as surprising; a page then holds a different number of systems after each resize, and the player loses their place on the page.
- *Remember the page number across a re-cut*: rejected; the same page number is a different place once the pages change.

## R10. How the mode is built into the window

**Decision**:
- **Notation**: a second `ScoreCanvas` in a new **paged** mode, given the same `Notation` as the Score view's canvas. In paged mode the canvas does not select, has no key or click handling and is not focusable; its `measure` reports no natural height (it fills what the window gives it); `paint` draws only the systems of the current page, translated to the page top; it never gets marks. It reports the page count and current page through a `page-changed` signal. Its public additions are `set_paged`, `turn(Turn) -> bool`, `set_anchor_measure`, `anchor_measure`, `page_count`, `current_page`, plus `first_visible_measure` and `scroll_to_measure` for the Score view's canvas.
- **Page**: `ui/fullscreen_score.rs` holds a vertical box with the paged canvas above a status line. The status line is one caption row, dimmed: the title (ellipsised) at the start, the review status in words beside it, and "Page n of m" at the end. It adds the input: a key controller, and a click gesture whose left 30 % turns back and the rest turns forward (R11).
- **Window**: `Inner.root_stack` gets a third named page, `pages::FULLSCREEN`, besides `EMPTY` and `SCORES`. Entering switches the stack to it and calls `set_fullscreened(true)`; leaving switches back to `SCORES` and restores the fullscreened state the window had before (a player may already have made the window fullscreen with the window manager's own shortcut). The `win.fullscreen-score` action (F11) toggles. A **Full Screen** button in the score page's header uses the same action and is visible only while the Score view is the visible view.
- **Entering is allowed** only when a score is loaded, the Score view is shown, the Score page is the visible navigation page (so not over a Take page) and no import is running. The action is disabled otherwise, which also greys the button.
- **Other actions**: while the mode is on, `open-score`, `add-takes`, `preferences`, `shortcuts`, `about`, `main-menu` and the three view actions are disabled. `close` and `app.quit` stay, with the Quit? dialog where FR-027 asks for it, so the mode never traps the player. Leaving re-enables them through the usual `refresh` (which already derives `add-takes`).
- **Place**: entering reads `first_visible_measure` from the Score view's canvas (the first system whose bottom is below the scroll offset) and sets it as the anchor; leaving reads the anchor and calls `scroll_to_measure` on the Score view's canvas, which scrolls to the top of the system that contains the measure. The Score view's own canvas is never changed by the mode, so its selection and layout stay as they were.
- **Ending the mode from outside**: if the window manager ends fullscreen while the mode is on, the mode ends with it (same path as Escape, without asking the window to leave fullscreen again). The handler listens to `notify::fullscreened` but acts only after it has seen the window become fullscreen once, because a compositor may answer the request late (or, in the headless test compositor, not at all).
- **If the score changes while the mode is on** (cannot happen through the player's actions, which are off), `refresh` leaves the mode first.

**Rationale**: the Score view's canvas is a scrollable inside a scrolled window inside the navigation page; reusing that widget for pages would fight the scroller, and keeping a second instance leaves the Score view exactly where the player left it. A third root-stack page gives full control of the content (no header, no switcher, no toasts below the status line) with no change to the pages that exist. Reusing `ScoreCanvas` keeps one painter and one render-node cache.

**Alternatives considered**:
- *Hide the header and view switcher of the existing Score page and switch the scroller to paging.* More fragile: the page holds the facts sidebar, the banner and the stack, and every one would need a hide path.
- *A separate top-level window.* Two windows share one session and one set of actions; the Quit? flow and focus handling get harder, and the spec says one window.
- *A separate `PageView` widget that paints systems itself.* Duplicates `build_node` and the cache for the same pixels.

## R11. Page-turn input

**Decision**: the page's box is focusable and takes the focus on entering. A key controller handles → Page Down Space (next), ← Page Up (previous), Home and End (first and last), Escape (leave); F11 is the window's accelerator. Keys with a command modifier (Ctrl, Alt, Super) are not handled, so the usual window shortcuts that remain (Ctrl+Q, Ctrl+W) work. A primary-button `GestureClick` on the page turns back when the click lies in the left 30 % of the width (`PREVIOUS_ZONE_FRACTION = 0.3`) and forward otherwise; a touch tap arrives as the same gesture. There is no swipe and no visible turn button: the page stays clean, and page turners and pedals, which send keys, work. Turning past the first or last page changes nothing.

**Rationale**: a small left zone and a large right zone is the usual ebook layout, since most turns are forward and a misplaced tap should not go back. The fraction is a named constant, adjustable after trying it on a tablet or touch laptop. Keeping the handlers on the page box, not the canvas, leaves the canvas inert, so the Score view's note keys cannot leak into the mode.

**Alternatives considered**: halves (a wrong tap on the forward half goes back as often as forward), swipe (not in the spec, and a pedal or key is what a player with hands on a cello can use).

## R12. Keeping the screen on while reading

**Decision**: entering calls `gtk::Application::inhibit(window, IDLE, reason)` and keeps the cookie; leaving, and the window's destruction, call `uninhibit`. The reason string is translated ("Reading the score").

**Rationale**: GNOME blanks and locks the screen after a few idle minutes, and the player turns pages only now and then with a hand on a bow, so without the hold the score would go dark mid-piece. GTK sends the request to the session, and inside the sandbox through the Inhibit portal, so the shipped manifest needs no new permission (to be confirmed in [006-delivery](../006-delivery/spec.md)'s sandbox check). It is a window-level request with no data about the player's playing.

**Alternatives considered**: nothing (the screen would blank), a setting (a switch for something every reader wants is needless, YAGNI).

## R13. Screen readers

**Decision**: on each page turn and on entering, the page announces "Page n of m" through `Accessible::announce`, and the status line labels are ordinary labels. The paged canvas keeps the accessible role and label of the Score view's canvas ("Score notation"). The mode does not add a text form of the notes: the Score view already has none, and the full-screen score is for reading the staff by eye.

**Rationale**: it follows the existing announce path (R5), gives a non-visual user the position and the way out, and adds no surface to test beyond the announced string.

## R14. Drawing the symbols instead of writing them as text

**Decision**: the details show their symbols through a small widget, `SymbolIcon` in `ui/symbol_icon.rs`, that paints them with GTK's snapshot (a cairo path), not as characters in a label. The shapes are the status marks of the notation (a check mark, a solid ring and a dashed ring) and the note symbols; the direction is no longer a shape here, the scale of [R18](#r18-a-scale-with-a-target-marker-in-place-of-the-direction-symbols) carries it. The note symbols (quarter, eighth, sixteenth and thirty-second) are a Bravura notehead plus a stem and, from the eighth on, a flag, taken from the outlines `hindsight_notation::Glyph` already exposes (`NoteheadBlack`, `Flag8thUp` to `Flag32ndUp`) and placed with `stem_up_se`. Colours come from `present::palette` by the same roles as the marks (`Ink`, `Attention` for the status symbols; `Sharp`, `Flat`, `Early`, `Late` for a scale's value marker), so a symbol or marker and its mark on the notation have one hue in light, dark and high-contrast styles. The widget has a fixed size in `em`, so it follows the text scale, and it is `accessible-role: presentation`: the words are carried by the row (R16).

**Rationale**:
- FR-038 forbids relying on a system font for the note symbols, and the Unicode musical symbols for a sixteenth and a thirty-second note (U+1D161, U+1D162) are missing from the fonts of many systems and would show as empty boxes. Drawing them from outlines the app already ships needs no font and no new dependency.
- Drawing every symbol the same way gives one weight and one baseline, where ✓ ○ ◌ written as text come from different fallback fonts and sit at different heights.
- The notation crate stays untouched: the outlines are public API, and the mapping of a value to a symbol lives in the app (`present::symbols`).

**Contrast check**: the palette's 3:1 target is against the notation's canvas (white, or `#242424` in dark). The details sit on boxed-list rows, whose card colour is different (`#3d3d3d` in dark). `tests/present/palette.rs` therefore checks these hues, and the scale's line, ticks and target (`Ink`), against the card colour of each style too, and the palette is nudged for any hue that falls short. This is a risk to confirm, not an assumption.

**Alternatives considered**:
- *Unicode characters in the labels* (the form of the spec's examples). Rejected for the font reason above and for uneven rendering.
- *Ship a symbol font.* A second font to license and load for ten shapes; the outlines already exist.
- *Pre-rendered images.* Cannot follow the style's hues or the text scale.

## R15. How coarse the numbers are

**Decision**: `present::format` rounds to the steps of FR-039: whole cents (`cents`, `cents_unsigned`, `cents_text`), milliseconds to the nearest 10 (`ms`, `ms_unsigned`, `ms_text`), whole percent (`percent`, `percent_signed`); `qpm` and the concert pitch in Hz are whole already. The steps are named constants at the top of the module (`CENTS_STEP = 1`, `MS_STEP = 10`, `PERCENT_STEP = 1`). Zero is shown as "0" without a sign, and the sign and the direction symbol follow the rounded value, so "-0.4 cents" is neither "-0" nor a marker left of the target but "0" with the marker on the target. The tenths helpers (`tenths_text`, `cents_tenths`, `ms_whole`) are replaced by `cents_step` and `ms_step`, which return the rounded value in whole steps, and their tests are rewritten against the new steps.

**Rationale**: the tracker's cent figures are not stable below a few cents and a player cannot hear a tenth of a cent. Onset detection works on frames of about 10 ms (a hop of 512 samples at 44.1 kHz is 11.6 ms), so single milliseconds are false precision, and 10 ms also keeps the opt-in byline short. One module owns the steps, so the details, the Overview, the About dialog's comparison line and the Score page's percent agree and the usability test can change them in one place.

**Where it applies**: the note details (`take_page.rs`), the Overview's cents mean and spread and its millisecond byline (`overview.rs`), the About dialog's tuning offset and its comparison sentence (`glance_panel.rs`), and the Score page's progress percent (`score_page.rs`).

**Consequences**:
- The tier cut-offs of the marks use the engine's unrounded values (`marks.rs`, `onset.rs`), so a coarser display never moves a mark between tiers.
- `present::compare` counts a note as differing when its **shown** figures differ (its `shown` helper says so: "as the details panel shows them"), so it switches from tenths and whole milliseconds to `cents_step` and `ms_step`. Otherwise "3 of 40 notes differ" could name notes whose figures look equal. "Same result" still rests on the result digest, so a real engine difference is never called the same; with equal shown figures the sentence reads "Result changed … 0 of 40 notes differ", as it can today. The comparison sentence quotes the tuning offset in whole cents.
- Findings keep the engine's wording and figures (Assumptions), so a finding may still quote a decimal.

**Alternatives considered**: five cents (what a listener can tell apart) is too coarse for a figure the player compares across takes; half a cent keeps a decimal for little gain; a step per figure in Preferences is a setting nobody asked for (YAGNI).

## R16. Words in a tooltip, and the keyboard

**Decision**: each details row is built from a `Cell { symbol, note, text, words }` (contract [detail-symbols](contracts/detail-symbols.md)). The visible cell is the scale, the status symbol or the note symbol where there is one, and `text` (the signed whole cents; empty for an onset; the status word). `words` ("17 cents flat", "1/16 note early", "on the beat", "Wrong pitch") is the cell's tooltip and its accessible description. The row's accessible text, and the announcement when a note is selected, are still built from `words` alone (`details_text`), so nothing depends on the tooltip. Each cell is focusable (`focusable: true`) so that Tab reaches it and GTK shows the tooltip on keyboard focus; the cells are in the order of the rows, after the list's own focus handling for the details host.

**Rationale**: the spec puts the words in the tooltip "on hover and on keyboard focus" (FR-038). GTK 4 shows a widget's tooltip on keyboard focus only when the widget can take focus and the tooltip is shown by the keyboard-driven tooltip path, which differs between GTK versions, so this is confirmed in the manual check below, with the accessible description as the guaranteed route.

**Touch**: a tooltip needs hover or focus, so a touch-only player does not see the words. The status keeps its word (so the least readable value is written out), the direction is the marker's side of the target, and screen readers get words; accepted, and noted for the usability test (SC-008).

**Manual check** (`tests/manual/hig-review.md`): hover shows the tooltip; Tab to a cell shows it; Orca reads the words and not the symbols.

**Alternatives considered**: a popover on click (an extra step for something that should be at a glance); showing the words on selection of a row (rows are not selectable).

## R17. What "over 1/4 note" and "on the beat" look like

> Superseded in part by [R19 to R21](#r19-a-details-pane-that-does-not-move): nothing is written beside a scale any more, so the note symbol and the ">" are gone; the marker and the tooltip carry these cases.

**Decision**: the onset's visible cell is its scale and the note symbol of the rounded value. Under 1/64 note it is the scale alone, with the marker on the target ("on the beat"). Over 1/4 note it is the scale with the marker at its end and the end-stop marked, a ">" and the quarter note, with the words "over 1/4 note early" as the tooltip. The cents scale has its marker on the target for a figure that rounds to zero.

**Rationale**: the spec gives the note symbol for four values and a word for the other two; the target and a "greater than" sign are the least new vocabulary that keeps the six cases apart. The "over" wording only leaves the visible text, as the direction words do.

**Alternatives considered**: a second note symbol for "half note" (a value the grid does not have); an ellipsis (reads as "more", but not as "more than a quarter").

## R18. A scale with a target marker in place of the direction symbols

> Superseded in part by [R19 to R21](#r19-a-details-pane-that-does-not-move): the onset scale is logarithmic (R20), the span is a setting (R20), and the figure beside each scale is gone (R21). The shape, the snapping of the marker, the two sizes and the contrast checks stand.

**Decision**: in the selected note's details only, the cents and the onset are each drawn as a `ScaleGauge` (new `ui/scale_gauge.rs`, painted with GTK's snapshot like `SymbolIcon`) that replaces the symbols ▲ ▼ ◀ ▶ and the neutral dot (clarifications of 2026-12-19, FR-038). A new type `Scale { kind, position, beyond }` in `present::symbols` holds what is drawn ([contract](contracts/detail-symbols.md)), so the gauge only paints.
- **Shape**: a horizontal line with a tick at each step, an end-stop at each end, a hollow ring (the target marker) fixed at the middle and a filled disc (the note's value) on the line. Flat and early lie left, sharp and late right. A value on the target puts the disc inside the ring.
- **Range and ticks**: cents ±50 with a tick every 10 cents; onset ±1/4 note with ticks at 1/32, 1/16, 1/8 and 1/4 on each side; no labels (the figure beside the scale gives the amount). The span and the ticks are named constants.
- **Beyond an end**: the disc sits on the end and the end-stop is drawn heavier; the figure keeps the true amount.
- **Where the marker sits**: at the shown figure, not the raw value. Cents are at the whole-cent value, onset at the rounded grid value, which puts the disc on a tick. The marker, the written note symbol and the mark's tier on the notation then always agree, and a figure that rounds to zero sits on the target (R15). The scale is linear in note fraction, so the onset ticks are unevenly spaced (12.5 %, 25 %, 50 % and 100 % of the half-width): the near ticks are close together, which is honest about how small they are.
- **Two sizes**: `Regular` in the side panel and `Small` in the one-line version under the notation, whose cells wrap onto a second row in a narrow window (360 px, SC-012). Each is a fixed width in `em`, so it follows the text scale.
- **Several playings**: each playing's rows carry their own pair of scales.
- **Unchanged**: the notation's triangle and chevron marks and their tiers (`marks.rs`), the Overview, the take states and the review status, the status symbols, and the words in the tooltip and the announced text.

**Rationale**:
- A single glance should show how far and which way. The old symbols gave only the direction and a fixed-size shape; a marker on a line gives the amount as well, and the target in the middle shows what "right" is.
- A shape needs no label and no system font, and drawing it with the snapshot reuses the approach of R14 with no new dependency.
- Direction rests on position, not on hue (FR-030). The ring and the disc differ in shape, so "on target" does not rely on colour either.
- Snapping the marker to the shown figure keeps one value on screen, in text, tooltip and marker. Placing it at the raw value would show a position that the figure does not state.

**Contrast and size risks** (confirm, as R14 does): the line, ticks and target (`Ink`) and the disc hues must reach 3:1 on the card colour (`tests/present/palette.rs`); a 1-cent step is about one pixel at the `Regular` width, so the cents scale cannot show single cents apart and the figure beside it does. The one-line version's `Small` width is the tightest case and is checked at 360 px and at a large text scale in the manual check. The usability test (SC-008) decides the widths, the span and the marker's look.

**Alternatives considered**:
- *Scales on the notation too, in place of each triangle and chevron.* Excluded by the clarification: a scale on every note would crowd the notation.
- *Labelled ticks.* Excluded by the clarification; the figure beside the scale gives the amount.
- *A GTK `LevelBar` or `Scale` widget.* Neither draws a fixed target ring and a marker, and the stock widgets bring their own focus and accessible value, which would announce a number that the words already give.
- *A logarithmic onset scale* to spread the ticks. Would not match the way the figures are rounded and reads less plainly.

## R19. A details pane that does not move

**Decision**: the details host is built once for a take and then only filled, never rebuilt.
- **Slots.** A take's *slot count* is the most playings (played notes plus missed ones) any one note has in that take, at least 1 and at most `PLAYING_SLOTS_MAX` (named constant, 3 to start). Each slot is a fixed block of rows (a heading, cents, onset and status). Past the cap the slot area scrolls inside a fixed height, so a note with five playings never grows the pane. `GlancePanel::details_host` owns a `SlotStack` with the slots; `take_page` calls `fill(rows)` on selection.
- **Filling.** Selecting a note writes values into the slots it needs and sets the rest to opacity 0, not hidden, so they keep their size, and marks them `accessible hidden` and not targetable, so they are not read and cannot take focus. A value the engine did not give shows the dash in its own place.
- **Nothing selected.** "Select a note to see how it was played" is drawn in the host on top of blank slots (an overlay), not instead of them, so the host's height is the same selected or not. With one slot the pane is as short as today.
- **One-line version** (panel hidden): built the same way, from the same slot count, with each labelled figure in a fixed cell (a `gtk::SizeGroup` holds the three status words, "Correct", "Wrong pitch" and "Missed", to one width, and the gauges are fixed in width already). It reserves its height for the slot count, wrapping where it wrapped before, so selecting a note moves nothing in the window. At 360 px the line is two rows for every note of the take, not only some.
- **Where the count comes from.** `present::symbols` (or `take_page`) counts playings per note over the report once, when the report is shown; an Analyse Again report builds a new host.
- **Ear training.** A blank slot carries no figure or words, so the gate has nothing new to cover; before the rating the host holds no slot at all.

- **Resizing.** The scale's width is a minimum, not a preference: the gauge requests its width in `em` as its minimum and does not shrink, and its row is a wrapping layout (a `gtk::FlowBox` with the label and the cell as its two children, which GTK 4 and the `v1_6` libadwaita already offer, so no new dependency) in which the label and the status word are the items that move to the next line when the width runs short. The side panel (an `OverlaySplitView`) keeps its minimum width at least that of one scale and its label's longest word, so at the narrowest layout the label is above the scale and the scale is whole. The break depends on the width only, not on the note: every slot's rows are built the same, and the status word's `SizeGroup` width is part of the line's width, so all notes break at the same place.

**Rationale**: the shift comes from the number of rows changing per note and from the empty-state text appearing and going away. Sizing once per take moves the cost (some blank room) to the rare case, keeps every playing listed (FR-016) and makes the pane's size a function of the take, not of the selected note. Fading unused slots, instead of hiding them, is the cheapest way to keep their allocation in GTK.

**Alternatives considered**: showing one playing at a time with the pass switcher (loses the side-by-side comparison of repeats); a fixed three slots always (wastes space in the common take with no repeats); a popover for the details (an extra step for something to read at a glance).

## R20. The logarithmic onset scale and the range options

**Decision**:
- **Onset scale.** Logarithmic: the target is 1/64 note or less ("on the beat"), then one tick per doubling, 1/32, 1/16, 1/8 and 1/4, one equal step apart. With `n` ticks per side (the range's grid length), the marker of the grid step with index `i` (1/32 is 0) is at `(i + 1) / n`; "on the beat" is 0; a rounded value past the outermost sits at 1 with the end-stop (`beyond`). The marker still snaps to the tick of the rounded step, so it agrees with the tooltip, the chevron's tier and the screen-reader text. The cents scale stays linear and sits at the whole-cent value.
- **Ranges.** Two settings on the session, like `show_milliseconds`: `cents_range` (`Narrow` ±25, `Normal` ±50, `Wide` ±100 cents; five ticks per side at a fifth of the span) and `onset_range` (`Narrow` ±1/8, ticks 1/32 1/16 1/8; `Normal` ±1/4, ticks 1/32 1/16 1/8 1/4; no wide). The drawn length is the same for all options (the gauge's width in `em`), so only the tick spacing and the outermost value change. Defaults: normal. A change refreshes every shown scale at once, like the milliseconds switch. The values are named constants in `present::symbols`, adjustable from the usability test (SC-008).
- **Nothing else follows the range.** The rounding (FR-036, FR-039), the mark tiers and the tooltips do not depend on it; a value past the outermost of the option in use sits at the end-stop, and its tooltip still gives the true amount.

**Rationale**: onset sizes grow by doublings (1/32 to 1/4 is three doublings, 1/64 to 1/4 four), so equal steps put each fraction where the player judges it, and the small deviations that matter most are not crowded against the target as in the linear scale of R18. Making the outermost value the preset, and not the drawn length, lets a player who plays near the target zoom in (narrow) without the pane changing size. Two settings, not one preset, because the onset scale has no wide option and the ranges are chosen by different habits.

**Alternatives considered**: one combined preset (cannot give the onset scale two options and the cents scale three); a range that scales the drawn length (changes the pane's size, which R19 forbids); a continuous (unsnapped) onset marker (it would disagree with the tooltip's rounded fraction, and in a pane that is clicked through quickly the position is read as a tick).

## R21. Where the exact amounts are, with no text beside the scales

**Decision**: the visible cell for cents and onset is the scale alone. The exact amount is the cell's tooltip (hover and keyboard focus) and its accessible description, and the announced text stays words. The status keeps its symbol and word. The milliseconds switch adds the milliseconds to the onset's words (for example "1/16 note early, 20 ms") instead of a byline, so a switch change rewrites tooltips and the announced text and nothing visible moves. The Overview keeps its byline under the fraction. `Cell` loses the note symbol, the ">" and the cents text; `DetailRow.byline` is removed; `SymbolIcon` draws only the status symbols.

**Rationale**: text whose width changes with every note ("+17", "1/16", "-3") is the other source of shifting. The scale gives the amount at a glance and the tooltip gives it exactly.

**Consequences**: a touch-only player has no exact figure on the details (R16 already accepts the tooltip's limits and names it for the usability test, SC-008); the unreviewed screen-reader route is unchanged. `onset::OnsetFigure.note` stays, now used only for the marker's step and for the chevron's tier.

**Alternatives considered**: a fixed-width figure slot beside each scale (keeps the layout still but is more text on a pane meant to be read by shape), and one fixed line of exact figures above the playings (a second place to read the same value).


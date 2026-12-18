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

**Decision**: the app does not compute timing in beats. The engine gives it: `ReportNote.onset_deviation_beats` per note and `GroupStat.rhythm_beats` per group (quarter notes at the note's local tempo, early negative, late positive; engine API 2.1.0, analysis 1.2.0, FR-029 of 001, ADR 0027 of the engine). The new `present::onset` divides by 4 for whole notes, rounds to the 1/32, 1/16, 1/8, 1/4 grid by arithmetic midpoints, reads "on the beat" under 1/64 and "over 1/4 note" above 1/4 ([contract](contracts/onset-presentation.md)). Mark tiers use the same function, so a mark and its text agree. A Preferences switch (`show_milliseconds`, owned by the session beside `ear_training`, off by default) adds the engine's milliseconds as a byline.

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

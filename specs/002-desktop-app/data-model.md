# Data model: presentation values and session state

The engine's entities (score, take, analysis, report, rating) are unchanged; see the [engine API](../001-headless-backend/contracts/engine-api.md). This feature adds presentation values and one piece of session state.

## Session state (`session.rs`)

| Field | Type | Meaning | Rules |
|---|---|---|---|
| `loaded` | `RefCell<Option<Loaded>>` | The loaded score and **the engine that lives and dies with it** | `None` while no score is loaded; replaced only by `commit_staged`; the engine inside is shut down when the slot is replaced, cleared or the session ends |
| `staged` | `RefCell<Option<Loaded>>` | A successfully imported score in its own new engine, waiting for the player's confirmation | At most one; its engine is shut down by `discard_staged` or by a later import |
| `ear_training` | `Cell<bool>` | The player's ear-training setting | Owned by the session, written to the loaded engine on change, given to every new engine |
| `show_milliseconds` | `Cell<bool>` | Whether the milliseconds are added to each onset's tooltip and announced text, and shown as a byline in the Overview (FR-036) | Default off; owned by the session like `ear_training`; a change refreshes every shown note and the screen-reader text at once |
| `cents_range` | `Cell<CentsRange>` | The outermost value of the cents scale: `Narrow` ±25, `Normal` ±50, `Wide` ±100 (FR-038) | Default `Normal`; a change redraws every scale at once; presentation only |
| `onset_range` | `Cell<OnsetRange>` | The outermost value of the onset scale: `Narrow` ±1/8, `Normal` ±1/4 (FR-038) | Default `Normal`; no wide option; a change redraws every scale at once |
| `generation` | `Cell<u64>` | Counts swaps and clears of the loaded slot | Incremented by `commit_staged`; async tasks compare it and drop stale results |

`Loaded` holds the `Engine` and the `ScoreSummary` its import produced. `Session::engine() -> Result<Engine>` and `Session::loaded() -> Option<ScoreSummary>` read the slot. The engine of a loaded score has exactly one score, so `engine.scores()` has one entry.

### Replacement transitions

```text
no score loaded --import ok--> loaded                       (new engine created for the score)
loaded --import ok, same source hash--> loaded               (the new engine is shut down; "already loaded")
loaded --import ok, different hash--> staged                 (confirm needed only if takes exist; otherwise committed at once)
staged --Replace--> loaded (staged engine, generation + 1)    (old engine shut down, caches cleared)
staged --Cancel--> loaded (unchanged)                        (staged engine shut down)
loaded --import fails or Choose Part cancelled--> loaded     (the new engine is shut down at once)
```

`ImportReply` loses `NameClash` and `Duplicate`; it gains `AlreadyLoaded` and `Staged(ScoreSummary)` (a distinct reply so the window knows to ask first). `ImportState::Duplicate` becomes `AlreadyLoaded` in `present::import`.

## Presentation values (`present/glance.rs`)

Pure values built from one `TakeReport` and the gate's verdict. They carry no widgets.

| Value | Fields | Notes |
|---|---|---|
| `Glance` | `pitch: Option<PitchTile>`, `tempo: Option<TempoTile>`, `accuracy: Option<AccuracyTile>`, `left_out: Option<String>`, `status: Option<StatusLine>` | `None` where the report has nothing to say |
| `PitchTile` | `hz: u32`, `headline: String` ("A4 ≈ 436 Hz"), `note: String` ("Your concert pitch. The marks are measured against it."), `n: usize` | From `tuning_offset_cents`; present for analysed and low-confidence takes |
| `TempoTile` | `word: String` ("Steady", "Rushing", "Dragging"), `phrase: String`, `n: usize` or `TooFew` | From `tempo.section_passes` |
| `AccuracyTile` | `figure: String` ("46 of 52"), `phrase: String`, `n: usize` or `TooFew` | From `counts` |
| `StatusLine` | outcome words and reason sentence | Only for low-confidence and not-analysable reports (reuses `take_status`, `errors`) |

The exact rules and wording are in the [glance contract](contracts/glance-presentation.md).

| Value | Fields | Notes |
|---|---|---|
| `OnsetFigure` (`present/onset.rs`) | `tier: Tier`, `direction: Early or Late`, `words: String` | From one note's `onset_deviation_beats`; `direction` is always the sign (a zero counts as late), and the words leave it out only for "on the beat" |
| `SpreadFigure` | `words: String` | From a group's `rhythm_beats` standard deviation; no direction |

The rules and wording are in the [onset contract](contracts/onset-presentation.md).

## Full-screen state (`window.rs`, `fullscreen_score.rs`; UI only)

Nothing in the session or the engine changes. The window holds this state only while the mode is on.

| Field | Type | Meaning | Rules |
|---|---|---|---|
| `active` | `Cell<bool>` | The full-screen score is shown | Set by `win.fullscreen-score`; cleared on Escape, F11, the window manager ending fullscreen, or a changed loaded score |
| `was_fullscreen` | `Cell<bool>` | Whether the window was already fullscreen before entering | Restored on leaving, so "back to the window as it was" |
| `idle_cookie` | `Cell<Option<u32>>` | The cookie of the idle hold | Set on entering, released on leaving and on destroy |
| `seen_fullscreen` | `Cell<bool>` | The window has become fullscreen since entering | The window-manager exit is acted on only after it |
| anchor | `usize` (first measure index, in the paged canvas) | The first measure of the page last shown | Set on entering from the Score view, on every turn; read on leaving |

### Page values (`present/pages.rs`)

| Value | Fields | Notes |
|---|---|---|
| `SystemSpan` | `first_measure: usize`, `top: f32`, `bottom: f32` | One per laid-out system, in order, from `System.measures.start` and `System.bounds` |
| `Pages` | `ranges: Vec<Range<usize>>` | Runs of system indices; never empty for a non-empty score; each range non-empty; together they cover every system once |
| `Page` | `index: usize`, `of: usize` | For "Page {n} of {m}"; `n` is `index + 1` |

Rules are in the [full-screen contract](contracts/fullscreen-score.md).

## Removed

`SummarySection` and its `Plain` kind, `report_sections`, the take page's `ViewStack`, `NotesTable` (`notes_table.rs`) and `ScoreList` as a widget. `SectionKind::Comparison` and `SectionKind::History` live on in the About dialog.

## Details cells (`present::symbols`)

Presentation values only; nothing is stored, and the session and the engine are unchanged.

| Value | Fields | Rules |
|---|---|---|
| `Symbol` | `Correct`, `WrongPitch`, `Missed` | the status symbols; `role()` gives the palette role (the marks' roles). The direction symbols are gone (FR-038) |
| `ScaleKind` | `Cents`, `Onset` | cents are linear, onset is logarithmic |
| `CentsRange` | `Narrow`, `Normal`, `Wide` | span 25, 50, 100 cents; five ticks per side, one per fifth of the span; named constants |
| `OnsetRange` | `Narrow`, `Normal` | outermost 1/8 or 1/4 note; ticks per side `steps` = 3 or 4 (1/32, 1/16, 1/8, then 1/4); named constants |
| `Scale` | `kind`, `position`, `beyond`, `steps` | `position` in -1 to +1 (0 is the target; negative is flat or early), at the shown figure; for onset `(grid index + 1) / steps`; `beyond` when the true value lies past an end; `steps` is the tick count per side, so the gauge draws any range; `role()` gives the value marker's palette role |
| `NoteValue` | `Quarter`, `Eighth`, `Sixteenth`, `ThirtySecond` | from the onset grid, in `present::onset` only (the marker's step and the chevron's tier); no longer drawn in the details |
| `Cell` | `scale`, `symbol`, `text`, `words` | `text` is the status word or the dash of a missing figure, empty for a scale; `words` is the tooltip, the accessible description and the announced text; a figure the engine did not give has no scale or symbol |
| `DetailRow` | `label`, `cell` | a row without a cell heads the rows below it; the former `byline` is gone (milliseconds are in `words`) |
| `SlotStack` (`ui`) | `slots: usize` (1 to `PLAYING_SLOTS_MAX`), `rows per slot` | Built once per take from the largest playing count of any note; selecting a note only fills values and fades unused slots; a slot's size never changes (FR-038) |

Rounding steps are constants in `present::format` (`CENTS_STEP`, `MS_STEP`, `PERCENT_STEP`); a scale's marker and a status symbol follow the rounded value, never the raw one. The ranges are constants in `present::symbols` and change neither the rounding nor the tiers.


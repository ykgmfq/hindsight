# Data model: presentation values and session state

The engine's entities (score, take, analysis, report, rating) are unchanged; see the [engine API](../001-headless-backend/contracts/engine-api.md). This feature adds presentation values and one piece of session state.

## Session state (`session.rs`)

| Field | Type | Meaning | Rules |
|---|---|---|---|
| `loaded` | `RefCell<Option<Loaded>>` | The loaded score and **the engine that lives and dies with it** | `None` while no score is loaded; replaced only by `commit_staged`; the engine inside is shut down when the slot is replaced, cleared or the session ends |
| `staged` | `RefCell<Option<Loaded>>` | A successfully imported score in its own new engine, waiting for the player's confirmation | At most one; its engine is shut down by `discard_staged` or by a later import |
| `ear_training` | `Cell<bool>` | The player's ear-training setting | Owned by the session, written to the loaded engine on change, given to every new engine |
| `show_milliseconds` | `Cell<bool>` | Whether the milliseconds show as a byline under each onset fraction (FR-036) | Default off; owned by the session like `ear_training`; a change refreshes every shown note and the screen-reader text at once |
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

## Removed

`SummarySection` and its `Plain` kind, `report_sections`, the take page's `ViewStack`, `NotesTable` (`notes_table.rs`) and `ScoreList` as a widget. `SectionKind::Comparison` and `SectionKind::History` live on in the About dialog.

# Data Model: Desktop App

**Feature**: [spec.md](./spec.md) | **Plan**: [plan.md](./plan.md)

The engine owns every domain entity: Score, Take, Analysis, Report, Self-rating and Settings ([engine API 2.0.0](../001-headless-backend/contracts/engine-api.md)).
The app holds no copy of their data beyond what a widget is currently showing.
On every refresh it reads from the engine again, because engine calls other than imports and attaches are cheap (research R9).
This file defines what the app adds: session bookkeeping, derived view states, and the notation layout data.
Nothing is persisted (FR-027).

## Engine entities as the app uses them

| Spec entity | Engine source | App reads | Never reads |
|---|---|---|---|
| Score | `ScoreSummary`, `Score`, `Notation` | title, source, provenance, review status, consistency issues, unfolded order, sections, notation | – |
| Take | `Take` | label, state, `media_in_progress`, `last_media_error`, `media.audio_track`, `media.has_video`, rating | `media.stored_path`, `size_bytes`, `sha256` (not shown) |
| Analysis | `Analysis` | id, state, progress, versions, `result_digest`; `outcome` and `outcome_reason` only when the gate allows | **`result`** (research R4) |
| Report | `TakeReport`, `AggregateReport`, `Report` | everything | – |
| Self-rating | `SelfRating` | value, locked | – |
| App settings | `Settings` | `ear_training_enabled` | – |

## App-side entities

### Session

The one instance for the life of the process.

| Field | Type | Notes |
|---|---|---|
| `engine` | `hindsight_core::Engine` | created at startup with `EngineConfig::default()`; `shutdown()` on quit |
| `report_history` | `HashMap<TakeId, Vec<ReportRecord>>` | reports the app has received, oldest first (FR-020, R21) |
| `attach_queue` | `VecDeque<PendingMedia>` | files chosen but not yet copied (R9) |
| `polling` | `Option<glib::SourceId>` | active only while some analysis is `queued` or `running` |

Rule: the app keeps `report_history` because the engine returns only the latest report per take.
Earlier reports are fetched again by id through `Engine::report` when shown.

### ReportRecord

| Field | Type | Notes |
|---|---|---|
| `report_id` | `ReportId` | |
| `analysis_id` | `AnalysisId` | |
| `versions` | `Versions` | from `Analysis.versions`: analysis version, reference, decoder |
| `result_digest` | `Option<String>` | equal to the previous record's: “Same result as before” (R21) |

### PendingImport

The state of the Score Origin and Choose Part dialogs (FR-006, US1 #8).

| Field | Type | Notes |
|---|---|---|
| `path` | `PathBuf` | from `GtkFileDialog` (a portal path when sandboxed) |
| `has_sidecar` | `bool` | `<stem>.omr.json` exists beside the file; when false, the Score Origin dialog is shown |
| `provenance` | `DeclaredProvenance` | default `HandAuthored` |
| `review_status` | `ReviewStatus` | default `Unreviewed` |
| `part_id` | `Option<String>` | set after `AmbiguousPart` |

Transitions: `Chosen → (Origin dialog if !has_sidecar) → Importing → { Imported | Duplicate (toast) | NeedsPart → Importing | Failed (sentence) | Cancelled }`.
Cancelling at any dialog adds nothing.

Sandbox note: inside the sandbox, the app can see the sidecar only if the portal grants it.
When `has_sidecar` cannot be determined, the app offers **Add OMR sidecar…** in the Score Origin dialog, which opens a second file chooser and passes `sidecar_path`.

### PendingMedia

| Field | Type | Notes |
|---|---|---|
| `take_id` | `TakeId` | created at once with `create_take(score, Some(file_name))` |
| `path` | `PathBuf` | the chosen file |

Several files chosen at once each become a `PendingMedia`, processed one at a time: `attach_source` with `Arc::new(FileSource::new(path))`, then on success `start_analysis` (US2 #1, #4).

## Derived view states (pure functions in `present`)

### TakeStatus

`present::take_status(take, latest_analysis, settings) -> TakeStatus`

```text
CopyingMedia
WaitingForMedia
MediaRejected { error: MediaError, sentence }
ReadyToAnalyse
Queued
Analysing { stage: Stage, fraction: f64 }
AnalysisFailed { reason, earlier_report: Option<ReportId> }   // stored_copy_changed keeps the earlier report in view (R21)
AwaitingRating                      // ear training on, succeeded, no rating
Analysed
LowConfidence { reason }
NotAnalysable { reason }
```

The table in [contracts/ui.md](./contracts/ui.md#take-states-in-plain-words-fr-012) is normative for the mapping.

```text
          create_take                attach ok          start_analysis
   ┌──► WaitingForMedia ──► CopyingMedia ──► ReadyToAnalyse ──► Queued ──► Analysing ─┬─► AwaitingRating ──rate──┐
   │          ▲                  │                                                   ├─► Analysed ◄────────────┤
   │          └──── MediaRejected◄┘ (attach error; retry allowed)                    ├─► LowConfidence ◄───────┤
   │                                                                                 ├─► NotAnalysable ◄───────┘
   │                                                                                 └─► AnalysisFailed
   │   Analyse Again (from any finished state) ──► Queued
```

### ReportVisibility (the gate)

`present::gate(settings, take, report_record) -> Visibility`, where `Visibility` is `Hidden { prompt_rating: bool } | Shown`.

- `Shown` only if a report has been returned for the take, or ear training is off and the latest analysis succeeded.
- `Hidden { prompt_rating: true }` when ear training is on, the analysis succeeded and the take has no rating.
- Every view that can show a take's figures (Notation, Summary, Notes, take row, tooltip, announcement) asks the gate first.
- The Overview does not need the gate: the engine leaves unrated takes out.

### LossSummary

`present::loss_summary(engine) -> LossSummary { takes, ratings, reports, running_or_queued }`.
The Quit? dialog is shown when `takes > 0` (R14).

### Marks

`present::marks(report: &TakeReport, notation: &Notation, occurrence: OccurrenceChoice) -> Vec<hindsight_notation::Mark>`

- The function is pure: it uses the report and the choice only, so it is fully unit-testable.
- The report-to-mark table and the tier cut-offs are in [contracts/ui.md](./contracts/ui.md#deviation-marks).
- The `Mark` type is the renderer's ([004](../004-notation-renderer/spec.md)); the notation is needed to turn a report's measure numbers into the measure indices a jump end takes.
- A report with `notes` empty (low confidence) yields no marks, and the view shows the banner instead.
- The note details panel does not read marks: it reads the `ReportNote` entries for the selected note id directly, since it needs exact values.

### OccurrenceChoice

`Latest | Pass(usize) | Attempt(usize)`; default `Latest` (research R7).

### ReportComparison

`present::compare(previous: &ReportRecord, previous_report: &TakeReport, latest: &ReportRecord, latest_report: &TakeReport) -> ReportComparison`

```text
ReportComparison {
    previous_versions, latest_versions,
    outcome: Same | Changed { tuning_offset: (previous, latest), notes_changed: usize, notes_compared: usize },
}
```

Pure (R21).
`Same` when the digests are equal; otherwise notes are matched on `(note_id, pass, attempt)` and counted as changed when cents or milliseconds differ at the displayed precision.

## Notation layout (from `hindsight-notation`)

The layout types (`Layout`, `System`, `Item`, `NoteEntry`, `MarkLayer`) belong to the renderer crate, with its lookups `Layout::note` (by engine note id) and `Layout::note_at` (by point).
The app adds only its canvas state:

| Entity | Fields | Notes |
|---|---|---|
| `CanvasState` | `layout: Rc<Layout>`, `request: LayoutRequest`, `marks: MarkLayer` (from `draw_marks`), `selected: Option<usize>` (`NoteEntry.order`), `render_cache: Vec<Option<gsk::RenderNode>>` | re-laid out on width or text-scale change; marks recomputed on report or occurrence change; render nodes cached per system and dropped on style change |

Rules:

- The canvas is a painter: it maps `Item`s to GSK nodes and `Role`s to style colours, fits each `Text` item into its frame, and places nothing itself.
- The take's Notation view lays out with `reserve_mark_room = true`, and the Score page without, since it shows no marks.
- The keyboard selection moves along `NoteEntry.order`, and the selection highlight is the canvas's own drawing around `NoteEntry.head`.

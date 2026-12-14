# Contract: `hindsight-core` Engine API and `hindsight` CLI

**Version**: API 1.1.0 (`hindsight_core::API_VERSION`) | **Types**: [hindsight-types.schema.json](./hindsight-types.schema.json) | **Sidecar**: [omr-sidecar.schema.json](./omr-sidecar.schema.json)

This is the contract any client relies on (FR-002): the later in-process GUI, a Rust program, or a script using the CLI.
The Rust signatures below are normative.
The JSON form of every type named here (serde, snake_case) is normative in `hindsight-types.schema.json`, under `$defs` with the same name.
The rustdoc of `hindsight-core` is the reference documentation, and it must agree with this file.
A public-API snapshot test enforces that.

## Stability rules

- The crate follows semver.
  Within 1.x, changes are additive only: new methods, new optional fields, new `ErrorKind` variants (the enum is `#[non_exhaustive]`), and new enum values in fields documented as open.
- Every top-level document the engine or CLI serialises carries `api_version`.
- `analysis_version` and the reference `{id, version}` version the *results*, separately from the API (ADR 0007).

## Construction and lifetime

```rust
pub const API_VERSION: &str = "1.1.0";

pub struct EngineConfig {
    pub ear_training_enabled: bool,  // default false
    pub max_media_bytes: u64,        // default 4 GiB
    pub max_media_seconds: u32,      // default 1800
    pub work_dir: Option<PathBuf>,   // default: a new private temp dir (0700), removed on shutdown
}

#[derive(Clone)]                     // cheap: an Arc inside
pub struct Engine { /* … */ }        // Send + Sync

impl Engine {
    pub fn new(config: EngineConfig) -> Result<Engine, Error>;
    pub fn shutdown(&self);          // also runs when the last handle drops
    pub fn info(&self) -> SystemInfo;
}
```

- The engine owns one analysis worker thread and the temp directory holding copies of the take media.
- `shutdown` cancels queued jobs, stops the running job at its next stage boundary, joins the worker, and deletes the temp directory.
  After shutdown, every method returns `ErrorKind::Internal` ("engine shut down").
- There is no global state.
  Several engines in one process are independent (tests rely on this).

## Threading guarantees (FR-022)

- Every method takes `&self` and may be called from any thread at the same time.
- **Blocking** methods: `import_score` (reads and parses a file) and `attach_media` (copies and probes a file).
  They hold no engine-wide lock while working.
  A GUI calls them off its UI thread.
- **Non-blocking** methods: all others.
  They return within milliseconds, whatever jobs are running.
- `start_analysis` returns once the job is queued.
  The job belongs to the engine: dropping values, closing views or ending the calling thread does not affect it.
  Its state and progress are visible through `analysis(id)` from any thread until the engine shuts down.

## Methods

The **Errors** column lists `ErrorKind`s.
Their JSON `reason` is the snake_case name, for example `TakeNotComplete` becomes `take_not_complete`.

| Method | Returns | Errors | Notes |
|---|---|---|---|
| `settings(&self)` | `Settings` | – | |
| `set_settings(&self, update: SettingsUpdate)` | `Settings` | – | Fields left as `None` are kept. |
| `import_score(&self, req: ImportScore)` | `ScoreSummary` | `InvalidPath`, `InvalidScore`, `InvalidSidecar`, `AmbiguousPart`, `DuplicateScore` | Blocks. See below. |
| `scores(&self)` | `Vec<ScoreSummary>` | – | In import order. |
| `score(&self, id: &ScoreId, include: Include)` | `Score` | `NotFound` | `Include::ALL` by default: measures, notes, unfolded, sections. |
| `notation(&self, id: &ScoreId)` | `Notation` | `NotFound` | Non-blocking. The cello part as written, for drawing. See below. Added in 1.1.0. |
| `set_review_status(&self, id: &ScoreId, status: ReviewStatus)` | `ScoreSummary` | `NotFound` | FR-005. Earlier reports keep their status. |
| `create_take(&self, score: &ScoreId, label: Option<String>)` | `Take` (state `receiving`) | `NotFound` | |
| `attach_media(&self, take: &TakeId, path: &Path)` | `Take` (state `complete`) | `NotFound`, `InvalidPath`, `MediaAlreadyComplete`, `MediaInProgress`, `UndecodableMedia`, `NoAudioTrack`, `TooLarge`, `TooLong`, `Interrupted`, `SourceChanged` | Blocks. See below. |
| `take(&self, id: &TakeId)` | `Take` | `NotFound` | |
| `takes(&self, score: &ScoreId)` | `Vec<Take>` | `NotFound` | Oldest first. |
| `set_rating(&self, take: &TakeId, rating: &str)` | `SelfRating` | `NotFound`, `InvalidRating`, `RatingLocked` | Takes `&str` so invalid input gets `InvalidRating`, which names the allowed values. `Rating` also implements `FromStr`. |
| `start_analysis(&self, take: &TakeId)` | `Analysis` (state `queued`) | `NotFound`, `TakeNotComplete`, `ScoreInconsistent` | Does not block. Every call creates a new analysis (FR-012). |
| `analysis(&self, id: &AnalysisId)` | `Analysis` | `NotFound` | Includes `result` once succeeded. |
| `analyses(&self, take: &TakeId)` | `Vec<Analysis>` | `NotFound` | Oldest first, `result` = `None`. |
| `take_report(&self, take: &TakeId)` | `TakeReport` | `NotFound`, `TakeNotComplete`, `AnalysisNotReady`, `RatingRequired` | Uses the latest successful analysis. If neither the analysis nor the score's review status has changed, it returns the existing record. With ear training on, the first success locks the rating. Since 1.1.0 it also itemises missed notes, extra notes and jumps (see below). |
| `aggregate_report(&self, score: &ScoreId)` | `AggregateReport` | `NotFound` | One score only. Lists left-out takes by reason. |
| `report(&self, id: &ReportId)` | `Report` (`Take` or `Aggregate`) | `NotFound` | Any earlier report, unchanged. |

### Request types

```rust
pub struct ImportScore {
    pub path: PathBuf,                        // absolute; .musicxml | .xml | .mxl
    pub sidecar_path: Option<PathBuf>,        // explicit OMR sidecar
    pub detect_sidecar: bool,                 // default true: use <stem>.omr.json next to the score if present
    pub provenance: Option<DeclaredProvenance>, // HandAuthored | PublisherMusicXml; required if no sidecar is used
    pub review_status: Option<ReviewStatus>,  // non-OMR only; default Unreviewed
    pub part_id: Option<String>,              // when the cello part cannot be identified
}

pub struct SettingsUpdate { pub ear_training_enabled: Option<bool> }

pub struct Include { pub measures: bool, pub notes: bool, pub unfolded: bool, pub sections: bool }
```

Identifiers (`ScoreId`, `TakeId`, `AnalysisId`, `ReportId`) are newtypes over strings, and implement `FromStr`, `Display` and serde.

### `import_score` behaviour

- The score and sidecar are opened read-only, read once, and never written (FR-008).
- If no `sidecar_path` is given and `detect_sidecar` is set, `<stem>.omr.json` next to the score is used when it exists.
  `source.sidecar_detected` reports whether one was found.
- Identical score bytes already imported give `DuplicateScore`, with `detail.existing_score_id`.
  The same title with different content is imported as a new score, with a `name_conflict` warning.
- A score that fails the time-signature check **is imported**, with `consistency.consistent = false`.
  Analysis against it is refused (FR-006).

### `attach_media` behaviour (FR-009, FR-010)

- The path must name a regular file the caller has **finished writing**.
  The engine copies it into its work directory, hashing as it goes.
- The take becomes `complete` only when all three hold: the whole file is copied, the source's size and modification time are unchanged across the copy, and an FFmpeg probe (file protocol only) finds an audio stream it can decode.
- On any error, the partial or rejected copy is deleted, the take stays `receiving`, and `last_media_error` is set.
  A later attempt may succeed.
- Video files are accepted, and only their audio track is used.
  The chosen track and why it was chosen are in `media.audio_track`.

### `notation` behaviour (FR-027)

- The notation is built in the same pass over the file as the score's structure, at import, and stored with the score.
  `notation` only reads it.
  The file is not opened again.
- It covers the elements of FR-027 and nothing else.
  Slurs, dynamics, articulations, ornaments, lyrics, directions and text are skipped, and their presence never causes an error.
  Cue notes are left out, as they are from the score's notes.
- `measures` has the same length, order, `index` and `number` as `Score.measures`.
- Pitches are as written in the file, before any `<transpose>`.
  A head's `accidental` is set only when the file prints one.
- **Linking** (clients rely on it):
  every note in `score(id).notes` is linked by exactly one head with `note_id` set to its id and `continuation = false`.
  Each tied continuation links the same id with `continuation = true`.
  No head links an id that is not in `notes`.
- It is available for scores with `consistency.consistent = false`.
- Identical score bytes and part give an identical `Notation`.

### Take report itemisation (FR-028)

`TakeReport` gains three lists, and `ReportNote` gains `attempt`.
A client never needs to read an analysis's `result` to show a take on the score.

- `missed: Vec<ReportMissed>`: one entry per score event inside the aligned range that was not played, with its note id, measure number, unfolded beat, section and pass.
  `counts.missed == missed.len()`.
- `extra: Vec<ReportExtra>`: one entry per played note with no score note, with its time in the recording, the nearest written pitch name (after the take's tuning offset is removed, spelled with sharps) and `after_note_id`, the last matched score note that starts before it, or `None` before the first.
  `counts.extra == extra.len()`.
- `jumps: Vec<ReportJump>`: one entry per jump, with its kind, time, the first score note of the events before and after it, and their measure numbers.
- `ReportNote.attempt`: 1 for the first time a note's unfolded event is matched in the take (in time order), and one more for each earlier match of the same event, so notes played again after a restart carry 2 or higher.
- The lists are empty for `low_confidence` and `not_analysable` takes, like `notes`.
  They are built in the same report, so ear training withholds them with the rest (`RatingRequired`).
- They are derived from the stored analysis when the report is built.
  Analysis results, digests and `analysis_version` are unchanged.

## Guarantees for the silence rule (Principle I, FR-010, SC-007)

- The API takes media only as a finished file.
  There is no streaming input, no callback, no event and no observer.
- Until a take is `complete`, these all return `TakeNotComplete`: `start_analysis`, `take_report`, and anything else that could expose pitch, timing, position or correctness.
  `Take.media` is `None` during that time.
- `Analysis.progress` holds only a stage name and a fraction, and never any performance data.

## Errors

```rust
pub struct Error { pub kind: ErrorKind, pub message: String, pub detail: serde_json::Value }

#[non_exhaustive]
pub enum ErrorKind {
    InvalidArgument, NotFound, InvalidPath, InvalidScore, InvalidSidecar, AmbiguousPart, DuplicateScore,
    ScoreInconsistent, TakeNotComplete, MediaAlreadyComplete, MediaInProgress, UndecodableMedia, NoAudioTrack,
    TooLarge, TooLong, Interrupted, SourceChanged, AnalysisNotReady, RatingRequired, InvalidRating, RatingLocked,
    Internal,
}
```

`Error` implements `std::error::Error` and `Display`, and serialises as `$defs/Error` (`reason`, `message`, `detail`).
Messages are specific (FR-021).
For example, `NoAudioTrack` says "<file> contains video but no audio track to analyse", and `AnalysisNotReady` carries the latest job's state and progress in `detail`.

## CLI: `hindsight` (crate `hindsight-cli`)

The CLI is a thin layer over the API, for scripts (FR-002, SC-001).
State lives only in memory, so each invocation creates an engine, runs one workflow, prints one JSON document to stdout, and exits.

```text
hindsight run   --score PATH [--sidecar PATH | --no-sidecar] [--provenance hand_authored|publisher_musicxml]
                [--review-status S] [--part ID]
                --take PATH [--take PATH …] [--label TEXT …]
                [--ear-training --rating poor|average|above_average …]   # one --rating per --take, in order
                [--no-aggregate] [--pretty]
hindsight score PATH [--sidecar PATH] [--part ID] [--notation] [--pretty]
                                                               # import only; prints Score (structure, status, consistency)
hindsight info  [--pretty]                                     # prints SystemInfo
```

- `score` prints `$defs/Score`.
  With `--notation` it prints `$defs/ScoreWithNotation` instead: the same score under `score`, and the written notation under `notation`.
- `run` prints `$defs/RunOutput`.
  It imports the score, then for each take: creates it, attaches the media, runs the analysis (waiting for it), applies the rating if one is given, and builds the take report.
  Finally it builds the aggregate, unless `--no-aggregate` is passed.
  Progress lines go to **stderr** (stage and fraction only), and only after each take's media is complete.
- **Exit codes**:
  - `0`: the workflow ran.
    Per-take errors, `low_confidence` and `not_analysable` results appear in the output, not in the exit code.
  - `1`: score-level failure, with `error` set in the output.
  - `2`: usage error (clap).
- With `--ear-training` and a take missing its `--rating`, that take's `report` is null and its `error` is `rating_required`.
  This mirrors the API.

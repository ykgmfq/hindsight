# Contract: `hindsight-core` Engine API and `hindsight` CLI

**Version**: API 3.1.0 (`hindsight_core::API_VERSION`) | **Types**: [hindsight-types.schema.json](./hindsight-types.schema.json)

This is the contract any client relies on (FR-002): the later in-process GUI, a Rust program, or a script using the CLI.
The Rust signatures below are normative.
The JSON form of every type named here (serde, snake_case) is normative in `hindsight-types.schema.json`, under `$defs` with the same name.
The rustdoc of `hindsight-core` is the reference documentation, and it must agree with this file.
A public-API snapshot test enforces that.

## Stability rules

- The crate follows semver.
  Within 1.x, changes are additive only: new methods, new optional fields, new `ErrorKind` variants (the enum is `#[non_exhaustive]`), and new enum values in fields documented as open.
- 2.0.0 is the one major bump so far: `attach_media` is replaced by `attach_source` and `SystemInfo.decoder` is removed.
  The audio source API behind it is in the [005-io-module living spec](../../005-io-module/spec.md).
- 2.1.0 adds the onset deviation in beats (FR-029): `Match.onset_deviation_beats`, `ReportNote.onset_deviation_beats` and `GroupStat.rhythm_beats`, in quarter notes.
- 3.0.0 changes `ReviewStatus` to `none`, `agent` or `human`, and replaces the OMR sidecar with fields in the MusicXML.
- 3.1.0 adds `provenance.software`, the first `<encoding><software>` of the file.
  Results carry them from `analysis_version` 1.2.0; the milliseconds are unchanged.
- Every top-level document the engine or CLI serialises carries `api_version`.
- `analysis_version` and the reference `{id, version}` version the *results*, separately from the API (ADR 0007).

## Construction and lifetime

```rust
pub const API_VERSION: &str = "3.1.0";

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
- **Blocking** methods: `import_score` (reads and parses a file) and `attach_source` (the source prepares itself; for a file: copy, hash, probe).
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
| `import_score(&self, req: ImportScore)` | `ScoreSummary` | `InvalidPath`, `InvalidScore`, `AmbiguousPart`, `DuplicateScore` | Blocks. See below. |
| `scores(&self)` | `Vec<ScoreSummary>` | – | In import order. |
| `score(&self, id: &ScoreId, include: Include)` | `Score` | `NotFound` | `Include::ALL` by default: measures, notes, unfolded, sections. |
| `notation(&self, id: &ScoreId)` | `Notation` | `NotFound` | Non-blocking. The cello part as written, for drawing. See below. |
| `set_review_status(&self, id: &ScoreId, status: ReviewStatus)` | `ScoreSummary` | `NotFound` | FR-005. Earlier reports keep their status. |
| `create_take(&self, score: &ScoreId, label: Option<String>)` | `Take` (state `receiving`) | `NotFound` | |
| `attach_source(&self, take: &TakeId, source: Arc<dyn AudioSource>)` | `Take` (state `complete`) | `NotFound`, `MediaAlreadyComplete`, `MediaInProgress`, `InvalidPath`, `UndecodableMedia`, `NoAudioTrack`, `TooLarge`, `TooLong`, `Interrupted`, `SourceChanged`, `SourceNotFinished`, `Internal` | Blocks. See below. |
| `take(&self, id: &TakeId)` | `Take` | `NotFound` | |
| `takes(&self, score: &ScoreId)` | `Vec<Take>` | `NotFound` | Oldest first. |
| `set_rating(&self, take: &TakeId, rating: &str)` | `SelfRating` | `NotFound`, `InvalidRating`, `RatingLocked` | Takes `&str` so invalid input gets `InvalidRating`, which names the allowed values. `Rating` also implements `FromStr`. |
| `start_analysis(&self, take: &TakeId)` | `Analysis` (state `queued`) | `NotFound`, `TakeNotComplete`, `ScoreInconsistent` | Does not block. Every call creates a new analysis (FR-012). |
| `analysis(&self, id: &AnalysisId)` | `Analysis` | `NotFound` | Includes `result` once succeeded. |
| `analyses(&self, take: &TakeId)` | `Vec<Analysis>` | `NotFound` | Oldest first, `result` = `None`. |
| `take_report(&self, take: &TakeId)` | `TakeReport` | `NotFound`, `TakeNotComplete`, `AnalysisNotReady`, `RatingRequired` | Uses the latest successful analysis. If neither the analysis nor the score's review status has changed, it returns the existing record. With ear training on, the first success locks the rating. It also itemises missed notes, extra notes and jumps (see below). |
| `aggregate_report(&self, score: &ScoreId)` | `AggregateReport` | `NotFound` | One score only. Lists left-out takes by reason. |
| `report(&self, id: &ReportId)` | `Report` (`Take` or `Aggregate`) | `NotFound` | Any earlier report, unchanged. |

### Request types

```rust
pub struct ImportScore {
    pub path: PathBuf,                        // absolute; .musicxml | .xml | .mxl
    pub provenance: Option<DeclaredProvenance>, // HandAuthored (default) | PublisherMusicXml; ignored for an OMR score
    pub review_status: Option<ReviewStatus>,  // used when the file has no reviewed-by; default Unreviewed (`none`)
    pub part_id: Option<String>,              // when the cello part cannot be identified
}

pub struct SettingsUpdate { pub ear_training_enabled: Option<bool> }

pub struct Include { pub measures: bool, pub notes: bool, pub unfolded: bool, pub sections: bool }
```

Identifiers (`ScoreId`, `TakeId`, `AnalysisId`, `ReportId`) are newtypes over strings, and implement `FromStr`, `Display` and serde.

### `import_score` behaviour

- The score is opened read-only, read once, and never written (FR-008).
- `<identification><miscellaneous>` may hold `omr-tool` and `omr-tool-version` (both or neither) and `reviewed-by` (`none`, `agent` or `human`); a bad value gives `InvalidScore`.
- Identical score bytes already imported give `DuplicateScore`, with `detail.existing_score_id`.
  The same title with different content is imported as a new score, with a `name_conflict` warning.
- A score that fails the time-signature check **is imported**, with `consistency.consistent = false`.
  Analysis against it is refused (FR-006).

### `attach_source` behaviour (FR-009, FR-010)

`Arc<dyn AudioSource>` is `hindsight_audio::AudioSource`.
The engine crate re-exports the trait and the types it needs, so a client can write its own source with `hindsight-core` and `hindsight-audio` alone.

- Blocks while the source prepares itself, with no engine-wide lock held.
- The engine builds a `SourceContext` from `EngineConfig` (`max_media_bytes`, `max_media_seconds`) and the path `<work dir>/<take id>.media`, and calls `source.prepare`.
  It reads no audio.
- The take becomes `complete` only when `prepare` succeeds and the description is within the limits.
  The engine repeats the duration check for every kind of source.
- The engine keeps the source for the take's lifetime, and analysis and re-analysis open a stream from it.
  For a file source, each open verifies the stored copy: the first checks existence, size and mode, and later ones also the checksum.
- On any error the engine deletes `<take id>.media`, the take stays `receiving`, and `last_media_error` is set when the error is one of the six media failures.
  A later attempt may succeed.
- A source that is still capturing is refused with `SourceNotFinished`.
- `Take.media` is built from the description.
  For a file source it is as in 1.1.0: the file is a finished regular file, copied with its size and modification time checked, and only the audio track of a video file is used, with the choice recorded in `media.audio_track`.

### Analysis behaviour

- The worker opens the stream, checks its format and every chunk, enforces the duration cap and the exact-length rule (a source that promises an exact length must deliver exactly that many samples), and records the stream's decoder version in `versions.decoder`.
- Failures end the analysis as in the error table of the [005-io-module living spec](../../005-io-module/spec.md#errors).
- New analysis reason codes: `source_failed` (outcome `not_analysable`, nothing partial kept) and `stored_copy_changed` (state `failed`, earlier results untouched).
  Existing codes are unchanged, including `decode_error`.

### `notation` behaviour (FR-027)

- `notation` returns what import stored with the score and never opens the file.
- It covers the elements of FR-027 and nothing else.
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

`TakeReport` carries three lists, and `ReportNote` carries `attempt`.

- `missed: Vec<ReportMissed>`: one entry per score event inside the aligned range that was not played, with its note id, measure number, unfolded beat, section and pass.
  `counts.missed == missed.len()`.
- `extra: Vec<ReportExtra>`: one entry per played note with no score note, with its time in the recording, the nearest written pitch name (after the take's tuning offset is removed, spelled with sharps) and `after_note_id`, the last matched score note that starts before it, or `None` before the first.
  `counts.extra == extra.len()`.
- `jumps: Vec<ReportJump>`: one entry per jump, with its kind, time, the first score note of the events before and after it, and their measure numbers.
- `ReportNote.attempt`: 1 for the first time a note's unfolded event is matched in the take (in time order), and one more for each earlier match of the same event, so notes played again after a restart carry 2 or higher.
- The lists are empty for `low_confidence` and `not_analysable` takes, like `notes`.
  Ear training withholds them with the rest of the report (`RatingRequired`).

## Guarantees for the silence rule (Principle I, FR-010, SC-007)

- The API takes audio only from a source that has finished (`attach_source`).
  There is no streaming input, no callback, no event and no observer.
- Until a take is `complete`, these all return `TakeNotComplete`: `start_analysis`, `take_report`, and anything else that could expose pitch, timing, position or correctness.
  `Take.media` is `None` during that time.
- `Analysis.progress` holds only a stage name and a fraction, and never any performance data.
- The engine calls `AudioSource::open` only from its worker and only for a `complete` take, and `prepare` is specified to read no audio.

## Errors

```rust
pub struct Error { pub kind: ErrorKind, pub message: String, pub detail: serde_json::Value }

#[non_exhaustive]
pub enum ErrorKind {
    InvalidArgument, NotFound, InvalidPath, InvalidScore, AmbiguousPart, DuplicateScore,
    ScoreInconsistent, TakeNotComplete, MediaAlreadyComplete, MediaInProgress, UndecodableMedia, NoAudioTrack,
    TooLarge, TooLong, Interrupted, SourceChanged, SourceNotFinished, AnalysisNotReady, RatingRequired,
    InvalidRating, RatingLocked, Internal,
}
```

`Error` implements `std::error::Error` and `Display`, and serialises as `$defs/Error` (`reason`, `message`, `detail`).
Messages are specific (FR-021).
For example, `NoAudioTrack` says "<file> contains video but no audio track to analyse", and `AnalysisNotReady` carries the latest job's state and progress in `detail`.

## CLI: `hindsight` (crate `hindsight-cli`)

The CLI is a thin layer over the API, for scripts (FR-002, SC-001).
State lives only in memory, so each invocation creates an engine, runs one workflow, prints one JSON document to stdout, and exits.

```text
hindsight run   --score PATH [--provenance hand_authored|publisher_musicxml]
                [--review-status S] [--part ID]
                --take PATH [--take PATH …] [--label TEXT …]
                [--ear-training --rating poor|average|above_average …]   # one --rating per --take, in order
                [--no-aggregate] [--pretty]
hindsight verify PATH [--part ID] [--pretty]                  # checks a score file, no analysis; prints ScoreSummary
hindsight score PATH [--part ID] [--notation] [--pretty]
                                                               # import only; prints Score (structure, status, consistency)
hindsight info  [--pretty]                                     # prints CliSystemInfo: SystemInfo plus the decoder versions from hindsight-io
```

- `verify` prints `$defs/ScoreSummary`, or the error.
  It exits `0` only for a readable score whose measures add up, and `1` otherwise.
  **stderr** says what is faulty in words: the error, or one line per measure that does not add up.
- `score` prints `$defs/Score`.
  With `--notation` it prints `$defs/ScoreWithNotation` instead: the same score under `score`, and the written notation under `notation`.
- `run` prints `$defs/RunOutput`.
  It imports the score, then for each take: creates it, attaches a `FileSource` over the file, runs the analysis (waiting for it), applies the rating if one is given, and builds the take report.
  Finally it builds the aggregate, unless `--no-aggregate` is passed.
  Progress lines go to **stderr** (stage and fraction only), and only after each take's media is complete.
- **Exit codes**:
  - `0`: the workflow ran.
    Per-take errors, `low_confidence` and `not_analysable` results appear in the output, not in the exit code.
  - `1`: score-level failure, with `error` set in the output.
  - `2`: usage error (clap).
- With `--ear-training` and a take missing its `--rating`, that take's `report` is null and its `error` is `rating_required`.
  This mirrors the API.

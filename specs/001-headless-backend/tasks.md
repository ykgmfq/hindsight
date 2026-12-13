---

description: "Task list for the Headless Backend feature"
---

# Tasks: Headless Backend

**Input**: Design documents from `/specs/001-headless-backend/`

**Prerequisites**: plan.md, spec.md, research.md (R1–R20), data-model.md, contracts/ (engine-api.md, hindsight-types.schema.json, omr-sidecar.schema.json), quickstart.md

**Tests**: INCLUDED. plan.md (Testing) specifies them, quickstart.md names one automated test per scenario, and the constitution requires pitch and timing tests with known ground truth (Technical Constraints) and fixture tests for any change to analysis or reference logic (Development Workflow).

**Organization**: Tasks are grouped by user story so each story can be implemented and tested on its own. Within a story, write the tests first and confirm they fail before the implementation.

## Format: `- [ ] [ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1–US5, as in spec.md
- Every task names its file(s). `research.md` entries are cited as R1–R20, `quickstart.md` scenarios as "scenario 1.2".

## Citation convention (data-model.md)

Field constraints live only in [data-model.md](./data-model.md) and are not repeated here. A task that implements constrained fields cites each one as `Entity.field`, meaning the row or heading of that name in data-model.md (for example `Score.review_history`, `Take.state`). `Report.<field>` covers the Common, Take report and Aggregate report field lists of the Report section. Where a task adds to or narrows a canonical rule, it says so.

## Path conventions

Cargo workspace from plan.md "Source Code". `CORE` = `crates/hindsight-core`, `CLI` = `crates/hindsight-cli`. Tests that drive the public API live in `CORE/tests/`; unit tests live next to the code in `#[cfg(test)]` modules, and each implementation task includes its own unit tests.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Cargo workspace, toolchain and dependencies.

- [X] T001 Create the workspace root `Cargo.toml` (`[workspace] members = ["crates/*"]`, resolver 3, `[workspace.package]` edition 2024, `[workspace.lints.rust] unsafe_code = "deny"`, and `opt-level = 2` for `[profile.dev]` and `[profile.test]` so the DSP integration tests run at usable speed) and `rust-toolchain.toml` pinned to the current stable release (read it with `rustc --version`; components `rustfmt`, `clippy`).
- [X] T002 Create `crates/hindsight-core/Cargo.toml` and an empty `crates/hindsight-core/src/lib.rs`. Dependencies are those in plan.md "Dependency justification" (`ffmpeg-next` 9.x, `roxmltree`, `zip`, `num-rational`, `realfft`, `serde` with `derive`, `serde_json`, `sha2`, `tempfile`, `thiserror`), plus `uuid` (v4) and `time` (see T005). Dev-dependencies: `jsonschema` with `default-features = false` (its default features pull in an HTTP client, which would break SC-009 and the R19 ban), `hound`, `rand_chacha`. Add a `test-hooks` feature (off by default) and enable it for the crate's own tests through a self dev-dependency `hindsight-core = { path = ".", features = ["test-hooks"] }`.
- [X] T003 [P] Create `crates/hindsight-cli/Cargo.toml` (binary `hindsight`; depends on `hindsight-core`, `clap` with `derive`, `serde_json`) and a stub `crates/hindsight-cli/src/main.rs`.
- [X] T004 [P] Append `target/` to `.gitignore` (the existing `*.wav` ignore stays, per plan.md) and add `rustfmt.toml` at the repo root.
- [X] T005 [P] Record the two dependencies the plan omitted in the plan.md "Dependency justification" table (Principle V): `uuid` for the `scr_`/`tak_`/`ana_`/`rep_` identifiers (data-model.md, opening section), and `time` for RFC 3339 UTC timestamps (hindsight-types.schema.json, description). Both need no networking and no async runtime.
- [X] T006 Verify the build prerequisites from quickstart.md ("Prerequisites"): `pkg-config --modversion libavformat libavcodec libswresample` prints three versions, and `cargo build --workspace` from the repo root (`Cargo.toml`) succeeds on the empty crates (this exercises the `ffmpeg-next` bindings and libclang).

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: the `Engine` shell, errors, ids, shared types, store and worker that every story builds on.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

- [X] T007 [P] Implement `Error`, `ErrorKind` (`#[non_exhaustive]`, every variant in engine-api.md "Errors") and `Result` in `crates/hindsight-core/src/error.rs`. Implement `std::error::Error` and `Display`, and serialise as `$defs/Error` (`reason` in snake_case, `message`, `detail`). Add helper constructors that take a specific message and `detail` (FR-021). Unit test: every variant's `reason` is in the schema's enum.
- [X] T008 [P] Implement the path guard in `crates/hindsight-core/src/paths.rs` (a small addition to the plan's file list). A function takes a `&Path` and returns an opened read-only `File` plus metadata, or `InvalidPath` with a specific message when the path is not absolute, does not exist, is not a regular file, or is not readable (data-model.md "Validation rules"; FR-008, R19). It never opens a file for writing. Both `import_score` and `attach_media` use it.
- [X] T009 Implement the identifier newtypes `ScoreId`, `TakeId`, `AnalysisId` and `ReportId` in `crates/hindsight-core/src/types.rs`: `scr_`/`tak_`/`ana_`/`rep_` followed by a UUIDv4 in hex (data-model.md `Score.id`, `Take.id`, `Analysis.id`, `Report.id`). They implement `FromStr` (a malformed id gives `InvalidArgument`), `Display`, serde, `Hash`, `Eq` and `Ord`. Add a generator that is the only source of randomness in the crate, and keep ids out of every analysis computation (R16).
- [X] T010 In `crates/hindsight-core/src/types.rs` add the shared value types from the schema: `ReviewStatus`, `Rational` (a `Ratio<i64>` serialised as `"3/2"`), `Timestamp` (RFC 3339 UTC through `time`), `Warning`, `Reason`, `Reference` (the constant `melodic-pythagorean-a`, version 1, name per `Report.reference`), `SystemInfo` (api_version, `ANALYSIS_VERSION`, reference, FFmpeg library versions), `Settings` (`Settings.ear_training_enabled`; `Settings.limits` is held in `EngineConfig`, T013) and serde rounding helpers for cents to 0.01, milliseconds to 0.1 and seconds to 0.0001 (R16). Unit tests: JSON round-trips, and the output validates against the schema `$defs`.
- [X] T011 Implement the in-memory `Store` in `crates/hindsight-core/src/store.rs` (R17): maps for scores, takes, analyses and reports behind one `RwLock`, with insertion order kept for `scores()` and `takes()`. Methods are short and never hold a lock across a file or CPU-heavy call. It sits behind a `Store` trait with a single in-memory implementation, so a later persistence feature can add SQLite (plan.md, Complexity Tracking). Also implement the work directory: a private temp directory (0700) removed on shutdown, or `EngineConfig.work_dir` when given.
- [X] T012 Implement the analysis worker in `crates/hindsight-core/src/worker.rs` (R17): one dedicated thread fed by an `mpsc` FIFO queue, a cancellation flag checked at stage boundaries, and a stage/fraction progress sink that writes `Analysis.progress` (data-model.md `Analysis.progress`) through the store. The job body is injected as a function pointer, and the real pipeline comes in T065. On shutdown it cancels queued jobs, stops the running job at its next stage boundary and joins the thread. Unit tests: FIFO order, cancellation, join on drop.
- [X] T013 Implement `API_VERSION`, `EngineConfig` (defaults per data-model.md `Settings.limits` and `Settings.ear_training_enabled`), and the cloneable, `Send + Sync` `Engine` in `crates/hindsight-core/src/lib.rs`: `new`, `shutdown` (also on last drop), `info`, the module declarations and the public re-exports. After shutdown every method returns `ErrorKind::Internal` with "engine shut down". The engine has no global state, so several instances can coexist. Unit tests: two engines are independent, and shutdown removes the work directory.
- [X] T014 [P] Create the integration-test support in `crates/hindsight-core/tests/support/mod.rs` and `crates/hindsight-core/tests/support/fixtures.rs`: fixture path resolution from `CARGO_MANIFEST_DIR`, `test_engine()` (temp work dir, default config), `wait_for_analysis(&Engine, &AnalysisId)`, and `assert_valid(def_name, &serde_json::Value)`, which compiles `contracts/hindsight-types.schema.json` once and validates against `#/$defs/<name>` (R18).

**Checkpoint**: Foundation ready. User story work can begin.

---

## Phase 3: User Story 1 - Import a score and see its status (Priority: P1) 🎯 MVP

**Goal**: import a MusicXML or MXL score (with an OMR sidecar when there is one), record provenance and review status, check consistency, unfold the playing order, derive sections, and list and read scores.

**Independent Test**: import the valid, bad-measure and OMR fixtures and check status, provenance, flags, unfolded order and sections (quickstart scenarios 1.1–1.6). Run `cargo test -p hindsight-core --test score_import --test score_unfold --test score_sections --test score_notes`.

### Fixtures and tests for User Story 1 (write first; they must fail before the implementation) ⚠️

- [X] T015 [P] [US1] Hand-write `crates/hindsight-core/tests/fixtures/scores/scale_g_major.musicxml` (one cello part, G major two octaves up and down, 4/4, about 16 bars; no rehearsal marks, bold titles or double barlines apart from the final barline; a few notes carry `<technical><string>` and `<fingering>`) and `bad_measure.musicxml` (the same piece with measure 5 overfull).
- [X] T016 [P] [US1] Create the OMR fixtures in `crates/hindsight-core/tests/fixtures/scores/`: sources under `src/omr_piece/` (`META-INF/container.xml`, `score.xml`), a built `omr_piece.mxl` (`zip -X`), `omr_piece.omr.json` (tool `Audiveris`, version `5.4.1`, `review_status: "checked"`, so the test proves the score still starts `unreviewed`), and `omr_bad.omr.json` (missing `tool_version`). Record the build commands in `tests/fixtures/scores/README.md`.
- [X] T017 [P] [US1] Hand-write `crates/hindsight-core/tests/fixtures/scores/repeats_endings.musicxml` (a repeat with 1st and 2nd endings, then D.C. al Fine) and `repeats_jumps.musicxml` (segno, D.S. al Coda), with the expected playing-order measure indices worked out by hand in `tests/fixtures/truth/repeats_endings.json` and `repeats_jumps.json`. Do not generate them with the code under test.
- [X] T018 [P] [US1] Hand-write the remaining fixtures in `crates/hindsight-core/tests/fixtures/scores/`:
  - `special_notes.musicxml`: ties, a chord, grace notes, a trill, a harmonic, a tuplet, `<transpose>` and a `<divisions>` change.
  - `multipart.musicxml`: a piano part and a cello part.
  - `ambiguous_parts.musicxml`: two unnamed parts.
  - `sections_marked.musicxml`: a rehearsal mark, a bold title word, a double barline and an unlabelled stretch.
  - `scale_g_major_edited.musicxml`: the same title as `scale_g_major.musicxml` with changed content.
- [X] T019 [P] [US1] Write `crates/hindsight-core/tests/score_import.rs`, covering scenarios 1.1, 1.2, 1.3 and 1.5 plus:
  - the error kinds `invalid_path`, `invalid_score`, `invalid_sidecar` and `ambiguous_part` (then resolved with `part_id`);
  - sidecar auto-detection and `source.sidecar_detected`;
  - `set_review_status` appending to the review history;
  - FR-008: bytes and modification time of the score and sidecar are unchanged after import, and import works from a read-only directory.
- [X] T020 [P] [US1] Write `crates/hindsight-core/tests/score_unfold.rs` (scenario 1.4 against the hand-derived truth files, the written measures staying unchanged, and a score whose structure cannot be unfolded falling back to written order with an `unfold_fallback` warning).
- [X] T021 [P] [US1] Write `crates/hindsight-core/tests/score_sections.rs` (scenario 1.6; each section source in R12; labels such as "mm. a–b"; `UnfoldedEvent.section_pass` numbering over repeats).
- [X] T022 [P] [US1] Write `crates/hindsight-core/tests/score_notes.rs` against `special_notes.musicxml`: ties merged, chord members `simultaneous`, grace notes, trill and harmonic notes carrying a `measure_excluded_reason`, exact rationals across the tuplet and the divisions change, transposition applied, and `string`, `fingering`, `position` and `subdivision` values per R13 and R14.

### Implementation for User Story 1

- [X] T023 [US1] Define the score model in `crates/hindsight-core/src/score/model.rs` as serialisable types named exactly as in the schema: data-model.md `Score.id`, `Score.title`, `Score.source`, `Score.part`, `Score.provenance`, `Score.review_status`, `Score.review_history`, `Score.consistency`, `Score.measures`, `Score.notes`, `Score.unfolded`, `Score.sections`, `Score.warnings`, `Score.imported_at`; `Provenance.kind`, `Provenance.omr_tool`, `Provenance.omr_tool_version`, `Provenance.source_pdf`, `Provenance.converted_at`, `Provenance.sidecar_review_status`, `Provenance.off_machine_uses`; `Measure.index`, `Measure.number`, `Measure.time_signature`, `Measure.expected_length`, `Measure.actual_length`, `Measure.implicit`, `Measure.barline_left`, `Measure.barline_right`, `Measure.jumps`, `Measure.section_id`; `ConsistencyIssue.measure_index`, `ConsistencyIssue.measure_number`, `ConsistencyIssue.voice`, `ConsistencyIssue.expected_length`, `ConsistencyIssue.actual_length`, `ConsistencyIssue.kind`; `ScoreNote.id`, `ScoreNote.measure_index`, `ScoreNote.voice`, `ScoreNote.offset`, `ScoreNote.duration`, `ScoreNote.pitch`, `ScoreNote.kind`, `ScoreNote.measure_excluded_reason`, `ScoreNote.string`, `ScoreNote.fingering`, `ScoreNote.position`, `ScoreNote.subdivision`, `ScoreNote.section_id`; `UnfoldedEvent.index`, `UnfoldedEvent.occurrence`, `UnfoldedEvent.note_ids`, `UnfoldedEvent.beat`, `UnfoldedEvent.section_pass`, `UnfoldedEvent.is_measure_start`; `Section.id`, `Section.label`, `Section.source`, `Section.first_measure_index`, `Section.last_measure_index`.
- [X] T024 [P] [US1] Implement sidecar parsing in `crates/hindsight-core/src/score/sidecar.rs`: it reads a `<name>.omr.json` (read-only) and checks it against `contracts/omr-sidecar.schema.json` by hand (`jsonschema` is dev-only). A violation gives `InvalidSidecar` naming the offending property, and unknown properties are ignored. It fills `Provenance.omr_tool`, `Provenance.omr_tool_version`, `Provenance.source_pdf`, `Provenance.converted_at` and `Provenance.sidecar_review_status`. Unit test: the fixture sidecars also validate (or fail) under `jsonschema`, so the hand-written check cannot drift.
- [X] T025 [P] [US1] Implement `.mxl` reading in `crates/hindsight-core/src/score/mxl.rs`: open the zip from memory, resolve the root file through `META-INF/container.xml`, and cap the total uncompressed size (decompression-bomb guard). An unreadable or malformed container gives `InvalidScore`.
- [X] T026 [P] [US1] Implement the marking derivations in `crates/hindsight-core/src/score/markings.rs` as pure functions over the model: `ScoreNote.string`, `ScoreNote.fingering` and `ScoreNote.position` (the closed-hand derivation in R13, only when both string and fingering are marked), `ScoreNote.subdivision` (R14), and `ScoreNote.measure_excluded_reason` (R4). Unit tests cover each position name, the open string, thumb position and every subdivision.
- [X] T027 [P] [US1] Implement the consistency check in `crates/hindsight-core/src/score/consistency.rs` per R5 (overfull, underfull exceptions, `<senza-misura>`), filling `Score.consistency` and `ConsistencyIssue.*`. Unit tests use hand-built measures for every exception.
- [X] T028 [US1] Implement the MusicXML parser in `crates/hindsight-core/src/score/musicxml.rs` (R4): it uses `roxmltree` with `allow_dtd` enabled (real MusicXML files carry a DOCTYPE; roxmltree never fetches it) and a nodes limit, and takes `Ratio<i64>` time across `<divisions>` changes, tuplets, `<backup>` and `<forward>`. It handles ties, chords, grace notes, `<transpose>`, the cello part choice (`AmbiguousPart` unless `part_id` is given), time signatures, barlines with repeats and endings, directions (rehearsal marks, bold words), `<sound>` jumps and technical markings. It fills `Score.part`, `Score.measures` and `Score.notes` and calls T026 and T027. Unit tests per element, on small inline XML.
- [X] T029 [US1] Implement section derivation in `crates/hindsight-core/src/score/sections.rs` (R12), filling `Section.*`, `Measure.section_id` and `ScoreNote.section_id`. The label rule is "mm. a–b" for unlabelled sections, and "Whole piece" when there are no marks.
- [X] T030 [US1] Implement unfolding in `crates/hindsight-core/src/score/unfold.rs` (R4 and R9, FR-007): repeats with any number of times, numbered endings, segno, coda, D.C., D.S., Fine and To Coda. It derives only from the score structure, never from OMR recognition. It fills `Score.unfolded` and `UnfoldedEvent.*` (including section pass numbers from T029). When the structure cannot be resolved it sets the written-order fallback and adds the `unfold_fallback` warning (`Score.unfolded` fallback flag, `Score.warnings`).
- [X] T031 [US1] Implement the import pipeline in `crates/hindsight-core/src/score/mod.rs`: read the bytes once (T008), take `Score.source` (path, format, size, SHA-256, sidecar fields), choose `Score.title`, detect or accept the sidecar, set `Score.provenance` (`Provenance.kind` is `omr` exactly when a sidecar is used; `Provenance.off_machine_uses` is always empty), set `Score.review_status` and `Score.review_history` (OMR always starts `unreviewed`; the client's value applies otherwise), run T028–T030, and set `Score.imported_at`. A score without a sidecar and without a declared provenance gives `InvalidArgument`. Note: import performs no locking work, so it never blocks other engine calls.
- [X] T032 [US1] In `crates/hindsight-core/src/types.rs` add `ScoreSummary`, `ImportScore`, `DeclaredProvenance` and `Include` (with `Include::ALL`) exactly as in engine-api.md "Request types", plus `Score` (summary plus the included structure) per schema `$defs/Score`.
- [X] T033 [US1] Add `import_score`, `scores`, `score` and `set_review_status` to `Engine` in `crates/hindsight-core/src/lib.rs`, with the duplicate rules in engine-api.md "import_score behaviour" (identical SHA-256 gives `DuplicateScore` with `detail.existing_score_id`; same title and different content gives a new score with a `name_conflict` warning) and an inconsistent score imported with `consistency.consistent = false`. `set_review_status` appends to `Score.review_history` (FR-005).
- [X] T034 [US1] Implement the `score` and `info` subcommands in `crates/hindsight-cli/src/main.rs` per engine-api.md "CLI" (`--sidecar`, `--part`, `--pretty`; exit codes 0, 1 and 2; one JSON document on stdout). `score` prints `$defs/Score` and `info` prints `$defs/SystemInfo`. Note: `$defs/Score` has no `api_version`, although the stability rules say every top-level document carries one. Print what the schema defines and raise the mismatch with the contract owner.
- [X] T035 [US1] Write `crates/hindsight-cli/tests/cli_run.rs` with the `score` and `info` cases (it runs the binary through `env!("CARGO_BIN_EXE_hindsight")`, with no extra test crate): output validates against the schema, the exit codes are 0 for success, 1 for a failed import and 2 for a usage error, and `score` prints `consistency.consistent = false` for `bad_measure.musicxml`.

**Checkpoint**: User Story 1 is fully functional and testable on its own (MVP candidate).

---

## Phase 4: User Story 2 - Store a take without any live feedback (Priority: P1)

**Goal**: accept a take only as a finished audio or video file, keep it unchanged, link it to its score, and expose nothing derived from the performance until it is complete.

**Independent Test**: attach FLAC, MP3, M4A, WebM/Opus and MP4 takes and check they are stored intact, then check that a take still receiving, or one whose attach failed, refuses analysis and reports with `take_not_complete` (quickstart scenarios 2.1–2.6). Run `cargo test -p hindsight-core --test take_media --test silence_rule`. Needs US1 (a take belongs to an imported score).

### Fixtures and tests for User Story 2 (write first; they must fail before the implementation) ⚠️

- [X] T036 [P] [US2] Create `crates/hindsight-core/tests/fixtures/media/make_fixtures.sh` and `README.md`, and commit the outputs. The script uses `ffmpeg -f lavfi` tones for short FLAC, MP3, M4A (AAC), WebM (Opus), MP4 (video and audio), MP4 without audio, MKV with two audio tracks (the second flagged `default`), and a corrupt file made by truncating real media (R18). The README records the exact commands.
- [X] T037 [P] [US2] Write `crates/hindsight-core/tests/take_media.rs`, covering scenarios 2.1–2.4 and 2.6 plus:
  - `Take.last_media_error` set on failure and cleared on success;
  - the `invalid_path`, `media_already_complete`, `media_in_progress`, `too_large` and `too_long` errors (limits from `EngineConfig`);
  - `MediaInfo.stored_path` read-only (0400) inside a private work directory (0700), and the user's source file untouched (FR-008);
  - work directory removed on `shutdown`;
  - `takes()` oldest first.

  Scenarios 2.5 and 2.6 use the throttled-copy hook from T042.
- [X] T038 [P] [US2] Write `crates/hindsight-core/tests/silence_rule.rs` (scenario 2.5, SC-007): during a throttled `attach_media` on one thread, another thread calls `start_analysis`, `take_report` and `take`, and gets `take_not_complete`, `take_not_complete`, and a `receiving` take with `media = None`. Repeat after a failed attach (`no_audio_track`). Also assert the serialised `Take` in state `receiving` carries no media or performance fields.

### Implementation for User Story 2

- [X] T039 [US2] In `crates/hindsight-core/src/types.rs` add `Take`, `TakeState`, `MediaInfo` and `AudioTrack` per schema: data-model.md `Take.id`, `Take.score_id`, `Take.label`, `Take.state`, `Take.created_at`, `Take.completed_at`, `Take.last_media_error`, `Take.media_in_progress`, `Take.media`, `Take.rating`, `Take.analysis_ids`; `MediaInfo.source_path`, `MediaInfo.stored_path`, `MediaInfo.size_bytes`, `MediaInfo.sha256`, `MediaInfo.container`, `MediaInfo.duration_seconds`, `MediaInfo.has_video`, `MediaInfo.audio_track_count`, `MediaInfo.audio_track`.
- [X] T040 [P] [US2] Implement the copy in `crates/hindsight-core/src/media/copy.rs` (R20, "Take media by path"): stream the source into the work directory while hashing (`MediaInfo.sha256`, `MediaInfo.size_bytes`), refuse early and mid-copy past the size limit (`TooLarge`), compare the source's size and modification time before and after (`SourceChanged`), map read failures to `Interrupted`, delete any partial copy, and make the finished copy read-only. A per-chunk delay hook exists only under `feature = "test-hooks"`.
- [X] T041 [P] [US2] Implement the probe in `crates/hindsight-core/src/media/probe.rs` (R3, R20): initialise FFmpeg once, open with `protocol_whitelist=file`, read the container only, choose the audio stream (default disposition, else the first audio stream) and fill `MediaInfo.container`, `MediaInfo.duration_seconds`, `MediaInfo.has_video`, `MediaInfo.audio_track_count` and `MediaInfo.audio_track` (including its selection reason). Open the codec to prove it can be decoded, but decode no packets, because nothing derived from the performance may exist yet (data-model.md "State transitions"). Errors: `UndecodableMedia`, `NoAudioTrack` ("contains video but no audio track to analyse"), `TooLong`.
- [X] T042 [US2] Add `create_take`, `attach_media`, `take` and `takes` to `Engine` in `crates/hindsight-core/src/lib.rs`. `attach_media` follows data-model.md "State transitions": set `Take.media_in_progress` (a second call gets `MediaInProgress`), copy and probe without holding a lock, and commit `Take.state = complete`, `Take.completed_at` and `Take.media` in one step, only when copy, unchanged source and probe all succeed. Otherwise the take stays `receiving` and `Take.last_media_error` is set. Add one internal `require_complete(take)` guard that returns `TakeNotComplete` and is the only gate used by every later analysis or report call. Under `test-hooks`, add `#[doc(hidden)] Engine::__set_copy_throttle(Duration)`, which T040 uses. Because T038 must call `start_analysis` and `take_report` (T066 and T077 add them in full) and `analyses` (T066), this task adds `analyses` in full and gate-only versions of the other two: they call `require_complete` and then return `Internal` ("not implemented yet"). T066 and T077 replace those bodies.

**Checkpoint**: User Stories 1 and 2 both work independently. This completes the P1 scope.

---

## Phase 5: User Story 3 - Analyse a completed take against the score (Priority: P2)

**Goal**: on the engine's worker thread, detect pitch and onsets, estimate the tuning offset, align the take to the unfolded score (tolerating restarts, skips and wrong notes), compute per-note deviations and tempo, and store a deterministic, re-runnable result.

**Independent Test**: analyse the synthetic fixture takes (clean, restart, skip, wrong notes, offsets, double stops, different piece, silence) and check matches, tolerances, digests and confidence (quickstart scenarios 3.1–3.10). Run `cargo test -p hindsight-core --test analysis_accuracy --test analysis_tuning --test analysis_determinism --test analysis_confidence --test analysis_edge --test concurrency`. Needs US1 and US2.

### Test support and tests for User Story 3 (write first; they must fail before the implementation) ⚠️

- [X] T043 [P] [US3] Implement the seeded tone synthesiser in `crates/hindsight-core/tests/support/synth.rs` (R18): harmonic tones with ADSR envelopes and vibrato, per-note cents offset, a global tuning offset, onset jitter, tempo drift, noise from `rand_chacha`, WAV output through `hound` to a temp directory (never committed, since `*.wav` is ignored).
- [X] T044 [US3] Implement the performance planner in `crates/hindsight-core/tests/support/performance.rs`. It takes a public-API `Score` (from `Engine::score`) and a `PerformanceSpec` (restart at a measure, skipped bars, wrong notes, double stops, drift, offset, per-note deviations, silence, a different piece, a long take) and produces samples plus a ground-truth struct (`Truth`, serialisable to JSON) giving, per played note, the event index, onset, true cents and true deviation. The ground truth comes from the spec, never from the code under test.
- [X] T045 [P] [US3] Hand-write the analysis score fixtures in `crates/hindsight-core/tests/fixtures/scores/`: `double_stops.musicxml` (double stops between single notes), `other_piece.musicxml` (a different piece in a similar range) and `suite_prelude.musicxml` (about 40 measures of dense sixteenths, for SC-002).
- [X] T046 [P] [US3] Write `crates/hindsight-core/tests/analysis_accuracy.rs` for scenarios 3.1, 3.2, 3.3, 3.5 and 3.9 (≥ 95 % matched, ±5 cents, ±20 ms, jump kind and time, exactly the wrong notes marked, `excluded_counts.simultaneous`, `score_review_status`).
- [X] T047 [P] [US3] Write `crates/hindsight-core/tests/analysis_tuning.rs` (scenario 3.4: offsets of −35 and +140 cents give `tuning_offset_cents` within 3 cents and per-note deviations still within 5 cents; also one offset beyond a semitone in the other direction).
- [X] T048 [P] [US3] Write `crates/hindsight-core/tests/analysis_determinism.rs` (scenario 3.6 / SC-006): two runs give identical `result_digest`; a re-run creates a new `Analysis` and leaves the earlier one untouched; a changed `analysis_version` is the only thing that may change the digest.
- [ ] T049 [P] [US3] Write `crates/hindsight-core/tests/analysis_confidence.rs` (scenario 3.7 / SC-011, and the R15 calibration criteria: every right-piece take, including restarts, skips and wrong notes, has confidence ≥ 0.80, and every different-piece take ≤ 0.40).
- [X] T050 [P] [US3] Write `crates/hindsight-core/tests/analysis_edge.rs`: scenario 3.8 (silent and 0.4 s takes give `not_analysable` with `silent` and `too_short`, and the take is kept), `no_pitched_notes`, `score_inconsistent` refusal on `bad_measure.musicxml` (scenario 1.2), and a video container whose audio is analysed through the default-track rule.
- [X] T051 [P] [US3] Write `crates/hindsight-core/tests/concurrency.rs` (scenario 3.10 / FR-022): while a long analysis runs, 100 calls each to `scores()` and `take()` from another thread return in < 50 ms, the job finishes after the starting thread has ended, and `shutdown` mid-job stops cleanly. Use a take long enough to outlast the calls (about 2 minutes of audio; the 5-minute case lives in `perf.rs`, T087).

### Implementation for User Story 3

- [X] T052 [US3] In `crates/hindsight-core/src/types.rs` add `Analysis`, `AnalysisState`, `Progress`, `Versions`, `Outcome`, `AnalysisResult`, `Match`, `Jump`, `Tempo`, `SectionPassTempo`, `ExcludedCounts` and `ExtraNote` per schema: data-model.md `Analysis.id`, `Analysis.take_id`, `Analysis.score_id`, `Analysis.state`, `Analysis.progress`, `Analysis.versions`, `Analysis.score_review_status`, `Analysis.outcome`, `Analysis.outcome_reason`, `Analysis.error`, `Analysis.queued_at`, `Analysis.started_at`, `Analysis.finished_at`, `Analysis.result`, `Analysis.result_digest`; `AnalysisResult.duration_seconds`, `AnalysisResult.tuning_offset_cents`, `AnalysisResult.alignment`, `AnalysisResult.tempo`, `AnalysisResult.matches`, `AnalysisResult.extra_notes`, `AnalysisResult.missed_event_indices`, `AnalysisResult.excluded_counts`.
- [X] T053 [P] [US3] Implement the intonation reference in `crates/hindsight-core/src/report/reference.rs` (R10): reference cents for a written spelling (equal temperament plus 1.955 cents per fifth from A) and the `Reference` constant. Unit tests use the R10 examples (C♯ +7.8, D♭ −15.6, F −7.8, E +2.0, open strings C/G/D/A at −5.9/−3.9/−2.0/0).
- [X] T054 [P] [US3] Implement decoding in `crates/hindsight-core/src/media/decode.rs` (R3, R6, R16): decode only the audio stream chosen at attach time from `MediaInfo.stored_path`, downmix and resample to mono f32 at 22 050 Hz through swresample, drop video packets unread, report decode progress, and give the same samples for the same bytes. Record the libavcodec version for `Analysis.versions`. A failure maps to the `decode_error` reason (T065).
- [X] T055 [P] [US3] Implement pYIN in `crates/hindsight-core/src/analysis/pyin.rs` (R6): frame 2048, hop 256, fmin 50 Hz, fmax 1 800 Hz, 100 thresholds with the Beta(2, 18) prior, the YIN difference function by `realfft`, and an HMM over 10-cent pitch bins with voiced and unvoiced states decoded by Viterbi. Expose the per-frame YIN trough for T056. Single-threaded and with fixed FFT sizes (R16). Unit tests on synthetic tones, including a low C2 played about 4 semitones flat.
- [X] T056 [US3] Implement the continuous refinement in `crates/hindsight-core/src/analysis/refine.rs` (R6): parabolic interpolation of the YIN trough nearest the pYIN period, giving sub-cent f0 in cents. Unit test: steady tones are recovered well inside the 5-cent tolerance of SC-005.
- [X] T057 [P] [US3] Implement onset detection in `crates/hindsight-core/src/analysis/onset.rs` (R7): log-magnitude spectral flux, half-wave rectified, with an adaptive median threshold and peak picking, as an onset envelope with its peaks.
- [X] T058 [US3] Implement note segmentation in `crates/hindsight-core/src/analysis/segment.rs` (R7): boundaries from voicing onsets, pitch changes and envelope peaks, onset time traced back to the attack start, and note pitch as the median over the stable part (R6). Segments carry onset, offset, median cents and voiced share. Unit tests: legato changes, repeated pitches and vibrato.
- [X] T059 [US3] Implement alignment in `crates/hindsight-core/src/analysis/align.rs` (R9): Viterbi over (performed note, unfolded event) with advance, stay, skip-forward and jumps to any `UnfoldedEvent.is_measure_start` target; Cauchy emission cost on cents; `simultaneous` and grace events as wildcards; the second-pass inter-onset cost; lowest-index tie-breaking. It classifies matches as `correct` or `wrong_pitch` (beyond ±50 cents), extra notes and missed events, and returns the jumps as `AnalysisResult.alignment` jump entries. Unit tests: restart, skip, missing repeat, wrong notes, and a wildcard double stop.
- [X] T060 [US3] Implement tuning estimation in `crates/hindsight-core/src/analysis/tuning.rs` (R8): the coarse offset by circular mean, one alignment per candidate `coarse + 100·k` for k from −2 to 2, the best candidate kept, and the final offset as the median of matched deviations. It fills `AnalysisResult.tuning_offset_cents`.
- [X] T061 [US3] Implement confidence in `crates/hindsight-core/src/analysis/confidence.rs` (R15): the anchored-match share, the constant threshold 0.60, and the low-confidence reason text. It fills `AnalysisResult.alignment`.
- [X] T062 [P] [US3] Implement per-note intonation in `crates/hindsight-core/src/report/intonation.rs`: `AnalysisResult.matches` fields `reference_cents`, `measured_cents` and `deviation_cents` (after removing the tuning offset, FR-013), left out for `wrong_pitch` notes, and the `after_shift` flag per R13.
- [X] T063 [P] [US3] Implement the tempo model in `crates/hindsight-core/src/report/rhythm.rs` (R11): runs split at jumps and section passes, a per-run quadratic fit (linear for 3 notes, `rhythm_unfitted` below that), the pooled overall tempo, `onset_deviation_ms` as the residual, and `AnalysisResult.tempo` (overall qpm and per-pass drift). Unit tests: a 10 % speed-up is absorbed by the fit, and restarts never stretch a fit across a jump.
- [X] T064 [P] [US3] Implement the digest in `crates/hindsight-core/src/analysis/digest.rs` (R16): canonical JSON (sorted keys, rounded floats from T010) hashed with SHA-256 into `Analysis.result_digest`. Unit test: key order does not change it.
- [X] T065 [US3] Implement the pipeline in `crates/hindsight-core/src/analysis/pipeline.rs`, with the `ANALYSIS_VERSION` constant: stages `decoding`, `pitch`, `onsets`, `aligning`, `reporting`, `done` with progress and a cancellation check at each stage boundary; the `not_analysable` rules from R20 ("Not analysable") with reasons `too_short`, `silent`, `no_pitched_notes` and `decode_error`; `low_confidence` leaving `Match.deviation_cents` and `Match.onset_deviation_ms` null (FR-011a); `AnalysisResult.excluded_counts` by reason (FR-011); and the digest. It is a pure function of its inputs (R16).
- [X] T066 [US3] Add `start_analysis`, `analysis` and `analyses` to `Engine` (replacing the gate-only `start_analysis` from T042; `analysis` and `analyses` exist already) in `crates/hindsight-core/src/lib.rs` and plug T065 into the worker (T012). `start_analysis` checks the take with `require_complete` (T042) and the score for `ScoreInconsistent`, snapshots `Analysis.score_review_status` and `Analysis.versions`, appends to `Take.analysis_ids`, and returns the queued `Analysis` without blocking. The worker updates `Analysis.state`, `Analysis.queued_at`, `Analysis.started_at` and `Analysis.finished_at`, moves the take to `analysed` on the first success, and records internal errors in `Analysis.error` with state `failed` and the take unchanged. `analyses(take)` returns each `result` as `None`.

**Checkpoint**: User Stories 1–3 work independently. Run the six analysis test files.

---

## Phase 6: User Story 4 - Intonation and rhythm reports (Priority: P2)

**Goal**: build immutable take reports and one-score aggregate reports, grouped by pitch, string, position, section and subdivision with n, phrased as findings, naming the reference and the score's review status. Give scripts a complete `hindsight run` workflow.

**Independent Test**: build reports from fixture takes with known deviations and check figures against the ground truth, the named reference, n everywhere, and the unreviewed notice (quickstart scenarios 4.1–4.7, plus the script walkthrough). Run `cargo test -p hindsight-core --test report_take --test report_rhythm --test report_aggregate --test contract_types` and `cargo test -p hindsight-cli`. Needs US3.

### Fixtures and tests for User Story 4 (write first; they must fail before the implementation) ⚠️

- [X] T067 [P] [US4] Hand-write `crates/hindsight-core/tests/fixtures/scores/etude_marked.musicxml` (rehearsal-mark sections, string and fingering markings on part of the notes, C#4 on the A string after shifts, beats, halves, quarters and triplets) and the matching `PerformanceSpec` presets in `crates/hindsight-core/tests/support/performance.rs`, with known per-note deviations (C#4 about −18 cents).
- [X] T068 [P] [US4] Write `crates/hindsight-core/tests/report_take.rs`, covering scenarios 4.1 and 4.3 plus: the `low_confidence` and `not_analysable` report shapes, `analysis_not_ready` while a job is queued or running (with state and progress in `detail`), and report immutability (the same record is returned until the analysis or the review status changes, and an old report is still fetchable by id with its old status).
- [X] T069 [P] [US4] Write `crates/hindsight-core/tests/report_rhythm.rs` (scenario 4.4: a 10 % speed-up across a section gives `drift_percent` ≈ +10 for that pass, while per-note onset deviations stay within 20 ms of truth).
- [X] T070 [P] [US4] Write `crates/hindsight-core/tests/report_aggregate.rs`, covering scenarios 4.2, 4.5 and 4.6 plus: a different-piece take left out and counted under `excluded.low_confidence` (SC-011), `not_analysable` and `not_analysed` takes counted, only takes of the one score used, and the analysis versions listed.
- [X] T071 [P] [US4] Write `crates/hindsight-core/tests/contract_types.rs` (scenario 4.7 / SC-008): serialise every public result and error type produced by the engine (Score, Take, Analysis, TakeReport, AggregateReport, Error, SystemInfo) and validate each with `assert_valid`; assert that every report has `reference`, `n` on every `GroupStat` and `score_review_status`.

### Implementation for User Story 4

- [X] T072 [US4] In `crates/hindsight-core/src/types.rs` add the report types per schema: `Report`, `TakeReport`, `AggregateReport`, `ReportNote`, `Groups`, `GroupStat`, `Stat` and `Finding`. Fields: data-model.md `Report.id`, `Report.kind`, `Report.score_id`, `Report.created_at`, `Report.reference`, `Report.score_review_status`, `Report.unreviewed_notice`, `Report.groups`, `Report.grouping_exclusions`, `Report.findings`, `Report.low_sample`, `Report.methods`, `Report.take_id`, `Report.analysis_id`, `Report.outcome`, `Report.outcome_reason`, `Report.tuning_offset_cents`, `Report.alignment`, `Report.tempo`, `Report.notes`, `Report.counts`, `Report.rating`, `Report.included`, `Report.excluded`, `Report.takes_total`; and for the nested types, `GroupStat.key`, `GroupStat.intonation`, `GroupStat.rhythm`, `Finding.kind`, `Finding.text`, `Finding.group`, `Finding.mean`, `Finding.unit`, `Finding.n`, `Finding.takes`, `Finding.qualifiers`. `Report.rating` is filled in T084.
- [X] T073 [P] [US4] Implement grouping in `crates/hindsight-core/src/report/groups.rs` (R14): `Report.groups` by pitch spelling, string, position, section and subdivision, each `GroupStat` with n, mean, median, sd and se for intonation and rhythm (null where n is 0). Notes with no string marking or position are left out of those groups and counted in `Report.grouping_exclusions` (FR-015). Wrong-pitch notes count for rhythm only.
- [X] T074 [US4] Implement findings in `crates/hindsight-core/src/report/findings.rs` (R14): the thresholds, the template wording, the "mostly on the A string" and "after a shift" qualifiers, deterministic order, and `Report.findings` and `Report.low_sample`. Aggregates also need samples from at least 2 takes. Unit tests include the wording in FR-016.
- [X] T075 [US4] Implement the take report in `crates/hindsight-core/src/report/take.rs`: build `TakeReport` from an `Analysis` and the score's current review status, filling `Report.reference`, `Report.score_review_status`, `Report.unreviewed_notice` (non-null whenever the status is `unreviewed`, FR-017), `Report.methods` and the take fields. For `low_confidence`, `Report.notes`, `Report.groups` and `Report.findings` are empty and `Report.outcome_reason` explains why. For `not_analysable`, only the common fields are filled.
- [X] T076 [US4] Implement the aggregate in `crates/hindsight-core/src/report/aggregate.rs`: `Report.included` (each take's latest successful `analysed` analysis), `Report.excluded` (`low_confidence`, `not_analysable`, `not_analysed`, `unrated`; always present), `Report.takes_total`, the groups and findings for those takes, and per-section drift for `by_section`. It covers one score only (FR-015).
- [X] T077 [US4] Add `take_report` (replacing the gate-only version from T042), `aggregate_report` and `report` to `Engine` in `crates/hindsight-core/src/lib.rs`: `take_report` checks `require_complete`, uses the latest successful analysis (`AnalysisNotReady` otherwise), and returns the existing record when neither the analysis nor the score's review status has changed. Reports are stored immutably with their own `Report.id`. `report(id)` returns any earlier report unchanged.
- [X] T078 [US4] Implement `hindsight run` in `crates/hindsight-cli/src/main.rs` per engine-api.md "CLI" (all flags except the ear-training ones, which T085 adds): import, then for each take create, attach, analyse (polling `analysis(id)`), report, and finally the aggregate unless `--no-aggregate`. It prints `$defs/RunOutput`, puts per-take failures in that take's `error`, and exits 1 with the top-level `error` for a score-level failure. Progress lines go to stderr, as stage and fraction only, and only after that take's media is complete (Principle I).
- [X] T079 [P] [US4] Write the library example `crates/hindsight-core/examples/score_to_report.rs`: import, create, attach, analyse, report, using only the public API (SC-001), the way a GUI would.
- [X] T080 [P] [US4] Write the ignored generator `crates/hindsight-core/tests/gen_media_sources.rs` (it writes the synthesised takes `scale_g_major.wav` and `scale_g_major_restart.wav` to `HINDSIGHT_FIXTURE_OUT`), extend `tests/fixtures/media/make_fixtures.sh` to transcode them to `scale_g_major.m4a` and `scale_g_major_restart.webm`, and commit the two outputs (the quickstart walkthrough uses them).
- [X] T081 [US4] Extend `crates/hindsight-cli/tests/cli_run.rs` with `run` end to end on the T080 fixtures (SC-001): exit code 0, `RunOutput` valid against the schema, one report per take plus the aggregate, stderr progress lines hold only stage and fraction, and a bad take path appears as that take's `error` while the rest of the run completes.

**Checkpoint**: User Stories 1–4 work independently, and a script can go from import to aggregate with `hindsight run`.

---

## Phase 7: User Story 5 - Self-rating before the report (Priority: P3)

**Goal**: with ear training on, accept a three-level rating, withhold the report until it exists, then return both and lock the rating.

**Independent Test**: with ear training on, a report request without a rating is refused, and after a rating the report comes back with it (quickstart scenarios 5.1–5.5). Run `cargo test -p hindsight-core --test ear_training`. Needs US4.

### Tests for User Story 5 (write first; they must fail before the implementation) ⚠️

- [X] T082 [P] [US5] Write `crates/hindsight-core/tests/ear_training.rs` for scenarios 5.1–5.5, plus: toggling through `set_settings`, a rating allowed in any take state, the aggregate leaving unrated takes out while ear training is on and counting them in `excluded.unrated`, and the CLI-visible `rating_required` message naming `poor`, `average` and `above_average`.

### Implementation for User Story 5

- [X] T083 [US5] In `crates/hindsight-core/src/types.rs` add `Rating` (`poor`, `average`, `above_average`; `FromStr` returns `InvalidRating`, whose message names the allowed values), `SelfRating` (data-model.md `SelfRating.value`, `SelfRating.rated_at`, `SelfRating.locked`) and `SettingsUpdate` (engine-api.md).
- [X] T084 [US5] Add `settings`, `set_settings` and `set_rating` to `Engine` in `crates/hindsight-core/src/lib.rs`, store the rating in `Take.rating`, and extend `take_report` (T077) and `report/aggregate.rs` (T076): with ear training on, a missing rating gives `RatingRequired`, the first returned report sets `SelfRating.locked` (later changes give `RatingLocked`), `Report.rating` is filled only when ear training was on, and unrated takes go into `Report.excluded` (`unrated`).
- [X] T085 [US5] Add `--ear-training` and one `--rating` per `--take` (in order) to `hindsight run` in `crates/hindsight-cli/src/main.rs`; a take without its rating gets `report = null` and `error.reason = rating_required`. Extend `crates/hindsight-cli/tests/cli_run.rs` with both cases.

**Checkpoint**: All five user stories work independently.

---

## Phase 8: Polish & Cross-Cutting Concerns

**Purpose**: contract enforcement, performance, privacy checks, documentation and calibration across stories.

- [ ] T086 [P] Write `crates/hindsight-core/tests/api_snapshot.rs` (scenario 2.7): pin every method signature in engine-api.md by coercing `Engine::<method>` to a typed fn pointer, parse the method table in `contracts/engine-api.md` and fail if the names differ in either direction, and fail if any public signature takes a callback, channel or stream (`Fn`, `Sender`, `Receiver`, `Stream`). Ignore items named `__*` (test hooks).
- [ ] T087 [P] Write `crates/hindsight-core/tests/perf.rs` with `#[ignore]` tests: import of `suite_prelude.musicxml` in < 5 s (SC-002), and analysis of a synthetic 5-minute take in no more than 5 minutes, printing the actual times (SC-003; the design target is < 30 s).
- [ ] T088 [P] Write `scripts/check-no-network.sh` (SC-009, R19): build the CLI, run `hindsight run` on fixtures under `strace -f -qq -e trace=socket` and fail if an `AF_INET` or `AF_INET6` socket is created, then run it again under `unshare -rn` and require success.
- [X] T089 [P] Write `scripts/check-banned-deps.sh` (R19): fail if `cargo tree -e normal --workspace` lists any HTTP client or server, async runtime with networking, or telemetry or crash-reporting crate (a deny-list in the script, one name per line).
- [X] T090 [P] Add `.github/workflows/ci.yml` (the repository's remote is on GitHub): jobs for `cargo fmt --check`, `cargo clippy --workspace -- -D warnings`, `cargo test --workspace` (with FFmpeg 6–8 dev libraries and libclang installed), `no-network` (T088) and `banned-deps` (T089).
- [ ] T091 Calibrate the constants (plan.md follow-up 4, R14, R15): run the fixtures, check the alignment-confidence threshold (0.60) and the finding thresholds against the criteria in `analysis_confidence.rs` and `report_aggregate.rs`, change them in `crates/hindsight-core/src/analysis/confidence.rs` and `report/findings.rs` if the fixtures show otherwise, and bump `ANALYSIS_VERSION` if anything changes.
- [ ] T092 [P] Document the public API: crate-level and item-level rustdoc in `crates/hindsight-core/src/lib.rs` and the public modules, agreeing with `specs/001-headless-backend/contracts/engine-api.md` (`#![warn(missing_docs)]`, a clean `cargo doc --no-deps`), including the blocking and non-blocking notes and the silence-rule guarantees.
- [X] T093 [P] Refresh plan.md "Constitution Check" and "Complexity Tracking": constitution v1.2.0 now requires a compiled language, a single process and in-process calls, so the Rust and no-web-app rows are compliant and no longer deviations, and the "proposed stack" row no longer applies (see the Sync Impact Report in `.specify/memory/constitution.md`).
- [X] T094 [P] Add build, test and CLI usage notes to `README.md` (prerequisites and commands from quickstart.md; link to it).
- [ ] T095 Run `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings` over `crates/` and fix what they report.
- [ ] T096 Run the full validation in `specs/001-headless-backend/quickstart.md`: build and test commands, the script walkthrough, the performance tests, and both network checks. Fix any discrepancy between the quickstart and the code.

---

## Dependencies & Execution Order

### Phase dependencies

- **Setup (Phase 1)**: no dependencies.
- **Foundational (Phase 2)**: depends on Setup, and blocks all user stories.
- **User stories (Phases 3–7)**: all depend on Foundational.
- **Polish (Phase 8)**: depends on the stories being complete (T086 needs every `Engine` method; T091 needs the fixtures and tests of US3 and US4).

### User story dependencies

- **US1 (P1)**: starts after Foundational. No other story needed.
- **US2 (P1)**: starts after Foundational, but its tests need an imported score, so it uses `import_score` from US1.
- **US3 (P2)**: needs US1 (the unfolded score) and US2 (completed takes).
- **US4 (P2)**: needs US3 (analyses to report on).
- **US5 (P3)**: needs US4 (it gates `take_report`).

### Within each story

- Tests and fixtures first, and they must fail before the implementation.
- Model and types before the parsers and algorithms that fill them; algorithms before the pipeline; the pipeline before the `Engine` methods; `Engine` methods before the CLI.
- Tasks that edit the same file (`types.rs`, `lib.rs`, `cli/src/main.rs`, `cli_run.rs`, `performance.rs`) are not marked [P] and run in task order.

### Specific orderings

- T009 → T010 (same file); T013 needs T007, T009–T012.
- US1: T023 first; T028 needs T023, T026, T027; T029 before T030; T031 needs T024, T025, T028–T030; T033 needs T031, T032.
- US2: T042 needs T039–T041; T037 and T038 use the hook from T042.
- US3: T043 → T044; T056 needs T055; T058 needs T056, T057; T059 needs T053; T060 needs T059; T065 needs T052–T064; T066 needs T065.
- US4: T075–T076 need T072–T074; T077 needs T075–T076; T078 needs T077.
- US5: T084 edits T077 and T076; T085 edits T078.

## Parallel Opportunities

- **Setup**: T003, T004 and T005 together after T001.
- **Foundational**: T007, T008 and T014 together; T009 and T010 follow in order.
- **US1**: fixtures T015–T018 together; tests T019–T022 together; then T024, T025, T026 and T027 together.
- **US2**: T036, T037 and T038 together; then T040 and T041 together.
- **US3**: T043, T045 and the six test files T046–T051 together once the synth exists; then T053, T054, T055, T057, T062, T063 and T064 together.
- **US4**: T067–T071 together; then T073 alone before T074; T079 and T080 together.
- **Polish**: T086–T090, T092–T094 together.

### Parallel example: User Story 1

```text
# Fixtures, together:
Task: "T015 scale_g_major.musicxml and bad_measure.musicxml in crates/hindsight-core/tests/fixtures/scores/"
Task: "T016 OMR fixtures in crates/hindsight-core/tests/fixtures/scores/"
Task: "T017 repeats_endings.musicxml, repeats_jumps.musicxml and truth in crates/hindsight-core/tests/fixtures/"
Task: "T018 special_notes, multipart, ambiguous_parts, sections_marked, edited score in crates/hindsight-core/tests/fixtures/scores/"

# Parsers and checks, together, once T023 is done:
Task: "T024 sidecar.rs"   Task: "T025 mxl.rs"   Task: "T026 markings.rs"   Task: "T027 consistency.rs"
```

### Parallel example: User Story 3

```text
# After T043/T044 (synth and planner):
Task: "T046 analysis_accuracy.rs"   Task: "T047 analysis_tuning.rs"   Task: "T048 analysis_determinism.rs"
Task: "T049 analysis_confidence.rs"  Task: "T050 analysis_edge.rs"      Task: "T051 concurrency.rs"

# Independent DSP modules:
Task: "T053 reference.rs"   Task: "T054 decode.rs"   Task: "T055 pyin.rs"   Task: "T057 onset.rs"
Task: "T062 intonation.rs"  Task: "T063 rhythm.rs"   Task: "T064 digest.rs"
```

---

## Implementation Strategy

### MVP first (User Story 1, then US2)

1. Phase 1 Setup, then Phase 2 Foundational.
2. Phase 3 (US1). **Stop and validate**: `score_import`, `score_unfold`, `score_sections`, `score_notes` and the CLI `score` command. This alone is a usable increment: a trustworthy, flagged score.
3. Phase 4 (US2) completes the P1 scope: takes stored with no live feedback. Validate with `take_media` and `silence_rule`.

### Incremental delivery

1. Setup + Foundational gives an engine shell.
2. US1 then US2 give scores and takes (P1).
3. US3 adds analysis. Run the accuracy, tuning, determinism and confidence suites before moving on (the constitution's ground-truth requirement).
4. US4 adds reports and the `hindsight run` script path. At this point SC-001 is met.
5. US5 adds ear training (P3).
6. Polish adds the API snapshot, performance, privacy checks and calibration.

### Parallel team strategy

After Foundational, one developer takes US1 and US2 (they share the import path), a second builds the DSP modules of US3 (T053–T064 need only the model types) and the test synthesiser, and a third prepares the report modules of US4 against hand-built `AnalysisResult` values.

---

## Notes

- [P] tasks touch different files and have no dependency on unfinished tasks.
- [Story] labels map each task to a user story. Setup, Foundational and Polish tasks have none.
- Verify tests fail before implementing, and commit after each task or logical group.
- Nothing derived from the performance may exist before a take is complete (Principle I): every analysis or report call goes through `require_complete` (T042), and CLI progress lines are printed only after a take's media is complete.
- Analysis code is single-threaded and uses no randomness (R16). Randomness is confined to id generation (T009) and the seeded test synthesiser (T043).

# Headless Backend

**Status**: Living spec (delivered 2026-12-14)
**Origin**: 001-headless-backend

This is the contract for Hindsight's engine.
Change it first when behaviour changes, then change the code and tests.
Requirement and criterion numbers are stable identifiers: do not renumber them.
Design rationale is in the ADRs listed under [Related decisions](#related-decisions).

## Overview

Hindsight's engine has no user interface of its own.
It runs on the player's machine and holds everything the product does apart from showing it: importing scores, storing recorded takes, analysing takes after they end, and producing intonation and rhythm reports.
A front end (score display, recording controls, report views) embeds it in the same process, or a script drives it through a command-line tool.
The engine's public API is the contract any such client relies on.

The engine is delivered as a library (`hindsight-core`) and a thin command-line tool (`hindsight`, crate `hindsight-cli`).
Since [005-io-module](../005-io-module/spec.md) the engine reads audio through the source trait of `hindsight-audio`, and decoding files lives in `hindsight-io`.

## Clarifications

### Session 2026-12-18

- Q: Which tempo turns a note's onset deviation from milliseconds into beats? → A: The tempo of the run's fitted curve at that note; notes the fit leaves out get no beats figure (FR-029).
- Q: How is a group's beats figure computed? → A: Over the per-note beats values, as a `rhythm_beats` statistic next to `rhythm_ms` (FR-029).
- Q: Does adding the beats figures change the analysis version? → A: Yes; `analysis_version` is bumped and the beats figures are part of the result digest (FR-029, FR-012).

## User Scenarios

### User Story 1 - Import a score and see its status (Priority: P1)

A client submits a MusicXML score (or a score with an OMR sidecar).
The engine records its provenance and review status, unfolds repeats and endings, and checks that the measures fit the time signature.
The client can then list scores and read each one's structure and status.

Every later step needs a trustworthy score, so this is the foundation.

**Acceptance scenarios**:

1. **Given** a valid hand-authored MusicXML file, **When** it is imported, **Then** it is stored with provenance "hand-authored" and a review status, and it can be listed and retrieved.
2. **Given** a score whose measures do not add up to the time signature, **When** it is imported, **Then** it is flagged as inconsistent and the engine refuses to analyse takes against it.
3. **Given** a score with an OMR sidecar, **When** it is imported, **Then** the tool, version and review status (initially `unreviewed`) are recorded.
4. **Given** a score with repeats and endings, **When** it is retrieved, **Then** the unfolded playing order is available alongside the written structure.
5. **Given** a score file identical to one already imported, **When** it is imported again, **Then** it is refused and the existing score is named.
   **Given** a changed file with the same title, **Then** it is imported as a new score with a name-conflict warning.
   Nothing is overwritten.
6. **Given** a score with no rehearsal marks, section titles or double barlines, **When** it is imported, **Then** it has exactly one section, "Whole piece".
7. **Given** an imported score (consistent or not), **When** a client asks for its written notation, **Then** it gets the cello part as written (see FR-027), and every score note is linked by exactly one written notehead, with tied continuations linked to the note they continue.

### User Story 2 - Store a take without any live feedback (Priority: P1)

A client sends the audio of a take for a given score.
The engine stores it and gives back an identifier.
During capture the engine emits no pitch, timing or position information about the performance.

The silence rule (constitution Principle I) is the reason the product exists, so the engine must not make live feedback possible.

**Acceptance scenarios**:

1. **Given** an imported score, **When** a client submits take audio for it, **Then** the take is stored, linked to the score, and retrievable unchanged.
2. **Given** a take whose file is still being received or was interrupted, **When** a client asks for any analysis or position data on it, **Then** the engine refuses and says the take is not complete.
3. **Given** a take whose file has been fully received, **When** a client asks for analysis, **Then** the request is accepted.
4. **Given** audio in FLAC, MP3, M4A or WebM/Opus, **When** attached, **Then** each take is complete, and its recorded SHA-256 equals the source file's.
5. **Given** a video file, **When** attached, **Then** only its audio track is used.
   A file with several audio tracks uses the default-flagged track (else the first), and the take says which track and why.
6. **Given** a video file with no audio track, or a file that cannot be decoded, **When** attached, **Then** it is rejected with a specific error and the take stays incomplete.
7. **Given** a source file that changes while it is being copied, **When** attached, **Then** the attempt fails with a "source changed" error and the take stays incomplete.

### User Story 3 - Analyse a completed take against the score (Priority: P2)

For a completed take, the engine detects pitch and note onsets, aligns the take to the unfolded score despite repeats, restarts, skipped passages and wrong notes, and stores the result.
Analysis can be re-run on stored takes.
Identical input gives identical output.

**Acceptance scenarios**:

1. **Given** a clean take of a score, **When** it is analysed, **Then** every played note is matched to a score note with a measured pitch and onset time.
2. **Given** a take with a restart partway through, or a skipped passage, **When** it is analysed, **Then** the take is not discarded, the jump is recorded, and the rest is aligned correctly.
3. **Given** a take with wrong notes, **When** it is analysed, **Then** those notes are marked as wrong or extra and the rest of the take stays aligned.
4. **Given** an analysed take, **When** analysis is re-run with the same inputs, **Then** the results are identical.
5. **Given** a take on an unreviewed score, **When** it is analysed, **Then** the result carries that status.
6. **Given** a take whose tuning is uniformly off (for example -35 or +140 cents), **When** it is analysed, **Then** the overall offset is reported and per-note deviations are measured after removing it.
7. **Given** a score with double stops, **When** a take is analysed, **Then** those notes are skipped, the neighbouring notes stay aligned, and the skipped count is reported.
8. **Given** a take of a different piece, **When** it is analysed, **Then** it is marked low confidence.
9. **Given** a silent take or one under one second, **When** it is analysed, **Then** the outcome is "not analysable" with a reason, and the take is kept.

### User Story 4 - Intonation and rhythm reports (Priority: P2)

For an analysed take, and aggregated across the takes of one score, the engine produces a report.
Intonation is given in cents against a stated context-aware reference.
Rhythm is given as onset deviation after factoring out the player's overall tempo, with tempo drift by section.
Aggregates group by pitch, string, position, section and subdivision, and give sample counts.
Findings are phrased as patterns the player can act on.

**Acceptance scenarios**:

1. **Given** an analysed take, **When** a report is requested, **Then** it contains the take's overall tuning offset from A4 = 440 Hz, per-note cents deviation relative to that tuning, per-note onset deviation relative to the player's own tempo, and the name of the intonation reference used.
2. **Given** several analysed takes of the same score, **When** an aggregate report is requested for that score, **Then** deviations are grouped by pitch, string, position, section and subdivision, each with n.
3. **Given** a report built from an unreviewed score, **When** it is returned, **Then** it states visibly that the score is unreviewed.
   After the status changes to `checked`, a new report has no such notice and the old report still has it.
4. **Given** a take that drifts in tempo, **When** the rhythm report is built, **Then** drift per section is reported, and the drift is not counted as note-by-note error.
5. **Given** an aggregate over one take, **Then** it is marked low-sample, makes no findings, and still shows n.
6. **Given** notes without string or fingering markings, **Then** they appear in the pitch, section and subdivision groups, are left out of the string and position groups, and are counted.
7. **Given** an analysed take with missed notes, extra notes and a restart, **When** its report is built, **Then** the report lists each missed note by score note, each extra note by time, nearest written pitch and the last matched note before it, and each jump with its kind and its from and to notes and measures.
   Notes played again after a restart carry an attempt number, and the listed counts equal the report's totals.
8. **Given** an analysed take, **When** its report is built, **Then** each note's onset deviation in beats agrees with its milliseconds at the note's local tempo within rounding, and each group's beats statistic has the same n as its milliseconds statistic.

### User Story 5 - Self-rating before the report (Priority: P3)

When ear training is enabled, the engine accepts the player's own rating of a take on a three-level scale (poor, average, above average), withholds the report until the rating is given, and then returns the report together with the rating for comparison.
This supports a later front-end feature.

**Acceptance scenarios**:

1. **Given** ear training is enabled and no rating exists for a take, **When** its report is requested, **Then** the engine withholds it and says a rating (poor, average or above average) is needed first.
2. **Given** a valid rating has been submitted, **When** the report is requested, **Then** the report is returned together with the rating, and the rating is now locked.
3. **Given** a rating value other than the three allowed, **When** it is submitted, **Then** the engine rejects it and names the allowed values.
4. **Given** ear training is disabled, **When** a report is requested, **Then** it is returned without a rating.
5. **Given** a rating is submitted after the take's report was returned, **Then** it is refused as locked.

## Edge cases

- A take is empty, silent, or far too short to analyse (under 1 second, peaking below -60 dBFS, or with fewer than 3 pitched notes): the engine reports "not analysable" with a reason code (`too_short`, `silent`, `no_pitched_notes`, `decode_error`) and keeps the take.
- A file the engine cannot decode, a video file without an audio track, or a file with several audio tracks: see User Story 2, scenarios 5 and 6.
- A score is imported twice, or one with the same name but changed content: see User Story 1, scenario 5.
- The player plays a different piece from the one selected, or alignment otherwise falls below the fixed confidence threshold: the take is kept and marked low confidence, its report gives no per-note deviations, and it is left out of the score's aggregate report.
- A take is far out of tune (offsets of up to ±250 cents are handled): the engine reports the overall tuning offset, still aligns, and measures per-note deviations after removing that offset.
- A score contains double stops or chords: the take is still analysed; those notes are skipped, the single notes around them stay aligned, and the report gives the count of skipped notes.
  Grace notes may be matched but are never measured.
  Notes with trills, tremolo or harmonics are aligned but excluded from intonation, and each exclusion is counted by reason.
- Aggregates over very few takes: the sample counts show the low confidence, and no strong claim is made.
- A score has several parts: the cello part is chosen by part or instrument name (`cello`, `violoncello`, `vc.`, case-insensitive); if that is ambiguous the import is refused unless the client names the part.
- A take is an upload still being written, or a path that is not an absolute regular file: refused (see FR-021).

## Requirements

### Functional requirements

- **FR-001**: The engine MUST run entirely on the user's machine and MUST NOT need a user interface to operate.
- **FR-002**: The engine MUST offer a documented, versioned programmatic contract through which a front end or script can perform every operation below.
  The contract is specified in [The client contract](#the-client-contract).
- **FR-003**: The engine MUST accept MusicXML scores (`.musicxml`, `.xml`, compressed `.mxl`) and, for scores converted from PDF, a sidecar holding conversion provenance and review status.
  It does no PDF or OMR conversion itself.
- **FR-004**: The engine MUST record, for every score, its provenance (hand-authored, publisher MusicXML, or optical music recognition with tool and version) and its review status (`unreviewed`, `checked` or `corrected`).
  Converted scores MUST always start as `unreviewed`; a review status recorded in the sidecar is kept for information only.
  For other scores the client declares the provenance and may give an initial review status, which defaults to `unreviewed`.
- **FR-005**: The engine MUST let a client change a score's review status.
  A score's content never changes after import.
- **FR-006**: The engine MUST flag a score whose measures do not add up to the time signature, and MUST NOT analyse takes against it.
  Such a score is still imported, so the flag and its issues (measure, voice, expected and actual length) can be read.
  Allowed exceptions: pickup and final measures, measures marked implicit, adjacent underfull measures whose lengths add up to one full measure across a repeat, double barline or ending boundary, and unmetered passages.
- **FR-007**: The engine MUST unfold repeats, endings and jumps from the score structure and MUST NOT depend on their having been recognised correctly by conversion.
  If the structure cannot be unfolded, the written order is used with a warning.
- **FR-008**: The engine MUST NOT modify, rename or delete the user's original PDF, MusicXML, sidecar or take files.
  All are opened read-only.
  A path must be absolute and name a regular file.
- **FR-009**: The engine MUST store takes linked to a score, and MUST keep the submitted file unchanged.
  It MUST accept any common audio format (lossless or lossy) and any common video format that a general multimedia decoding library can read; for a video file only its audio track is analysed, and the picture is ignored.
- **FR-010**: A take is complete when its whole file has been received; the engine accepts a take only as a single complete audio or video file, not as a live stream, callback or event feed.
  Until a take is complete, the engine MUST NOT return any information derived from the performance (pitch, timing, position, correctness), nor accept analysis requests on it.
  Progress information carries only a stage name and a fraction.
- **FR-011**: The engine MUST analyse completed takes: detect pitch and onsets, and align to the unfolded score, tolerating repeats, restarts, skipped passages and wrong notes without discarding the take.
  Analysis covers single notes only: notes that sound together (double stops, chords) are left out of pitch and onset measurement, MUST NOT break alignment of the surrounding notes, and every report states how many such notes were left out.
- **FR-011a**: Analysis MUST produce an overall alignment confidence for each take.
  Below a fixed threshold (0.60), the take MUST be marked low confidence and its report MUST give no per-note deviations, only the low-confidence status, the reason, and the tuning offset.
- **FR-012**: Analysis MUST be deterministic for identical inputs, and MUST be re-runnable on any stored take.
  Every run creates a new analysis record, and each result carries a digest so equality can be checked.
- **FR-013**: The engine MUST produce intonation deviations in cents against one fixed context-aware reference, melodic intonation, never plain equal temperament alone, and MUST name that reference and its version in every report.
  The reference is not client-selectable.
  Deviations MUST be measured relative to the take's own overall tuning: the engine estimates the take's tuning offset in cents from A4 = 440 Hz, reports it once per take, and removes it before computing per-note deviations, so a uniformly flat or sharp tuning is not counted as note-by-note error.
- **FR-014**: The engine MUST produce rhythm deviations relative to the player's own overall tempo, and report tempo drift by section.
  Sections come only from the score's own markings (rehearsal marks, double barlines, section titles); a score with none is treated as a single section covering the whole piece.
- **FR-015**: The engine MUST aggregate deviations across the takes of one score (not across different scores) by pitch, string, position, section and subdivision, and MUST report the sample count (n) for each figure.
  Takes whose alignment confidence is below the fixed threshold MUST be left out of the aggregate, and the aggregate MUST state how many takes were left out and why.
  String and position come only from the score's own markings (string and fingering indications); notes without such markings are still included in the pitch, section and subdivision groupings but are left out of the string and position groupings, and the report says how many notes were left out.
- **FR-016**: The engine MUST phrase notable findings as concrete patterns (for example "C#4 averages -18 cents, n=34, mostly on the A string after a shift"), only when the samples are enough to support it.
  Fewer samples set a low-sample flag and make no finding.
- **FR-017**: Any report derived from an `unreviewed` score MUST state so visibly.
- **FR-018**: Where ear training is enabled, the engine MUST withhold a take's report until the player's own rating (poor, average or above average) is stored, then return both.
  The rating is locked once the report has been returned.
  While ear training is on, unrated takes are left out of aggregates and counted, so an aggregate cannot reveal an unrated take's figures.
  The gate covers reports and aggregates only: an analysis record stays readable in full, whatever the setting.
  A client that shows performance data MUST therefore take it only from reports to honour ear training; this client duty is stated in the contract.
  The CLI's `run` output includes each take's analysis as is, and a script that honours ear training reads the take's `report`.
  Ear training is off by default.
- **FR-020**: The engine MUST NOT send audio, video, scores, or practice data to any off-machine service, MUST NOT open any network listener, and MUST NOT emit telemetry.
  Any off-machine use needs explicit per-use opt-in recorded in the score's provenance (this list is always empty).
- **FR-021**: The engine MUST return clear, specific errors for undecodable files, files without an audio track, invalid scores or sidecars, unknown identifiers, invalid paths, and requests made in the wrong state.
  Each error has a stable machine-readable reason (see [Errors](#errors)).
- **FR-022**: Long-running analysis MUST report progress and completion state to the client without blocking other requests, and MUST be queryable at any time from any part of the client.
  Analysis MUST continue regardless of what the requesting part of the client does, for as long as the engine is running.
  Other requests return in under 50 ms while analysis runs.
- **FR-023**: A take becomes complete only when the whole file has been copied into the engine's own store, the source's size and modification time are unchanged between the start and the end of the copy, and an audio stream that can be decoded is found.
  While a copy runs, other callers see the take as incomplete.
  On any failure the partial or rejected copy is discarded and the take stays incomplete, with the reason recorded; a later attempt may succeed.
  A completed take's media cannot be replaced.
- **FR-024**: Files above a size limit (default 4 GiB) or a duration limit (default 30 minutes) are rejected.
  Both limits are configurable when the engine is created.
- **FR-025**: A report is an immutable record with its own identifier.
  A take report is built from the take's latest successful analysis and the score's current review status.
  Requesting it again returns the same record until either input changes.
  Earlier reports stay retrievable by identifier, unchanged.
- **FR-026**: Aggregates use each take's latest successful analysis and list the analysis versions they used.
- **FR-027**: The engine MUST give a client the written notation of a score's cello part, for drawing, built from the same reading of the file as the score's structure (the file is not read again).
  It contains clefs, key and time signatures and their changes; notes with written pitch, note type, dots, stem direction, beams, tuplets, grace and chord membership; rests (including whole-measure rests); ties; written accidentals; barlines, repeats and voltas; and string and fingering marks.
  Other elements (slurs, dynamics, articulations, ornaments, lyrics, text) are left out, and their presence never causes an error.
  Every score note is linked by exactly one written notehead; each tied continuation is linked to the note it continues.
  It is available for inconsistent scores too, and identical score bytes give identical notation.
  The command-line tool prints it with `hindsight score --notation`.
- **FR-028**: A take report MUST itemise everything a client needs to show the take on the score, so that no client has to read an analysis's internal result.
  It lists missed notes (score note, measure, beat, section and pass), extra notes (time in the recording, nearest written pitch name, and the last matched score note before it, or none if before the first), and jumps (kind, time, and the score notes and measures jumped from and to).
  Every per-note entry carries an attempt number, which is 1 on the first play-through of that score event and higher after a restart.
  The number of missed and extra entries equals the report's counts.
  Like the per-note list, these lists are empty for low-confidence and not-analysable takes, and fall under the ear-training rule of FR-018.
- **FR-029**: The engine MUST give each measured note's onset deviation in beats (quarter notes, the tempo unit of FR-014) next to the milliseconds, so a client can show timing relative to the written music.
  The figure is the note's rhythm residual divided by its local tempo, which is the tempo of the note's run's fitted curve at that note (the curve's slope there), so the figure and the milliseconds always agree.
  It is negative for early and positive for late.
  Notes the fit leaves out (`rhythm_unfitted`) have none, and so do all notes of a low-confidence or not-analysable take.
  Each group's statistics (mean, median, standard deviation and standard error, with n) are also given in beats, computed over the per-note beats values and not converted from the milliseconds, so a group agrees with the notes in it.
  The beats figures are part of the analysis result: adding them bumps `analysis_version` and they are included in the result digest, so identical input at one version still gives an identical digest (FR-012).
  The milliseconds are unchanged, and the addition is additive within 1.x.

*Retired identifiers*: FR-019 (durable storage and deletion) was removed from scope and is not reused.
SC-010 (its success criterion) likewise; SC-009 was never assigned.

### Key entities

- **Score**: A piece of music.
  Has structure (measures, notes, repeats and endings, unfolded order, sections), provenance, review status with history, a consistency flag with issues, and warnings.
  Note spelling is kept as written, because the intonation reference depends on it.
  Its written notation (FR-027) is a read-only view for drawing, linked to the score's notes.
  Time inside a score is exact (rational quarter notes).
  Strings (1 = A, 2 = D, 3 = G, 4 = C), fingerings (0 to 4, thumb) and positions come only from markings in the score.
  A position is derived only when both a string and a fingering are marked, with a closed-hand approximation (extensions read as the next position), and a note is "after a shift" when its position differs from the previous measured note's in the same run.
- **Take**: One recording of a score.
  Has a state (`receiving`, `complete`, `analysed`), the submitted file (kept byte for byte, with a read-only stored copy whose path the take reports, and its SHA-256), container facts from a probe (duration, whether it has video, the chosen audio track and why), an optional label and rating, and the reason of the last failed media attempt.
  Container facts are not derived from the performance.
- **Analysis**: The result of processing one take against one score.
  Has a state (`queued`, `running`, `succeeded`, `failed`) and an outcome (`analysed`, `low_confidence`, `not_analysable`).
  Holds progress (stage and fraction only), the versions that made it (analysis, reference, decoder), the score's review status at the start, the overall tuning offset, alignment confidence and recorded jumps (restart, skip forward), matched notes (measured pitch and onset, deviation, status `correct` or `wrong_pitch`, after-shift flag), extra and missed notes, tempo by section pass, counts of notes left out by reason, and a result digest.
- **Report**: An immutable presentation of one analysis (take report) or of several (aggregate).
  Holds the named reference, the score's review status and unreviewed notice, groups by pitch, string, position, section and subdivision (each with n, mean, median, standard deviation and standard error, for cents, milliseconds and beats), grouping exclusions, findings, a low-sample flag, and a methods block.
  A take report adds the tuning offset, alignment, tempo, the per-note list (with attempt numbers), missed and extra notes, jumps and counts, and the rating when ear training was on.
  An aggregate adds the included takes, the excluded takes by reason (`low_confidence`, `not_analysable`, `not_analysed`, `unrated`) and the total take count.
- **Self-rating**: The player's own assessment of a take, given before seeing its report.
  One of poor, average or above average, with a locked flag.
- **Settings**: Ear training on or off (default off), set through the API or the CLI.

## The client contract

The Rust API of `hindsight-core` is the contract.
Normative definitions:

- Method signatures, request types, error kinds, threading guarantees and the CLI synopsis: [contracts/engine-api.md](./contracts/engine-api.md).
  A public-API snapshot test fails when the API and that file drift apart.
- The JSON form of every public type (serde, snake_case): [contracts/hindsight-types.schema.json](./contracts/hindsight-types.schema.json).
  A contract test validates every result and error the engine produces against it.
- The OMR sidecar format: [contracts/omr-sidecar.schema.json](./contracts/omr-sidecar.schema.json).

Summary of what the contract guarantees:

- **Operations**: import a score, list and retrieve scores, read a score's written notation, change a review status, create a take, attach its media file, list and retrieve takes, set a rating, start an analysis, query analyses, build a take report, build an aggregate report, retrieve any earlier report, read and change settings.
- **Identifiers** are opaque strings with a type prefix: `scr_`, `tak_`, `ana_`, `rep_`.
- **Files** are passed by absolute path and never written to.
- **Stability**: semver, with additive-only changes within 1.x.
  Results are versioned separately, by `analysis_version` and the reference id and version.
- **Silence rule**: there is no streaming input, callback, event or observer, and until a take is complete `start_analysis` and `take_report` fail with `take_not_complete`.
- **Ear training is the client's to honour**: the engine withholds reports and keeps unrated takes out of aggregates, but analysis records are not gated, so a client shows performance data only from reports (FR-018).
- **Concurrency**: every method may be called from any thread at once.
- **State lifetime**: all state lives in memory for the life of the engine (see [Out of scope](#out-of-scope)).
- **Command line**: `hindsight run` runs a whole workflow, `hindsight score` imports only, and `hindsight info` prints versions and the reference.
  Output and exit codes are in the engine API contract.

### Errors

Every error has a stable snake_case reason, a specific message, and a detail object.
The reasons are listed in the engine API contract and in the types schema.
The set can grow (it is non-exhaustive).

## Success criteria

- **SC-001**: A script with no user interface can go from importing a score to getting a report for a recorded take, using only the engine's documented contract.
- **SC-002**: A valid score imports and is ready for use in under 5 seconds.
- **SC-003**: A completed take of up to 5 minutes is analysed in no more than the take's own length on a typical laptop (a recent consumer machine without a dedicated GPU).
  The design target is under 30 seconds.
- **SC-004**: On fixture takes with known ground truth, at least 95% of correctly played notes are matched to the right score note, including takes with restarts and skipped passages.
- **SC-005**: Pitch deviations on fixture takes fall within 5 cents of ground truth, and onset deviations within 20 ms.
  On fixture takes recorded with a known uniform tuning offset, the reported offset falls within 3 cents of ground truth and per-note deviations still meet the 5-cent tolerance.
- **SC-006**: Running analysis twice on the same take gives identical results in 100% of test cases.
- **SC-007**: In 100% of test cases, no performance-derived data is available for a take before its audio has been fully received.
- **SC-008**: 100% of reports state their intonation reference, their sample counts, and the review status of their score.
- **SC-011**: On fixture takes of a different piece from the selected score, 100% are marked low confidence, give no per-note deviations, and are left out of the score's aggregate.
- **SC-012**: On fixture takes, a note's onset deviation in beats equals its milliseconds divided by 1000 and by its local seconds per beat, within rounding, and the beats figure is present exactly where the milliseconds are; each group's beats statistic has the same n as its milliseconds statistic.

## Assumptions and constraints

- A single player uses the engine on their own machine, so there are no accounts or sign-in.
  The engine opens no listener of any kind.
- The front end (score display, recording controls, report screens) is a separate, later feature.
  Audio capture from a microphone happens in the client, which records the whole take and then hands over one audio or video file.
- The instrument is the cello.
  Pitch range, string and position assignments are built for it.
- Score input is MusicXML.
  PDF scores are converted ahead of time by a separate tool and read from sidecar files.
- Decoding of take files is handed to a general multimedia library, so any format it reads is accepted.
  Takes in lossy formats are accepted even though they may slightly reduce timing and pitch accuracy.
- Supported platforms: Linux and macOS, on x86_64 and aarch64.
  Windows is not targeted.
- Design scale: one user, one process, pieces of up to about 3,000 unfolded notes, takes of up to 30 minutes, a few dozen takes per score.

## Out of scope

- **Durable storage and deletion.** Data lives only while the engine runs, and requirements that say "stored" mean held for the engine's lifetime.
  No deletion operations exist.
  A later persistence feature must also decide whether a sidecar's recorded review status carries over on import (it is informational only).
- **Aggregation across different scores.** An aggregate covers one score only.
- **Streaming or live capture** of any kind.
- **Selecting the intonation reference.** A harmonic (just-intonation) context is a possible later reference version.
- **The graphical front end**, and a client in a different process (a thin adapter over this API could serve one).
- **Score conversion** (PDF to MusicXML).

## Related decisions

- [0001 Rust as the implementation language](../../docs/adr/0001-rust-as-implementation-language.md)
- [0002 The contract is an in-process library API, with no IPC](../../docs/adr/0002-in-process-library-api-no-ipc.md)
- [0003 FFmpeg decodes take media](../../docs/adr/0003-ffmpeg-for-media-decoding.md)
- [0004 Native pYIN pitch tracking with parabolic refinement](../../docs/adr/0004-native-pyin-with-parabolic-refinement.md)
- [0005 Alignment by jump-tolerant Viterbi, with a run-based confidence](../../docs/adr/0005-jump-tolerant-viterbi-alignment.md)
- [0006 Intonation reference: melodic-pythagorean-a, version 1](../../docs/adr/0006-melodic-pythagorean-intonation-reference.md)
- [0007 Analysis is a deterministic, versioned pure function](../../docs/adr/0007-deterministic-versioned-analysis.md)
- [0008 In-memory state, private media directory, one analysis worker](../../docs/adr/0008-in-memory-state-with-single-worker.md)
- [0009 Rhythm: per-run quadratic tempo fit, sections from score markings](../../docs/adr/0009-rhythm-tempo-model-per-run-fit.md)
- [0010 Written notation is built in the import parse and linked to notes through tie continuations](../../docs/adr/0010-notation-built-in-the-import-parse.md)
- [0011 Notation JSON is flat, reuses the structure's types, and leaves out what has no score note](../../docs/adr/0011-notation-json-shape.md)
- [0012 Report itemisation is derived at report time and never stored in the analysis](../../docs/adr/0012-report-itemisation-derived-at-report-time.md)
- [0015 The engine reads audio through a source trait in `hindsight-audio`, and `hindsight-io` provides the sources](../../docs/adr/0015-audio-source-seam-and-io-crate.md)
- [0027 Onset deviation in beats uses the fitted local tempo](../../docs/adr/0027-onset-beats-use-the-fitted-local-tempo.md)

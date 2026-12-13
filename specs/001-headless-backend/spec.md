# Feature Specification: Headless Backend

**Feature Branch**: `001-headless-backend`

**Created**: 2026-12-13

**Status**: Draft

**Input**: User description: "headless backend"

## Overview

Hindsight's engine, with no user interface of its own. It runs on the player's machine and holds everything the product does apart from showing it: importing scores, storing recorded takes, analysing takes after they end, and producing intonation and rhythm reports. A separate front end (score display, recording controls, report views) or a script can use it later. This feature delivers the backend alone and defines the contract any such client relies on.

## Clarifications

### Session 2026-12-13

- Q: Which takes does an aggregate report cover? → A: Takes of one score only (for now; cross-score aggregation is out of scope for this feature)
- Q: Can a client delete stored scores or takes? → A: Persistence is out of scope for now, so no storage lifecycle (including deletion) is specified; the current score is the unit of work
- Q: How is take audio sent? → A: As one complete file only; receiving the whole file completes the take (no streaming)
- Q: Which intonation reference does the backend use? → A: One fixed reference, melodic intonation, named in every report
- Q: How are string and position determined for grouping? → A: Only from the score's markings; unmarked notes are excluded from string/position groupings
- Q: What pitch are intonation deviations measured against? → A: The take's own tuning: estimate the overall offset from A4 = 440 Hz, report it once, and measure per-note deviations after removing it
- Q: How are double stops and chords handled? → A: Analyse single notes only; notes that sound together are skipped, do not break alignment, and the report counts them
- Q: What counts as a section for tempo drift and rhythm grouping? → A: The score's own markings only (rehearsal marks, double barlines, section titles); a score with none is one section
- Q: What happens when a take aligns to the score with low confidence? → A: Below a fixed threshold the take is marked low confidence, gets no per-note deviations, and is left out of the score's aggregate (which counts the excluded takes)
- Q: Which file formats are accepted for take audio? → A: Any common audio or video format a general multimedia decoding library can read; for video files only the audio track is used

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Import a score and see its status (Priority: P1)

A client submits a MusicXML score (or a score with an OMR sidecar). The backend stores it with its provenance and review status, unfolds repeats and endings, and checks that the measures fit the time signature. The client can then list scores and read each one's structure and status.

**Why this priority**: Every later step needs a trustworthy score. Without it nothing can be aligned or reported.

**Independent Test**: Import a valid fixture score, a score with a bad measure, and a score with an OMR sidecar. Check the stored status, provenance and flags for each.

**Acceptance Scenarios**:

1. **Given** a valid hand-authored MusicXML file, **When** it is imported, **Then** it is stored with provenance "hand-authored" and a review status, and it can be listed and retrieved.
2. **Given** a score whose measures do not add up to the time signature, **When** it is imported, **Then** it is flagged as inconsistent and the backend refuses to analyse takes against it.
3. **Given** a score with an OMR sidecar, **When** it is imported, **Then** the tool, version and review status (initially `unreviewed`) are recorded.
4. **Given** a score with repeats and endings, **When** it is retrieved, **Then** the unfolded playing order is available alongside the written structure.

---

### User Story 2 - Store a take without any live feedback (Priority: P1)

A client sends the backend the audio of a take for a given score. The backend stores it and gives back an identifier. During capture the backend emits no pitch, timing or position information about the performance.

**Why this priority**: Takes are the raw material for everything else. The silence rule (constitution Principle I) is the reason the product exists, so the backend must not make live feedback possible.

**Independent Test**: Submit a recorded audio file and a video file as takes and check that each is stored intact and listed, and that only the video's audio track is analysed. Check that no interface of the backend returns performance-derived data before the take's audio has been fully received and stored.

**Acceptance Scenarios**:

1. **Given** an imported score, **When** a client submits take audio for it, **Then** the take is stored, linked to the score, and retrievable unchanged.
2. **Given** a take whose upload is still in progress or was interrupted, **When** a client asks for any analysis or position data on it, **Then** the backend refuses and says the take is not complete.
3. **Given** a take whose audio has been fully received, **When** a client asks for analysis, **Then** the request is accepted.

---

### User Story 3 - Analyse a completed take against the score (Priority: P2)

For a completed take, the backend detects pitch and note onsets, aligns the take to the unfolded score despite repeats, restarts, skipped passages and wrong notes, and stores the result. Analysis can be re-run on stored takes. Identical input gives identical output.

**Why this priority**: This is the core value, but it depends on stories 1 and 2.

**Independent Test**: Run analysis on fixture takes with known ground truth (clean, with a restart, with a skipped passage, with wrong notes). Check that note matches and deviations fall within stated tolerances, and that a second run gives identical results.

**Acceptance Scenarios**:

1. **Given** a clean take of a score, **When** it is analysed, **Then** every played note is matched to a score note with a measured pitch and onset time.
2. **Given** a take with a restart partway through, **When** it is analysed, **Then** the take is not discarded and the restarted passage is aligned correctly.
3. **Given** a take with wrong notes, **When** it is analysed, **Then** those notes are marked as wrong or unmatched and the rest of the take stays aligned.
4. **Given** an analysed take, **When** analysis is re-run with the same inputs, **Then** the results are identical.
5. **Given** a take on an unreviewed score, **When** it is analysed, **Then** the result carries that status.

---

### User Story 4 - Intonation and rhythm reports (Priority: P2)

For an analysed take, and aggregated across takes, the backend produces a report. Intonation is given in cents against a stated context-aware reference. Rhythm is given as onset deviation after factoring out the player's overall tempo, with tempo drift by section. Aggregates group by pitch, string, position, section and subdivision, and give sample counts. Findings are phrased as patterns the player can act on.

**Why this priority**: This is what the player ultimately wants. It depends on analysis.

**Independent Test**: Build reports from fixture takes with known deviations. Check that the figures match the ground truth, that the reference is named, and that counts (n) are present.

**Acceptance Scenarios**:

1. **Given** an analysed take, **When** a report is requested, **Then** it contains the take's overall tuning offset from A4 = 440 Hz, per-note cents deviation relative to that tuning, per-note onset deviation relative to the player's own tempo, and the name of the intonation reference used.
2. **Given** several analysed takes of the same score, **When** an aggregate report is requested for that score, **Then** deviations are grouped by pitch, string, position, section and subdivision, each with n.
3. **Given** a report built from an unreviewed score, **When** it is returned, **Then** it states visibly that the score is unreviewed.
4. **Given** a take that drifts in tempo, **When** the rhythm report is built, **Then** drift per section is reported, and the drift is not counted as note-by-note error.

---

### User Story 5 - Self-rating before the report (Priority: P3)

When the ear-training feature is enabled, the backend accepts the player's own rating of a take on a three-level scale (poor, average, above average), withholds the report until the rating is given, and then returns the report together with the rating for comparison.

**Why this priority**: It supports a later front-end feature and is not needed for a usable backend.

**Independent Test**: With the feature on, request a report before rating and check that it is refused. Then submit a rating and check that the report comes back with the rating.

**Acceptance Scenarios**:

1. **Given** ear training is enabled and no rating exists for a take, **When** its report is requested, **Then** the backend withholds it and says a rating (poor, average or above average) is needed first.
2. **Given** a rating of poor, average or above average has been submitted, **When** the report is requested, **Then** the report is returned together with the rating.
3. **Given** a rating value other than poor, average or above average, **When** it is submitted, **Then** the backend rejects it and names the allowed values.
4. **Given** ear training is disabled, **When** a report is requested, **Then** it is returned without a rating.

---

### Edge Cases

- A take is empty, silent, or far too short to analyse: the backend reports "not analysable" with the reason, and keeps the take.
- A file is in a format the backend cannot decode: the backend rejects it and says so.
- A video file has no audio track: the backend rejects it and says there is no audio to analyse.
- A file has several audio tracks: the backend uses the file's default audio track and says which track it used.
- A score is imported twice, or one with the same name but changed content: the user is told, and nothing is silently overwritten.
- The player plays a different piece from the one selected, or alignment otherwise falls below the fixed confidence threshold: the take is kept and marked low confidence, its report gives no per-note deviations, and it is left out of the score's aggregate report.
- A take is far out of tune (e.g. a tuning more than a semitone off): the backend reports the overall tuning offset, still aligns, and measures per-note deviations after removing that offset.
- A score's review status changes after reports were made: earlier reports keep the status they were made with, and new ones use the new status.
- A score contains double stops or chords: the take is still analysed; those notes are skipped, the single notes around them stay aligned, and the report gives the count of skipped notes.
- Aggregates over very few takes: the sample counts show the low confidence, and no strong claim is made.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The backend MUST run entirely on the user's machine and MUST NOT need a user interface to operate.
- **FR-002**: The backend MUST offer a documented, versioned programmatic contract through which a front end or script can perform every operation below.
- **FR-003**: The backend MUST accept MusicXML scores and, for scores converted from PDF, a sidecar holding conversion provenance and review status.
- **FR-004**: The backend MUST record, for every score, its provenance (hand-authored, publisher MusicXML, or optical music recognition with tool and version) and its review status (`unreviewed`, `checked` or `corrected`). Converted scores MUST start as `unreviewed`.
- **FR-005**: The backend MUST let a client change a score's review status.
- **FR-006**: The backend MUST flag a score whose measures do not add up to the time signature on import, and MUST NOT analyse takes against it.
- **FR-007**: The backend MUST unfold repeats and endings from the score structure and MUST NOT depend on their having been recognised correctly by conversion.
- **FR-008**: The backend MUST NOT modify or overwrite the user's original PDF or MusicXML files.
- **FR-009**: The backend MUST store takes linked to a score, and MUST keep the submitted file unchanged. It MUST accept any common audio format (lossless or lossy) and any common video format; for a video file only its audio track is analysed, and the picture is ignored.
- **FR-010**: A take is complete when its whole file has been received; the backend accepts a take only as a single complete audio or video file, not as a live stream. Until a take is complete, the backend MUST NOT return any information derived from the performance (pitch, timing, position, correctness), nor accept analysis requests on it.
- **FR-011**: The backend MUST analyse completed takes: detect pitch and onsets, and align to the unfolded score, tolerating repeats, restarts, skipped passages and wrong notes without discarding the take. Analysis covers single notes only: notes that sound together (double stops, chords) are left out of pitch and onset measurement, MUST NOT break alignment of the surrounding notes, and every report states how many such notes were left out.
- **FR-011a**: Analysis MUST produce an overall alignment confidence for each take. Below a fixed threshold, the take MUST be marked low confidence and its report MUST give no per-note deviations, only the low-confidence status and the reason.
- **FR-012**: Analysis MUST be deterministic for identical inputs, and MUST be re-runnable on any stored take.
- **FR-013**: The backend MUST produce intonation deviations in cents against one fixed context-aware reference, melodic intonation, never plain equal temperament alone, and MUST name that reference in every report. The reference is not client-selectable in this feature. Deviations MUST be measured relative to the take's own overall tuning: the backend estimates the take's tuning offset in cents from A4 = 440 Hz, reports it once per take, and removes it before computing per-note deviations, so a uniformly flat or sharp tuning is not counted as note-by-note error.
- **FR-014**: The backend MUST produce rhythm deviations relative to the player's own overall tempo, and report tempo drift by section. Sections come only from the score's own markings (rehearsal marks, double barlines, section titles); a score with none is treated as a single section covering the whole piece.
- **FR-015**: The backend MUST aggregate deviations across the takes of one score (not across different scores) by pitch, string, position, section and subdivision, and MUST report the sample count (n) for each figure. Takes whose alignment confidence is below the fixed threshold MUST be left out of the aggregate, and the aggregate MUST state how many takes were left out for that reason. String and position come only from the score's own markings (such as string or fingering indications); notes without such markings are still included in the pitch, section and subdivision groupings but are left out of the string and position groupings, and the report says how many notes were left out.
- **FR-016**: The backend MUST phrase notable findings as concrete patterns (for example "C#4 averages -18 cents, n=34, mostly on the A string after a shift").
- **FR-017**: Any report derived from an `unreviewed` score MUST state so visibly.
- **FR-018**: Where ear training is enabled, the backend MUST withhold a take's report until the player's own rating (poor, average or above average) is stored, then return both.
- **FR-019**: *(Removed: durable storage across restarts is out of scope for this feature. Data lives only while the backend runs; no deletion operations are specified.)*
- **FR-020**: The backend MUST NOT send audio, video, scores, or practice data to any off-machine service, and MUST NOT emit telemetry. Any off-machine use needs explicit per-use opt-in recorded in the score's provenance.
- **FR-021**: The backend MUST return clear, specific errors for undecodable files, files without an audio track, invalid scores, unknown identifiers, and requests made in the wrong state.
- **FR-022**: Long-running analysis MUST report progress and completion state to the client without blocking other requests, and MUST be queryable after the client disconnects, while the backend keeps running.

### Key Entities

- **Score**: A piece of music. Has structure (measures, notes, repeats and endings, unfolded order, sections), provenance, review status and a consistency flag.
- **Take**: One recording of a score. Has the submitted audio or video file (only its audio is analysed), a state (receiving, complete, analysed; a take becomes complete once its whole file is received), and a link to its score.
- **Analysis**: The result of processing one take against one score. Holds the matched notes (with measured pitch and onset), unmatched or wrong notes, the count of notes skipped because they sound together, alignment confidence, and the version of the analysis that made it.
- **Report**: A presentation of one analysis or an aggregate over several. Holds deviations, the named reference, the take's overall tuning offset from A4 = 440 Hz, sample counts, findings, and the score's review status at the time.
- **Self-Rating**: The player's own assessment of a take, given before seeing its report. One of poor, average or above average.
- **Aggregate Statistics**: Deviations summed over the takes of one score, grouped by pitch, string, position, section and subdivision.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A script with no user interface can go from importing a score to getting a report for a recorded take, using only the backend's documented contract.
- **SC-002**: A valid score imports and is ready for use in under 5 seconds.
- **SC-003**: A completed take of up to 5 minutes is analysed in no more than the take's own length on a typical laptop.
- **SC-004**: On fixture takes with known ground truth, at least 95% of correctly played notes are matched to the right score note, including takes with restarts and skipped passages.
- **SC-005**: Pitch deviations on fixture takes fall within 5 cents of ground truth, and onset deviations within 20 ms. On fixture takes recorded with a known uniform tuning offset, the reported offset falls within 3 cents of ground truth and per-note deviations still meet the 5-cent tolerance.
- **SC-006**: Running analysis twice on the same take gives identical results in 100% of test cases.
- **SC-007**: In 100% of test cases, no performance-derived data is available for a take before its audio has been fully received.
- **SC-008**: 100% of reports state their intonation reference, their sample counts, and the review status of their score.
- **SC-009**: No network traffic carries audio, video, scores or practice data in any test run.
- **SC-010**: *(Removed with FR-019.)*
- **SC-011**: On fixture takes of a different piece from the selected score, 100% are marked low confidence, give no per-note deviations, and are left out of the score's aggregate.

## Assumptions

- A single player uses the backend on their own machine, so no accounts or sign-in are needed. The backend is reachable only from that machine.
- The front end (score display, recording controls, report screens) is a separate, later feature. This feature covers the engine and its contract only.
- Audio capture from a microphone happens in the client; the client records the whole take, then sends it as one audio or video file. The backend does not accept a live stream.
- The instrument is the cello. Pitch range, string and position assignments are built for it.
- Score input is MusicXML. PDF scores are converted ahead of time by a separate tool and read from sidecar files.
- The stack in the constitution (Python, pYIN or CREPE, SQLite) is for the plan to decide; this spec does not fix it.
- Reports from older analyses are kept while the backend runs, and are marked with the analysis version that made them.
- Durable storage (data surviving a restart) and deletion are out of scope here and left to a later feature. Requirements that say "stored" mean held for the life of the running backend.
- Decoding of take files is handed to a general multimedia library rather than written for each format; the plan picks the library. Takes in lossy formats are accepted even though they may slightly reduce timing and pitch accuracy.
- Ear training is a setting that is off by default.
- Typical laptop means a recent consumer machine without a dedicated GPU.

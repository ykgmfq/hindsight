# Feature Specification: Desktop App

**Feature Branch**: `002-desktop-app`

**Created**: 2026-12-13

**Status**: Draft

**Input**: User description: "desktop app"

## Overview

The desktop app is the cellist's way into Hindsight.
It puts a window around the engine delivered by [001-headless-backend](../001-headless-backend/spec.md): the player opens a score, adds a recording of their playing as a take, and reads what the engine found.
It runs as one process on the player's own machine.

Everything the product decides (what is analysed, which reference is used, what counts as a finding) already belongs to the engine.
This feature is about presenting it.
The app does not record: the player records with a tool of their choice and gives the app the finished audio or video file.
Recording inside the app is a later feature.

## Clarifications

### Session 2026-12-13

- Q: How faithful must the score display be? → A: One cello staff with clefs, key and time signatures, notes, rests, ties, accidentals, barlines, repeats, endings, and string and fingering marks, in systems that wrap with the window; other MusicXML elements (dynamics, slurs, articulations, text) are not drawn.
- Q: How does the app get the provenance of a score without an OMR sidecar? → A: It asks when the score is opened, in one dialog with provenance (hand-authored preselected, or publisher MusicXML) and initial review status (`unreviewed` preselected); confirming imports the score, cancelling adds nothing.
- Q: Which languages must the interface ship in? → A: English only, with all user-facing text prepared for translation so other languages can be added without code changes.
- Q: How are per-note deviations shown on the notation? → A: Each analysed note carries a mark whose shape and colour give the direction (sharp/flat, early/late) and whose size gives the amount; selecting the note by mouse or keyboard shows its exact cents and milliseconds.
- Q: How must the app be delivered for this feature to be done? → A: As a native executable built from source; packaging (Flatpak, desktop entry, icon, app metadata, Flathub) is a later feature, and working sandboxed (FR-031) is still tested.

### Session 2026-12-14

- Q: When the player played a written note more than once in a take (a repeat pass, or a restarted passage), which playing does the notation's mark show? → A: The latest pass or attempt by default, with a switch to the others, and the selected note's details list every playing.
- Q: When the player re-runs analysis on a stored take, what must the app show so they can tell whether the result changed? → A: The new report next to the previous one, each naming the analysis version, intonation reference and version, and decoder version that produced it, with a statement of whether the tuning offset and the per-note deviations differ (or that nothing differs).
- Q: Should the player be able to change the size of the notation (zoom), beyond the window width and the system's text scale? → A: No, for now: the notation has one fixed size that follows the system's text scale; zoom is a later feature.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Open a score and trust it (Priority: P1)

The player picks a MusicXML file (with its OMR sidecar, if it was converted from a PDF).
The app imports it, shows it as notation, and shows where it came from and whether anyone has checked it.
The player can mark a score as checked or corrected after proofreading it against the paper original.

**Why this priority**: Every other step needs a score on screen.
A wrong score turns correct playing into "mistakes", so the score's status must be visible from the start.

**Independent Test**: Open a hand-authored score, an OMR score with a sidecar, and a score whose measures do not fit the time signature.
Each shows its provenance and status, and no take can be added to the inconsistent score.

**Acceptance Scenarios**:

1. **Given** a valid MusicXML file without a sidecar, **When** the player opens it and confirms the provenance dialog (hand-authored and `unreviewed` preselected), **Then** the score appears as notation with its title, provenance and review status, and it joins the score list.
2. **Given** a score converted by OMR with a sidecar next to it, **When** it is opened, **Then** the tool, version and status `unreviewed` are shown, and the status is visible wherever the score is shown.
3. **Given** a score whose measures do not add up to the time signature, **When** it is opened, **Then** the app flags it, lists the issues (measure, voice, expected and actual length), and offers no way to add a take to it.
4. **Given** a score with repeats and endings, **When** it is shown, **Then** the written structure is shown and the playing order is available.
5. **Given** a score file already in the list, **When** the player opens it again, **Then** the app says so and names the existing score.
   **Given** a changed file with the same title, **Then** it is added as a new score with a warning about the name clash.
6. **Given** an `unreviewed` score, **When** the player marks it `checked` or `corrected`, **Then** the status changes everywhere it is shown, and reports made earlier keep the status they were made with.
7. **Given** a file that is not valid MusicXML, or a sidecar that is invalid, **When** it is opened, **Then** the app says what is wrong in plain words and nothing is added.
8. **Given** a score with several parts where the cello part is ambiguous, **When** it is opened, **Then** the player is asked which part to use.

---

### User Story 2 - Add a take from a file (Priority: P1)

The player selects a score, chooses an audio or video file with a recording of their playing, and the app hands the whole file to the engine and starts analysis.
The player may choose several files at once.

**Why this priority**: Without a take there is nothing to analyse.
Taking only finished files keeps the silence rule by construction: the app never listens while the player plays.

**Independent Test**: Add an audio file and a video file as takes of a fixture score.
Each becomes a take, is analysed, and shows which audio track was used.

**Acceptance Scenarios**:

1. **Given** a usable score is selected, **When** the player chooses an audio file, **Then** a take is stored with the score, labelled with the file's name, and analysis starts without further steps.
2. **Given** a video file, **When** it is chosen, **Then** only its audio is used, and the take says so.
3. **Given** a file with several audio tracks, **When** it is chosen, **Then** the take shows which track was used and why.
4. **Given** several files chosen at once, **When** they are added, **Then** each becomes its own take, and analyses run one after another with queued takes shown as queued.
5. **Given** a file that cannot be decoded, a video without an audio track, or a file over the size or duration limit, **When** it is chosen, **Then** it is rejected with a specific reason in plain words, the take stays incomplete, and the player can try another file.
6. **Given** a file that is still being written, or changes while it is being copied, **When** it is chosen, **Then** the attempt fails with a "source changed" message, the take stays incomplete, and the player can try again later.
7. **Given** a take is not yet complete, **When** the player opens it, **Then** the app shows its state and no analysis, position or performance data.
8. **Given** the player's original file, **When** it is added, **Then** it is only read and is not modified, renamed or moved.
9. **Given** a score that is inconsistent, **When** the player tries to add a take, **Then** the app says why it cannot and adds nothing.
10. **Given** a recording that is under one second or silent, **When** it is added, **Then** the take is kept and the engine reports it as not analysable, with the reason, which the app shows.

---

### User Story 3 - Read the report on a take (Priority: P1)

After a take is added, the app shows analysis progress and, when it is done, the take's report: intonation and rhythm against the score, with the reference named.
The player can keep working while analysis runs.

**Why this priority**: The report is what the recording is for; without it there is nothing to practise from.

**Independent Test**: Add a take of a fixture score, wait for analysis, and read a report that shows the tuning offset, per-note deviations on the notation, the reference name, and the score's review status.

**Acceptance Scenarios**:

1. **Given** analysis is running, **When** the player looks at the take, **Then** the app shows the stage and a progress fraction only, and the rest of the app stays usable.
2. **Given** a completed analysis, **When** the report opens, **Then** it shows the take's overall tuning offset from A4 = 440 Hz, a direction mark on each analysed note (exact intonation in cents and onset deviation in milliseconds when the note is selected), tempo drift by section, and the name and version of the intonation reference.
3. **Given** the take has restarts or skipped passages, **When** the report opens, **Then** the jumps are shown and the rest of the take is shown aligned.
   **Given** a written note was played more than once (a repeat pass or a restarted passage), **Then** the notation shows the latest playing by default, the player can switch to another pass or attempt, and the details of a selected note list every playing.
4. **Given** notes the player got wrong, played extra, or missed, **When** the report opens, **Then** they are shown as such, apart from the correctly played notes.
5. **Given** a take that the engine marks low confidence, **When** the report opens, **Then** the app shows the status, the reason and the tuning offset, shows no per-note deviations, and says the take is left out of the score's overall figures.
6. **Given** a take the engine cannot analyse (too short, silent, no pitched notes, undecodable), **When** the player opens it, **Then** the app shows the reason in plain words and keeps the take.
7. **Given** a take on an `unreviewed` score, **When** its report opens, **Then** it carries a visible notice that the score is unreviewed.
8. **Given** the counts of notes left out (double stops, grace notes, trills, harmonics), **When** the report opens, **Then** each count is shown with its reason.
9. **Given** a stored take, **When** the player asks for analysis to run again, **Then** the app starts a new analysis and shows the new report next to the previous one, each naming the analysis version, intonation reference and version, and decoder version that produced it, and states whether the tuning offset and the per-note deviations differ (or that nothing differs).
   **Given** the stored copy of the take's file is missing or changed, **When** analysis is run again, **Then** the app shows the engine's reason and keeps the earlier report.

---

### User Story 4 - See patterns across takes (Priority: P2)

For one score, the app shows the combined report over all of its analysed takes: deviations grouped by pitch, string, position, section and subdivision, each with its sample count, and findings phrased as patterns the player can act on.

**Why this priority**: Single takes are noisy; the patterns that repeat across takes are what the player can actually fix.

**Independent Test**: With three or more analysed takes on one score, open the score's overall report and see grouped figures with n, and at least one finding when the samples support it.

**Acceptance Scenarios**:

1. **Given** several analysed takes of one score, **When** the player opens the overall report, **Then** groups by pitch, string, position, section and subdivision are shown, each with n and the size of its spread.
2. **Given** enough samples for a pattern, **When** the report shows a finding, **Then** it reads as a concrete pattern with its n, for example "C#4 averages -18 cents, n=34".
3. **Given** the overall report covers one take only, **When** it opens, **Then** it is marked low-sample, shows n and gives no findings.
4. **Given** takes were left out (low confidence, not analysable, not analysed, unrated), **When** the report opens, **Then** it says how many and why.
5. **Given** notes without string or fingering marks, **When** the report opens, **Then** it says how many were left out of the string and position groups.
6. **Given** an `unreviewed` score, **When** the overall report opens, **Then** it carries the unreviewed notice.

---

### User Story 5 - Rate yourself before the report (Priority: P2)

When ear training is switched on, the app asks the player to rate the take (poor, average or above average) before it shows anything from the report, and then shows the report with the rating next to it.

**Why this priority**: Comparing one's own judgement with the measured result trains the ear; the constitution requires this step wherever the feature is on.

**Independent Test**: Switch ear training on, add a take, and verify that no figure from the report is reachable until a rating is given.

**Acceptance Scenarios**:

1. **Given** ear training is on and a take has no rating, **When** the player opens the take, **Then** the app asks for a rating and shows no report figure, finding or per-note mark, anywhere in the app.
2. **Given** the player gives a rating, **When** the report is shown, **Then** it appears together with the rating, and the rating can no longer be changed.
3. **Given** ear training is on, **When** the overall report is shown, **Then** unrated takes are left out and counted, so the overall report cannot reveal them.
4. **Given** ear training is off (the default), **When** the player opens a take, **Then** the report is shown directly, without a rating.
5. **Given** the player switches ear training on or off, **When** the setting changes, **Then** it takes effect for takes whose reports have not been returned yet, and reports already returned are unaffected.

---

### Edge Cases

- The player quits or closes the window while takes, ratings or reports exist: the app warns that they will be lost (FR-027) and lets the player cancel.
- The player quits while analysis is running: the warning also says that analysis will stop.
- A take is long: the app refuses files over the engine's limits (default 4 GiB or 30 minutes) with the engine's specific reason, and says what the limits are.
- The player adds a recording of a different piece from the one selected: the take is kept and shown as low confidence (User Story 3).
- Scores or takes are very numerous (a few dozen takes per score): lists stay usable and the overall report opens at once.
- The window is resized, the display is high-DPI or the system uses a dark theme or high-contrast style: the score and the report remain readable.
- The system style changes while the app is open: the app follows it at once.
- A take is analysed while another is already analysing: the second waits, and its state shows as queued.
- The engine returns an error with a reason the app does not know (the set can grow): the app shows the engine's message and keeps working.

## Requirements *(mandatory)*

### Functional Requirements

**Silence rule (constitution Principle I)**

- **FR-001**: The app MUST NOT capture audio and MUST NOT request access to any audio or video input device.
  A take enters the app only as a complete audio or video file.
- **FR-002**: The app MUST NOT obtain, request or hold performance-derived information about a take before the take is complete.
- **FR-003**: The app MUST NOT show or sound any live information about a performance, and MUST NOT play, follow or highlight the score in time with anything.
  The score is static notation that the player scrolls by hand.

**Scores**

- **FR-004**: The player MUST be able to open a MusicXML score (`.musicxml`, `.xml` or `.mxl`) and, where one exists next to it, its OMR sidecar, and to see it as notation.
  The notation is the cello part on one staff: clefs, key and time signatures, notes, rests, ties, accidentals, barlines, repeats, endings, and string and fingering marks, laid out in systems that wrap to the window width.
  Other MusicXML elements (dynamics, slurs, articulations, ornaments, text) are not drawn, and their absence MUST NOT prevent opening the score.
  The notation is drawn at one fixed size that follows the system's text scale; it has no zoom control.
- **FR-005**: The app MUST show every score's provenance and review status wherever the score appears (list, score view, reports), and MUST show unreviewed scores as unreviewed.
- **FR-006**: The app MUST let the player change a score's review status.
  When a score without an OMR sidecar is opened, the app MUST ask in one dialog for its provenance (hand-authored, preselected, or publisher MusicXML) and its initial review status (`unreviewed`, preselected); confirming imports the score, and cancelling adds nothing.
- **FR-007**: The app MUST flag a score whose measures do not fit its time signature on opening, show the issues, and MUST NOT allow a take to be added to it or analysed against it.
- **FR-008**: The app MUST show the written structure and the unfolded playing order of a score.
- **FR-009**: The app MUST show duplicate and name-clash outcomes of opening a score, and MUST NOT overwrite a score.

**Takes**

- **FR-010**: The player MUST be able to choose one or more audio or video files with the system's file chooser and add each as a take of the selected score.
- **FR-011**: For a video file, or a file with several audio tracks, the app MUST show which audio track was used and why.
- **FR-012**: The app MUST show each take's state (receiving, complete, queued, analysing, analysed, not analysable, low confidence, failed) in plain words.
- **FR-013**: When a file is rejected (undecodable, no audio track, over the size or duration limit, or changed while being copied), the app MUST show the engine's specific reason, keep the take incomplete, and let the player try again.
- **FR-014**: The app MUST only read the player's score, sidecar and recording files, and MUST NOT modify, rename, move or delete them.

**Reports**

- **FR-015**: The app MUST start analysis when a take is complete, show only stage and progress while it runs, and stay usable meanwhile.
- **FR-016**: The take report MUST show the overall tuning offset, per-note intonation and onset deviation on the notation, tempo drift by section, recorded jumps, wrong, extra and missed notes, and counts of left-out notes by reason.
  On the notation, each analysed note MUST carry a mark whose shape and colour give the direction (sharp or flat, early or late) and whose size gives the amount; selecting a note by mouse or keyboard MUST show its exact deviation in cents and milliseconds, and the same values MUST be available to screen readers.
  Where a note was played more than once, the marks MUST show the latest pass or attempt unless the player switches, and the selected note's details MUST list every playing.
- **FR-017**: Every report MUST show the name and version of the intonation reference, the sample counts behind each figure, and the score's review status, with a visible notice when the score was unreviewed.
- **FR-018**: For a low-confidence take, the app MUST show no per-note deviations, only the status, reason and tuning offset.
- **FR-019**: The overall report for a score MUST show groups by pitch, string, position, section and subdivision, each with n, show which takes were left out and why, mark low-sample reports, and show findings only where the engine gives them.
- **FR-020**: The player MUST be able to re-run analysis on a stored take and see whether the result differs.
  The new report is shown next to the previous one, each naming its analysis version, intonation reference and version, and decoder version, with a statement of whether the tuning offset and the per-note deviations differ.
  If the stored copy of the file is missing or changed, the app MUST show the engine's reason and keep the earlier report.
- **FR-021**: Reports MUST be shown only for a complete, analysed take, never earlier.

**Ear training**

- **FR-022**: The player MUST be able to switch ear training on and off in the app's settings; it is off by default.
- **FR-023**: While ear training is on, the app MUST ask for a rating and MUST NOT show any figure, finding or mark from a take's report until the rating is given, nor reveal an unrated take's figures through the overall report.
- **FR-024**: A rating MUST be shown together with its report and MUST be unchangeable once the report has been returned.

**Privacy and platform**

- **FR-025**: The app MUST run as one process that embeds the engine, on the player's machine, and MUST NOT send audio, scores or practice data anywhere, open a network listener, or emit telemetry.
- **FR-026**: The app MUST run on the GNOME desktop on Linux, and show the engine's specific error message in plain words whenever an operation fails.
- **FR-027**: The app MUST hold scores, takes, analyses, reports and ratings only for the life of the session, as the engine does, and MUST warn the player before quitting whenever any take, rating or report would be lost, saying what will be lost.

**Desktop integration**

- **FR-028**: The app's look and behaviour MUST follow the GNOME Human Interface Guidelines: standard window structure and navigation, system file choosers, the system's light or dark style and accent, and standard dialogs for warnings and confirmations.
- **FR-029**: The app MUST adapt its layout to window widths from a narrow phone-like width to a full-screen desktop, without hiding any function and without horizontal scrolling of anything but the score.
- **FR-030**: Every function MUST be reachable and usable by keyboard alone, with the usual GNOME shortcuts, and MUST expose its controls and states to screen readers.
  Reports MUST NOT rely on colour alone to tell sharp from flat or early from late.
- **FR-031**: The app MUST work when sandboxed, reading only the files the player has chosen through the system's file chooser.
  This is verified by running the built executable in a sandbox; packaging the app is not part of this feature.
- **FR-032**: The app MUST ship in English, and all user-facing text, including plain-word states and engine reasons, MUST go through the system's standard translation mechanism, so that a language can be added without changing code.

### Key Entities *(include if feature involves data)*

- **Score**: A piece as the engine holds it: notation, provenance, review status, consistency flag with issues, unfolded order, sections.
  Shown in the score list and score view.
- **Take**: One recording of a score, added from an audio or video file.
  Has a state, a label, a duration, the audio track used, a possible rating, and the reason of the last failure.
- **Analysis**: The result of processing one take against one score, with progress, outcome and the versions that made it.
- **Report**: An immutable view of one analysis (take report) or of several (overall report), with the named reference, the score's status, groups, findings and counts.
- **Self-rating**: The player's own assessment of a take, given before seeing its report.
- **App settings**: Ear training on or off.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 100% of test sessions, the app opens no audio or video input device, and no performance-derived figure, mark or sound is available for a take before its file is complete.
- **SC-002**: A player who has a MusicXML file and a recording can go from launching the app to reading a first take report in under 3 minutes, plus the time needed to analyse.
- **SC-003**: After a take of up to 5 minutes is added, its report is shown within the take's own length on a typical laptop (a recent consumer machine without a dedicated GPU), with a target of under 30 seconds.
- **SC-004**: While analysis runs, every interaction (scrolling a score, opening a take, switching scores) responds in under 100 ms.
- **SC-005**: 100% of reports shown state their intonation reference, their sample counts and the review status of their score, and 100% of reports on unreviewed scores show the notice.
- **SC-006**: With ear training on, in 100% of test cases no figure, finding or mark of an unrated take can be reached anywhere in the app before it is rated.
- **SC-007**: In 100% of test sessions, the app opens no network connection and sends no data off the machine.
- **SC-008**: In usability testing, at least 9 of 10 players find a given note's deviation on the notation and say whether it was sharp or flat, early or late, without help.
- **SC-009**: In 100% of test cases where a score is inconsistent, adding takes and analysis are unavailable for it and the player is told why.
- **SC-010**: In 100% of test cases, a file that cannot be used is rejected with a specific reason in plain words, and produces no report.
- **SC-011**: The app passes a review against the GNOME Human Interface Guidelines with no open findings, and every function can be completed with the keyboard alone.
- **SC-012**: At the narrowest supported width (360 px) all functions remain usable, and the score and reports stay readable.

## Assumptions

- A single player uses the app on their own machine, so there are no accounts or sign-in.
- The instrument is the cello, as in the engine.
- The app builds on the engine as delivered by 001-headless-backend and does not change what the engine analyses or reports.
  Where the app needs something the engine lacks, that is a separate engine change.
- The player records with a tool of their choice and hands over one finished audio or video file per take, as the engine requires.
  Recording inside the app is a later feature and must then keep the silence rule of constitution Principle I.
- Nothing is kept after the app quits: the session is the unit of use, as for the engine.
  Durable storage, deletion and carrying a sidecar's review status across sessions belong to a later feature, together with the engine change they need.
  The player's own score and recording files are never touched, so the player can open them again next session.
- The player may read the score from the screen while playing.
  The notation does not move by itself, since automatic page turns would follow the player's position.
- Recording in the app, listening back to a take, editing scores, converting PDFs, showing a live tuner and zooming the notation are out of scope for this feature.
- The feature delivers a native executable built from source.
  Packaging and distribution (Flatpak, desktop entry, icon, app metadata, Flathub) belong to a later feature.
- The target is the GNOME desktop on Linux (x86_64 and aarch64).
  macOS and Windows are not targeted by this feature, although the engine itself runs on macOS.
- Design scale: one user, pieces of up to about 3,000 unfolded notes, takes of up to 30 minutes, a few dozen takes per score.

## Constitution Check (Principle I)

This feature has no capture, so the app cannot give live feedback: it uses no input device (FR-001), obtains nothing derived from a take before the file is complete (FR-002), and shows only static notation (FR-003).
Reports are reachable only for a complete, analysed take (FR-021), and with ear training on only after rating (FR-023).
The check is repeated in the plan, and again in the later feature that adds recording.

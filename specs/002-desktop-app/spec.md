# Desktop App

**Status**: Living spec (delivered 2026-12-19)
**Origin**: 002-desktop-app

## Overview

The desktop app is the cellist's way into Hindsight.
It puts a window around the engine of [001-headless-backend](../001-headless-backend/spec.md): the player opens a score, adds a recording of their playing as a take, and reads what the engine found.
It works on one score at a time, the one that is loaded, and keeps the reports short enough to take in at a glance.
It runs as one process on the player's own machine.

Everything the product decides (what is analysed, which reference is used, what counts as a finding) belongs to the engine.
The app presents it.
The app can also record: the player records their playing in the app, saves the recording as an Opus file (`.opus`) they choose the place of, and the app adds that file as a take like any other (FR-040).
Takes, ratings and reports stay session-only; the saved audio file is the only thing that outlives the session.
The player may still record with a tool of their choice and give the app a finished audio or video file.

The app is a native executable built from source for the GNOME desktop on Linux.

## Screens and navigation

- **Window**: the loaded score's page, with **Open Score…** in the header.
  There is no list of scores: opening a score loads it in place of the one before (FR-033).
  With no score yet, an empty state reads "Open a MusicXML score to begin" and offers **Open Score…**.
- **Score page** (for the loaded score), with three views: **Score** (the notation, the consistency banner, the provenance and review row, the playing order), **Takes** (each take with its label, state in plain words and, while analysing, stage and progress fraction) and **Overview** (the overall report).
  The view switcher sits in the header when the window is wide and at the bottom when it is narrow.
- **Take page**, opened from the take list: one page with no views to switch between.
  The **notation** with its deviation marks fills it, and a **side panel** sits on its start side (left), as in the system's document viewer: the **at-a-glance panel** of three tiles (concert pitch, tempo and accuracy, each one large figure or word with one short phrase) on top, and the **selected note's details** below it (FR-034).
  With no note selected, the details area says "Select a note to see how it was played".
  The panel can be hidden and shown again (**F9** or a header button).
  In a narrow window it opens over the notation instead of beside it, and starts hidden.
  While it is hidden, the header shows the concert pitch as a short line, and a selected note's details appear in one line under the notation.
  The first tile is the pitch the engine inferred for the take (FR-035).
  There is no per-note table: the notation is the one place where single notes are read.
  Its header has **Analyse Again**, and the panel has an **About this analysis** button for the versions, the comparison and the earlier reports.
- **Recording bar**: started from the Score view of a loaded score with **Record** in the header, and shown as a bar along the bottom edge of the Score view, under the notation.
  The bar holds the word "Recording", the elapsed time, **Stop** and **Discard**, and nothing else (FR-003, FR-040).
  The score stays visible above it, and the player reads and scrolls it by hand.
  The bar does not move the notation when it appears or disappears.
  In a narrow window the bar gives way to a recording page that takes the whole window in place of the score and shows only the elapsed time and the same controls.
  While recording, every other function of the app is unavailable (FR-040).
- **Full-screen score**: a mode of the Score view alone, in which the loaded score's notation fills the screen one page at a time, with no scrolling (FR-037).
  The Take page has no full-screen mode.
  Nothing but the notation and a status line at the bottom edge is shown, and no other function of the app is available in it.
- **Dialogs**:
  - *Score Origin* appears when a score without an OMR sidecar is opened (FR-006).
  - *Choose Part* appears when the cello part is ambiguous.
  - *Replace Score?* appears when opening a score would drop takes, ratings or reports (FR-033).
  - *Change Review Status* is reached from the review row of the Score page.
  - *Quit?* appears when quitting would lose work (FR-027).
  - *Discard this recording?* appears when the player discards a recording or cancels its save chooser (FR-040).
  - *Preferences* holds the ear-training switch, the switch for showing milliseconds beside note fractions (FR-036) and the range of each scale: cents narrow, normal or wide, onset narrow or normal (FR-038).
- File choosers are the system's, filtered to MusicXML (`.musicxml`, `.xml`, `.mxl`) for scores, and to audio and video for takes, with several files selectable.

## Clarifications

### Session 2026-12-19

- Q: When the player can "record and save" a take in the app, what should "save" mean? → A: Record in the app, save the recording as an audio file to a place the player chooses, and add that finished file as a take through the existing file path; takes, ratings and reports stay session-only (FR-027 unchanged).
- Q: While a recording is running, what should the app show on screen? → A: The normal Score view stays, with the recording controls in a bar along the bottom edge under the notation; in a narrow window the bar gives way to a minimal recording page with only the elapsed time and the controls, in place of the score. (A left side panel was considered and rejected as against the GNOME Human Interface Guidelines: a sidebar is for navigation or related content, not for the controls of a mode.) The rest of the app is disabled while recording.
- Q: If the player presses Stop and then cancels the save chooser, or tries to quit while a recording is running, should the app ask before throwing the audio away? → A: Yes. Cancelling the save chooser asks "Discard this recording?" with Keep (default) and a destructive Discard; quitting or closing while recording or before saving shows the Quit? dialog saying the recording will be lost, with Cancel (default) and a destructive Quit.
- Q: Which microphone should a recording use: the system's default input, or one the player picks inside the app? → A: The system's default input only, with no picker in the app; if there is none, or it disappears mid-recording, the app says so in plain words and keeps what was captured, if anything, for the save step.
- Q: What should happen when a recording reaches the length or size the engine accepts (by default 30 minutes or 4 GiB)? → A: It stops by itself at the limit, says why in plain words and offers the save step as usual; the bar states the limit when the recording starts and shows no countdown.
- Decision (player's instruction, after the plan): the recording is saved as Opus in an `.opus` file, encoded through FFmpeg, not as WAV, and at 48 kHz; the analysis keeps its own lower rate. (AAC in `.m4a` was chosen for a while and dropped again.)

## User Scenarios & Testing

### User Story 1 - Open a score and trust it (Priority: P1)

The player picks a MusicXML file (with its OMR sidecar, if it was converted from a PDF).
The app imports it, loads it in place of any score before it, shows it as notation, and shows where it came from and whether anyone has checked it.
The player can mark a score as checked or corrected after proofreading it against the paper original.

A wrong score turns correct playing into "mistakes", so the score's status must be visible from the start.

**Independent Test**: Open a hand-authored score, an OMR score with a sidecar, and a score whose measures do not fit the time signature.
Each shows its provenance and status, and no take can be added to the inconsistent score.

**Acceptance Scenarios**:

1. **Given** a valid MusicXML file without a sidecar, **When** the player opens it and confirms the provenance dialog (hand-authored and `unreviewed` preselected), **Then** the score appears as notation with its title, provenance and review status, as the loaded score.
2. **Given** a score converted by OMR with a sidecar next to it, **When** it is opened, **Then** the tool, version and status `unreviewed` are shown, and the status is visible wherever the score is shown.
3. **Given** a score whose measures do not add up to the time signature, **When** it is opened, **Then** the app flags it, lists the issues (measure, voice, expected and actual length), and offers no way to add a take to it.
4. **Given** a score with repeats and endings, **When** it is shown, **Then** the written structure is shown and the playing order is available.
5. **Given** the loaded score's file, **When** the player opens it again, **Then** the app says it is already loaded and changes nothing.
   **Given** a different file, or a changed file with the same title, **Then** it replaces the loaded score (scenario 9).
6. **Given** an `unreviewed` score, **When** the player marks it `checked` or `corrected`, **Then** the status changes everywhere it is shown, and reports made earlier keep the status they were made with.
7. **Given** a file that is not valid MusicXML, or a sidecar that is invalid, **When** it is opened, **Then** the app says what is wrong in plain words, and the loaded score, if any, stays as it was.
8. **Given** a score with several parts where the cello part is ambiguous, **When** it is opened, **Then** the player is asked which part to use, and cancelling leaves the loaded score as it was.
9. **Given** a loaded score without takes, **When** the player opens another score, **Then** it replaces the loaded one at once.
   **Given** a loaded score with takes, ratings or reports, **When** the player opens another score, **Then** the app first says what would be lost (as in FR-027) and offers Cancel (the default) and a destructive Replace.
   Cancelling, or any failed open, leaves everything as it was.

---

### User Story 2 - Add a take from a file (Priority: P1)

The player chooses an audio or video file with a recording of their playing, and the app hands the whole file to the engine and starts analysis.
The player may choose several files at once.

A take enters analysis only as a finished file, so nothing is analysed while the player plays; recording the file in the app is covered by FR-040.

**Independent Test**: Add an audio file and a video file as takes of a fixture score.
Each becomes a take, is analysed, and shows which audio track was used.

**Acceptance Scenarios**:

1. **Given** a usable score is loaded, **When** the player chooses an audio file, **Then** a take is stored with the score, labelled with the file's name, and analysis starts without further steps.
2. **Given** a video file, **When** it is chosen, **Then** only its audio is used, and the take says so.
3. **Given** a file with several audio tracks, **When** it is chosen, **Then** the take shows which track was used and why.
4. **Given** several files chosen at once, **When** they are added, **Then** each becomes its own take, and analyses run one after another with waiting takes shown as queued.
5. **Given** a file that cannot be decoded, a video without an audio track, or a file over the size or duration limit, **When** it is chosen, **Then** it is rejected with a specific reason in plain words, the take stays incomplete, and the player can choose another file for it.
6. **Given** a file that is still being written, or changes while it is being copied, **When** it is chosen, **Then** the attempt fails with a "source changed" message, the take stays incomplete, and the player can try again later.
7. **Given** a take is not yet complete, **When** the player opens it, **Then** the app shows its state and no analysis, position or performance data.
8. **Given** the player's original file, **When** it is added, **Then** it is only read and is not modified, renamed or moved.
9. **Given** a score that is inconsistent, **When** the player tries to add a take, **Then** the app says why it cannot and adds nothing.
10. **Given** a recording that is under one second or silent, **When** it is added, **Then** the take is kept and the engine reports it as not analysable, with the reason, which the app shows.

---

### User Story 3 - Read the report on a take (Priority: P1)

After a take is added, the app shows analysis progress and, when it is done, the take's report: intonation and rhythm against the score, with the reference named.
The player can keep working while analysis runs.

The report is what the recording is for; without it there is nothing to practise from.

**Independent Test**: Add a take of a fixture score, wait for analysis, and read a report that shows the inferred concert pitch, per-note deviations on the notation, the reference name, and the score's review status.

**Acceptance Scenarios**:

1. **Given** analysis is running, **When** the player looks at the take, **Then** the app shows the stage and a progress fraction only, and the rest of the app stays usable.
2. **Given** a completed analysis, **When** the report opens, **Then** the notation shows a direction mark on each analysed note (exact intonation in cents and onset deviation as a fraction of a note, for example "1/32 note late", when the note is selected), and the at-a-glance panel beside it gives the take in three tiles (inferred concert pitch first, then tempo and accuracy) with the name and version of the intonation reference.
   **Given** the report is open, **Then** the inferred concert pitch is the first tile, visible without scrolling or selecting anything, with the note that all marks are measured against it (FR-035).
3. **Given** the take has restarts or skipped passages, **When** the report opens, **Then** the jumps are shown and the rest of the take is shown aligned.
   **Given** a written note was played more than once (a repeat pass or a restarted passage), **Then** the notation shows the latest playing by default, the player can switch to another pass or attempt, and the details of a selected note list every playing.
4. **Given** notes the player got wrong, played extra, or missed, **When** the report opens, **Then** they are shown as such, apart from the correctly played notes.
5. **Given** a take that the engine marks low confidence, **When** the report opens, **Then** the app shows the status, the reason and the inferred concert pitch, shows no per-note deviations, and says the take is left out of the score's overall figures.
6. **Given** a take the engine cannot analyse (too short, silent, no pitched notes, undecodable), **When** the player opens it, **Then** the app shows the reason in plain words and keeps the take.
7. **Given** a take on an `unreviewed` score, **When** its report opens, **Then** it carries a visible notice that the score is unreviewed.
8. **Given** notes left out of the analysis (double stops, grace notes, ornaments, harmonics), **When** the take page opens, **Then** **About this analysis** says how many and for which reasons, and no line appears when none were left out.
9. **Given** a stored take, **When** the player asks for analysis to run again, **Then** the app starts a new analysis and shows the new report next to the previous one, each naming the analysis version, intonation reference and version, and decoder version that produced it, and states whether the tuning offset and the per-note deviations differ (or that nothing differs).
   **Given** the stored copy of the take's file is missing or changed, **When** analysis is run again, **Then** the app shows the engine's reason and keeps the earlier report.
10. **Given** an analysed take, **When** the take page opens, **Then** the at-a-glance panel holds three tiles and no tables or per-section, per-note or per-category lists, and the notation and the whole panel are visible together in a normal window.

---

### User Story 4 - See patterns across takes (Priority: P2)

For one score, the app shows the combined report over all of its analysed takes: deviations grouped by pitch, string, position, section and subdivision, each with its sample count, and findings phrased as patterns the player can act on.

Single takes are noisy; the patterns that repeat across takes are what the player can actually fix.

**Independent Test**: With three or more analysed takes on one score, open the score's overall report and see grouped figures with n, and at least one finding when the samples support it.

**Acceptance Scenarios**:

1. **Given** several analysed takes of one score, **When** the player opens the overall report, **Then** groups by pitch, string, position, section and subdivision are shown, each with mean, spread and n.
2. **Given** enough samples for a pattern, **When** the report shows a finding, **Then** it reads as a concrete pattern with its n, for example "C#4 averages -18 cents, n=34".
3. **Given** the overall report covers one take only, **When** it opens, **Then** it is marked low-sample, shows n and gives no findings.
4. **Given** takes were left out (low confidence, not analysable, not analysed, unrated), **When** the report opens, **Then** it says how many and why.
5. **Given** notes without string or fingering marks, **When** the report opens, **Then** it says how many were left out of the string and position groups.
6. **Given** an `unreviewed` score, **When** the overall report opens, **Then** it carries the unreviewed notice.

---

### User Story 5 - Rate yourself before the report (Priority: P2)

When ear training is switched on, the app asks the player to rate the take (poor, average or above average) before it shows anything from the report, and then shows the report with the rating next to it.

Comparing one's own judgement with the measured result trains the ear; the constitution requires this step wherever the feature is on.

**Independent Test**: Switch ear training on, add a take, and verify that no figure from the report is reachable until a rating is given.

**Acceptance Scenarios**:

1. **Given** ear training is on and a take has no rating, **When** the player opens the take, **Then** the app asks for a rating and shows no report figure, finding, per-note mark or outcome, anywhere in the app.
2. **Given** the player gives a rating, **When** the report is shown, **Then** it appears together with the rating, and the rating can no longer be changed.
3. **Given** ear training is on, **When** the overall report is shown, **Then** unrated takes are left out and counted, so the overall report cannot reveal them.
4. **Given** ear training is off (the default), **When** the player opens a take, **Then** the report is shown directly, without a rating.
5. **Given** the player switches ear training on or off, **When** the setting changes, **Then** it takes effect for takes whose reports have not been returned yet, and reports already returned are unaffected.

---

### User Story 6 - Record a take and save it (Priority: P1)

The player presses **Record** on the score they are about to play, plays, presses **Stop**, and saves the recording as an Opus file.
The saved file is then added as a take, so the player goes from playing to a report without another tool.

The saved file is the player's own recording, which they can keep, share or add again; nothing else of the session outlives it.

**Independent Test**: With a stand-in input playing a known tone, press Record, Stop and save a file; the file exists, is read-only for the app afterwards and becomes a take of the loaded score, which is analysed like a chosen file.

**Acceptance Scenarios**:

1. **Given** a loaded, consistent score, **When** the player presses **Record**, **Then** the Recording bar shows "Recording", the elapsed time, the limit and **Stop** and **Discard**, shows no level, waveform or pitch, and every other function of the app is unavailable.
2. **Given** a recording, **When** the player presses **Stop**, **Then** the system's save chooser opens with a name made from the score's title and the time and an `.opus` filter, and after the player chooses a place the file is written there once.
3. **Given** the file was saved, **Then** it is added as a take of the loaded score exactly as a chosen file is, the Takes view shows it, and the app only reads it from then on (FR-014).
4. **Given** a narrow window, **When** a recording runs, **Then** a recording page replaces the score and shows only the elapsed time and the same controls.
5. **Given** no score is loaded or the score is inconsistent, **Then** **Record** is unavailable and the app says why (FR-007).
6. **Given** a recording, **When** the player uses the keyboard only, **Then** Record, Stop and Discard are reachable by Tab and by their shortcuts, and screen readers hear that recording started and stopped.

---

### User Story 7 - Never lose a recording by accident (Priority: P1)

A recording is a performance the player cannot repeat, so the app asks before it throws one away and never loses one while it is being saved.

**Independent Test**: Stop a recording, cancel the save chooser, and verify that Keep returns to the chooser and loses nothing; quit while recording and verify the warning names the recording.

**Acceptance Scenarios**:

1. **Given** a stopped recording, **When** the player cancels the save chooser, **Then** "Discard this recording?" asks with **Keep** (the default) and a destructive **Discard**, and Keep returns to the chooser.
2. **Given** a recording, **When** the player presses **Discard**, **Then** the same question is asked.
3. **Given** a recording that is running, stopped but not saved, or being saved, **When** the player quits or closes the window, **Then** Quit? says the recording will be lost, with Cancel as the default, and Cancel leaves it as it was.
4. **Given** a long recording being saved, **Then** the window stays responsive and says it is saving, and Discard and a second save are unavailable until it ends.
5. **Given** a recording that is not yet saved, **Then** opening another score is unavailable.

---

### User Story 8 - Recording copes with problems (Priority: P2)

Inputs go missing, files fill disks and recordings run long; the player learns what happened in plain words and keeps what can be kept.

**Independent Test**: With stand-in backends that fail at start, fail mid-recording and run past the limit, verify each outcome below, and that an FFmpeg that cannot write Opus stops Record before any input is opened.

**Acceptance Scenarios**:

1. **Given** no audio server or no input, **When** the player presses **Record**, **Then** the app says which is missing in plain words and starts nothing.
2. **Given** the system's FFmpeg cannot write Opus, **When** the player presses **Record**, **Then** the app says so before any input is opened.
3. **Given** the input disappears during a recording, **Then** the recording stops, the app says so with the IO module's reason, and whatever was captured is offered for saving.
4. **Given** a recording reaches the engine's duration limit, **Then** it stops by itself, says why and offers the save chooser, with no countdown shown before.
5. **Given** the file cannot be written (disk full, place gone), **Then** the app says why, keeps the recording and opens the save chooser again after the player has read it.
6. **Given** the installed app is sandboxed without the audio permission, **Then** Record reports that PipeWire is not running.

---

### Edge Cases

- The player quits or closes the window while takes, ratings or reports exist: the app warns that they will be lost (FR-027) and lets the player cancel.
  Scores alone do not warn, because they are the player's own files and can be opened again.
- The input disappears during a recording, or none is available when the player presses **Record**: the app says so in plain words (FR-040) and keeps working.
- The player quits or closes the window while a recording is running or not yet saved: the warning says the recording will be lost (FR-027), and cancelling leaves the recording running or waiting to be saved.
- The player quits while analysis is running: the warning also says that analysis will stop.
- A recording reaches the engine's limits: it stops by itself and is offered for saving in full as far as the limit (FR-040).
- A take is long: the app refuses files over the engine's limits (default 4 GiB or 30 minutes) with the engine's specific reason, and says what the limits are.
- The player adds a recording of a different piece from the one selected: the take is kept and shown as low confidence (User Story 3).
- Takes are numerous (a few dozen per score): the take list stays usable and the overall report opens at once.
- The player opens another score while an analysis is running: the Replace Score? dialog says the analysis will be dropped and its result not shown.
- The window is resized, the display is high-DPI or the system uses a dark theme or high-contrast style: the score and the report remain readable.
- The system style changes while the app is open: the app follows it at once.
- A take is analysed while another is already analysing: the second waits, and its state shows as queued.
- The engine returns an error with a reason the app does not know (the set can grow): the app shows the engine's message and keeps working.
- Where the sandbox does not reveal an OMR sidecar beside the score, the Score Origin dialog offers **Add OMR sidecar…**, which opens a second file chooser.

## Requirements

### Functional Requirements

**Silence rule (constitution Principle I)**

- **FR-001**: The app MUST capture audio only while the player has started a recording (FR-040), and MUST NOT open or request any audio or video input device at any other time.
  A take enters analysis only as a complete audio or video file, either chosen by the player or saved from a finished recording.
- **FR-002**: The app MUST NOT obtain, request or hold performance-derived information about a take before the take is complete.
  While recording, the app keeps no analysis of the captured audio.
- **FR-003**: The app MUST NOT show or sound any live information about a performance, and MUST NOT play, follow or highlight the score in time with anything.
  This holds while recording: no level meter, tuner, waveform or pitch display is shown.
  The score is static notation that the player scrolls by hand.

**Scores**

- **FR-004**: The player MUST be able to open a MusicXML score (`.musicxml`, `.xml` or `.mxl`) and, where one exists next to it, its OMR sidecar, and to see it as notation.
  The notation is the cello part on one staff: clefs, key and time signatures, notes, rests, ties, accidentals, barlines, repeats, endings, and string and fingering marks, laid out in systems that wrap to the window width.
  Other MusicXML elements (dynamics, slurs, articulations, ornaments, text) are not drawn, and their absence MUST NOT prevent opening the score.
  The notation is drawn at one fixed size that follows the system's text scale; it has no zoom control.
- **FR-005**: The app MUST show every score's provenance and review status wherever the score appears (score page, reports), and MUST show unreviewed scores as unreviewed.
- **FR-006**: The app MUST let the player change a score's review status.
  When a score without an OMR sidecar is opened, the app MUST ask in one dialog for its provenance (hand-authored, preselected, or publisher MusicXML) and its initial review status (`unreviewed`, preselected); confirming imports the score, and cancelling adds nothing.
- **FR-007**: The app MUST flag a score whose measures do not fit its time signature on opening, show the issues, and MUST NOT allow a take to be added to it or analysed against it.
- **FR-008**: The app MUST show the written structure and the unfolded playing order of a score.
- **FR-009**: Opening the file that is already loaded MUST say so and change nothing.
- **FR-033**: The app MUST work on one loaded score at a time and MUST NOT offer a list of scores.
  Nothing of a replaced score survives, neither its takes, ratings and reports nor the stored copies of its recordings, and opening the same file again starts that score afresh ([ADR 0028](../../docs/adr/0028-an-engine-lives-exactly-as-long-as-its-score.md)).
  Opening a score replaces the loaded one, but only after the import has succeeded: a failed or cancelled open MUST leave the loaded score, its takes, ratings and reports untouched.
  When the loaded score has takes, ratings or reports, or an analysis is running, the app MUST first say what would be lost, in the wording of FR-027, and offer Cancel (the default) and a destructive Replace.

**Takes**

- **FR-010**: The player MUST be able to choose one or more audio or video files with the system's file chooser and add each as a take of the loaded score.
- **FR-040**: The player MUST be able to record their playing in the app, and to save the finished recording as an Opus file (`.opus`), encoded with FFmpeg, at a place they choose with the system's file chooser.
  The file is mono Opus at 48 kHz and a bitrate fixed by the app, so it keeps more of the sound than the analysis needs; the engine decodes it to its own lower rate like any file (001-headless-backend), and the app MUST tell the player before recording starts if the system's FFmpeg cannot write Opus, so no performance is played into a recording that cannot be saved.
  Saving takes time for a long recording, so it runs without blocking the window, shows that it is saving, and offers nothing that would lose the recording until it ends.
  The take is analysed from the saved Opus file like any file; Opus is lossy, and lossy files are already accepted (001-headless-backend).
  Once saved, the file is added as a take of the loaded score exactly as a chosen file is (FR-010 to FR-015), and takes, ratings and reports stay session-only (FR-027).
  A recording is discarded only when the player confirms it: **Discard**, or cancelling the save chooser, asks "Discard this recording?" with **Keep** (the default, which returns to the save chooser) and a destructive **Discard**.
  A recording that is not saved is discarded, and a recording cannot be started on a score that is inconsistent (FR-007).
  Recording is controlled from the recording bar, or the recording page in a narrow window (Screens and navigation): **Record** starts it, **Stop** ends it and offers the save chooser, and **Discard** drops it after the confirmation above.
  While recording, the recording bar or page is the only thing that responds: opening a score, adding takes, opening a take, switching views, full-screen score, Preferences and Analyse Again are unavailable, and closing or quitting follows FR-027, which counts a recording that is running or not yet saved.
  A recording uses the system's default audio input, and the app offers no input picker.
  If there is no input, the app says so in plain words and does not start; if the input disappears or is blocked during a recording, the recording stops, the app says so with the IO module's specific reason (FR-026), and whatever was captured is offered for saving as usual.
  A recording stops by itself when it reaches the engine's size or duration limit (default 4 GiB or 30 minutes), says why in plain words and offers the save step as usual; the recording bar states the limit when the recording starts and shows no countdown.
  Where the app is sandboxed, it reaches the audio input only through the permission the system grants.
  Starting a recording opens no take and no analysis, and the recording bar and page show only the elapsed time (FR-003).

- **FR-011**: For a video file, or a file with several audio tracks, the app MUST show which audio track was used and why.
- **FR-012**: The app MUST show each take's state in plain words: copying the recording, waiting for the recording, recording not usable, queued, analysing (with the stage: decoding audio, tracking pitch, finding note starts, aligning to the score, building the report), analysis failed, analysis finished and awaiting a rating, analysed, low confidence, or not analysable.
- **FR-013**: When a file is rejected (undecodable, no audio track, over the size or duration limit, or changed while being copied), the app MUST show the engine's specific reason, keep the take incomplete, and let the player try again with the same or another file.
- **FR-014**: The app MUST only read the player's score, sidecar and recording files, and MUST NOT modify, rename, move or delete them.
  The one file the app writes is a recording the player saves (FR-040), written once at the place they chose; after that it is read only.

**Reports**

- **FR-015**: The app MUST start analysis when a take is complete, show only stage and progress while it runs, and stay usable meanwhile.
- **FR-016**: The take report MUST show per-note intonation and onset deviation, recorded jumps, and wrong, extra and missed notes on the notation, and an at-a-glance panel (FR-034).
  There is no separate per-note table or list.
  On the notation, each analysed note MUST carry a mark whose shape and colour give the direction (sharp or flat, early or late) and whose size gives the amount; selecting a note by mouse or keyboard MUST show its intonation and onset deviation on a scale each and its match status as a symbol (FR-038), with the exact deviation in cents and the onset as a fraction of a note (FR-036) as the scales' tooltips, and the same values MUST be available to screen readers.
  Where a note was played more than once, the marks MUST show the latest pass or attempt unless the player switches, and the selected note's details MUST list every playing.
  The notation MUST be navigable by keyboard from note to note, and each selected note's details MUST be announced to screen readers, so the exact values are reachable without the pointer and without a table.
- **FR-017**: Every report MUST show the name and version of the intonation reference, the sample counts behind each figure, and the score's review status, with a visible notice when the score was unreviewed.
- **FR-018**: For a low-confidence take, the app MUST show no per-note deviations, only the status, reason and inferred concert pitch (FR-035).
- **FR-019**: The overall report for a score MUST show groups by pitch, string, position, section and subdivision, each with n and its onset figures as note fractions (FR-036), show which takes were left out and why, mark low-sample reports, and show findings only where the engine gives them.
- **FR-020**: The player MUST be able to re-run analysis on a stored take and see whether the result differs.
  The new report is shown next to the previous one, each naming its analysis version, intonation reference and version, and decoder version, with a statement of whether the tuning offset and the per-note deviations differ.
  If the stored copy of the file is missing or changed, the app MUST show the engine's reason and keep the earlier report.
- **FR-021**: Reports MUST be shown only for a complete, analysed take, never earlier.
- **FR-035**: Every take report that has a tuning offset, the low-confidence ones included, MUST state the concert pitch the engine inferred for the take prominently, as the first tile of the at-a-glance panel.
  It is given as A4 in whole Hz, for example "Your concert pitch: A4 ≈ 436 Hz", with no comparison to a standard pitch.
  It is visible on opening without scrolling or selecting (in the header when the panel is hidden), is the largest figure on the page apart from the notation, and does not rely on colour alone.
  Beside it, one plain sentence says that the notation's marks are measured against this pitch, so a take played uniformly low or high shows no flat or sharp marks.
  The Hz value is arithmetic on the engine's offset and changes nothing the engine reports.
  With ear training on, it is shown only after the rating (FR-023).
- **FR-034**: The take page MUST be one view: the notation with a side panel on its start side, holding an at-a-glance panel of three tiles and, below the tiles, the selected note's details.
  Selecting a note never replaces the tiles or moves the notation, and in a normal window the notation, the tiles and the details are visible together.
  The player can hide and show the panel (F9 or a header button), and the panel starts shown in a wide window and hidden in a narrow one, where it opens over the notation.
  While it is hidden, the header MUST show the concert pitch (FR-035) and a selected note's details MUST appear in one line under the notation, so nothing in FR-016 depends on the panel being open.
  Each tile carries one large figure or word and one short phrase, and the at-a-glance panel MUST NOT contain tables or lists of sections, passes, notes or categories.
  The tiles are the inferred concert pitch (FR-035), always first, then tempo (steady, rushing or dragging, and where it changed most) and accuracy (how much of the written music was played as written).
  Under the tiles the panel shows the report's status and reason where it is not a normal analysis, the player's rating where there is one, the unreviewed notice of FR-017 and the number of notes each tile rests on. The reference, the review status at report time and the line for left-out notes (Reports section) are in **About this analysis**.
  Versions, the comparison with an earlier report and the list of earlier reports sit behind **About this analysis**.
  Exact figures belong to the selected note on the notation and to the overall report.

- **FR-036**: A note's onset deviation MUST be shown relative to the written music, as a fraction of a whole note with its direction (for example "1/32 note late"), not as milliseconds.
  The wording never says "about": every figure is an approximation, so the qualifier adds nothing.
  The fraction comes from the engine's onset deviation measured in beats at the note's own local tempo, so a fast and a slow passage with the same error in milliseconds read differently, as they do in the score ([ADR 0027](../../docs/adr/0027-onset-beats-use-the-fitted-local-tempo.md)).
  A Preferences switch, off by default, adds the milliseconds to the value's tooltip and the screen-reader text (for example "1/16 note early, 20 ms", FR-039) and, in the Overview, as a byline under the fraction; the setting applies at once everywhere it is shown.
  The fraction is rounded to the nearest of 1/4, 1/8, 1/16 and 1/32 note; a deviation under 1/64 note reads "on the beat" with no direction, and one over 1/4 note reads "over 1/4 note early" or "late".
  These cut-offs are tuning, adjustable from the usability test (SC-008), and change nothing the engine reports.
  Where the engine gives no fraction for a note, the app shows no onset value for it.
  In the Overview, a group's mean reads like a note's figure (rounded the same way, with direction, "on the beat" under 1/64 note), and its spread is a size without direction (for example "±1/16 note", "±1/64 note" for anything under 1/64 note, "over ±1/4 note" above 1/4 note), from the engine's per-group statistics in beats.

- **FR-038**: In the selected note's details (the side panel and the one-line version under the notation, and nowhere else), the cents and the onset MUST each be shown on a simple scale with markings and a target marker in the middle, and the match status (correct, wrong pitch, missed) MUST carry a symbol, so the details can be read at a glance without reading the words.
  The direction words ("early", "late", "sharp", "flat", "on the beat") are not written in the visible details: the scale carries the direction.
  The plain words are the tooltip of the value, shown on hover and on keyboard focus, for example "1/16 note early" on the onset and "17 cents flat" on the cents.
  The text announced to screen readers stays words only, so nothing depends on the tooltip (FR-030).
  The Overview, the take states, the outcomes and the review status are not changed by this requirement.
  The scale carries the direction, so no direction symbols (▲ ▼ ◀ ▶, a neutral dot) are shown; the notation's triangle and chevron marks (Deviation marks) are unchanged.
  Each scale is a horizontal line with ticks and a target marker fixed in the middle: flat and early lie to its left, sharp and late to its right, and the note's value is a second marker placed on the line.
  The cents scale is linear; the onset scale is logarithmic: the target stands for 1/64 note or less ("on the beat"), and ticks follow on each side, each one doubling of the onset value and one equal step further out, so the target and the ticks are evenly spaced.
  Two Preferences settings, **Cents scale range** and **Onset scale range**, set the outermost value of each scale; the drawn length of each scale is the same in every option, so a narrower range spreads the ticks further apart.
  The cents scale offers three options, narrow, normal (the default) and wide; the onset scale offers two, narrow and normal (the default), and no wide option.
  The values (tuning, adjustable from the usability test, SC-008) are:

  | Option | Cents (linear, a tick every fifth of the range) | Onset (logarithmic, ticks at note fractions) |
  |---|---|---|
  | Narrow | ±25, tick every 5 cents | ±1/8: 1/32, 1/16, 1/8 |
  | Normal | ±50, tick every 10 cents | ±1/4: 1/32, 1/16, 1/8, 1/4 |
  | Wide | ±100, tick every 20 cents | none |

  A setting takes effect at once on every scale it governs, in the panel and in the one-line version, and changes nothing the engine reports, the rounding of FR-036 and FR-039 or the tiers of the notation's marks.
  The onset marker snaps to the tick of the value's rounded step (FR-036), so it always agrees with the tooltip, the tiers of the notation's chevron and the screen-reader text; "on the beat" sits on the target, and a value beyond the outermost value of the option in use sits at the end-stop.
  The cents scale stays linear and its marker sits at the whole-cent value (FR-039).
  The scales carry no labels, and no figure or other text is written beside them: the marker's place on the scale gives the amount at a glance, and the exact amount is the tooltip of the value (with the direction words, as above) and part of the screen-reader text, with the precision of FR-039 and FR-036.
  A value beyond an end of its scale sits at that end, with an end-stop mark, and its tooltip still gives the true amount.
  The one-line version under the notation shows both scales in small form and the status symbol, likewise without figures; the line wraps onto a second row where the window is too narrow, so no scale is dropped.
  Where a note was played more than once, each playing has its own pair of scales.
  The details show only the playings of the selected note, one block each, below the tiles: a note played once shows one block, a note played several times shows one per playing, and with no note selected the area says "Select a note to see how it was played".
  Selecting a note changes the details area only; the tiles and the notation stay where they are.
  A value the engine did not give keeps its row and shows a dash.
  When the window or the panel is made narrower, the details break before a scale is squeezed: whatever shares a line with a scale (its label, the status word) moves to the next line first, and a scale keeps its full drawn length and is never shortened or clipped; in the open panel a scale fills the width of its row.
  Where the line breaks depends only on the width, so it is the same for every note.
  The cents keep their sign in the tooltip and the screen-reader text.
  A value the engine did not give shows a dash and no scale.
  The match status keeps its word after its symbol: ✓ Correct, ○ Wrong pitch (the notation's circled notehead) and ◌ Missed (its dashed ring), so the three differ in shape and not only in hue.
  Unlike the direction words, the status word stays visible, because the two rings are close in shape at small sizes.
  The screen-reader text and the Overview write the fraction and the milliseconds in words and figures.
  The details are announced as words only, for example "Deviation (cents): 17 cents flat. Onset: 1/16 note early. Status: Wrong pitch", never as the names of scales or symbols; a value the engine did not give reads "–".
  The scales and symbols are drawn by the app, so they need no music or symbol font ([ADR 0030](../../docs/adr/0030-note-details-are-drawn-widgets-not-text-or-stock-widgets.md)).
  The details area, the break before a scale and the logarithmic onset scale with its range presets are recorded in [ADR 0031](../../docs/adr/0031-note-details-show-the-selected-notes-playings.md) and [ADR 0032](../../docs/adr/0032-onset-scale-is-logarithmic-and-ranges-keep-the-drawn-length.md).

- **FR-039**: Every number the app computes for display MUST be rounded to the finest step a cellist can use and the analysis can support, and no finer.
  Cents are shown in whole cents, whatever the source (a note, a group's mean or spread), since a player cannot hear a tenth of a cent and the pitch tracker is not that exact.
  Milliseconds are shown to the nearest 10 ms, since onset detection works in frames of about that length.
  Tempo is in whole quarter notes per minute, tempo drift and other shares are in whole percent, and the concert pitch is in whole Hz (FR-035).
  Counts and sample sizes (n) are whole numbers already.
  The shown value is the rounded value: a figure that rounds to zero is shown as "0" without a sign and with its marker at the target of the scale (FR-038), and the same rounded text is used on screen, in tooltips and in the screen-reader text.
  The steps are tuning, adjustable from the usability test (SC-008), and they change neither what the engine reports nor the tier cut-offs of the marks, which use the unrounded values.
  The engine's findings keep the engine's own wording and figures (Assumptions).

**Full-screen reading**

- **FR-037**: The app MUST offer a full-screen mode for the Score view's notation, for reading the score from the screen while playing.
  The notation is shown one page at a time, whatever the screen width: the systems wrap to the full screen width and each page holds the systems that fit the screen height, so nothing is scrolled.
  The pages show the written notation of FR-004 at its usual size, with no deviation marks, and turn only when the player asks (FR-003).
  A page is made of whole systems, never split: it takes as many consecutive systems as fit the screen height, and a system taller than the screen stands alone and is clipped.
  The page shown follows the player's place by measure: after the window, the screen or the text size changes, the page holding the first measure of the page last shown is shown, so a resize never jumps to the first page or turns one ([ADR 0029](../../docs/adr/0029-full-screen-score-is-a-paged-second-canvas-on-its-own-page.md)).
  A score with no systems shows an empty page and no page count.
  The player turns pages with → / Page Down / Space (next), ← / Page Up (previous) and Home / End (first, last), or by a click or tap on the right part of the screen (next) or on the left 30 % (previous); keys with Ctrl, Alt or Super are left to the window's own shortcuts.
  The first page has no previous page and the last has no next page: turning there does nothing and never wraps around.
  The player enters the mode with the **Full Screen** button in the header or with F11, only from the Score view of a loaded score (not over a Take page, and not while a score is being imported), and leaves it with Escape or F11, or when the window manager ends full screen, back to the window as it was.
  The button shows only while the Score view is shown.
  Entering opens the page that holds the first system visible in the window, and leaving returns the Score view to the first system of the page last shown, so the player keeps their place both ways.
  The mode offers no other function of the app: no header, view switcher, score or take actions, and no Takes, Overview or Take page; Open Score, Add Takes, Preferences, Keyboard Shortcuts, About, the main menu and the view shortcuts do nothing while it is on.
  Entering and each page turn announce "Page n of m" to screen readers.
  Closing the window and quitting still work, with the Quit? dialog where FR-027 asks for it, so the mode never traps the player.
  While the mode is on, the screen is kept from blanking or locking from idleness, since the player reads while playing; it is released on leaving.
  A thin, quiet status line at the bottom edge MUST show the score's title, its review status (`unreviewed`, `checked` or `corrected`, as FR-005 requires) and "Page n of m", and nothing else.

**Ear training**

- **FR-022**: The player MUST be able to switch ear training on and off in the app's settings; it is off by default.
- **FR-023**: While ear training is on, the app MUST ask for a rating and MUST NOT show any figure, finding, mark or outcome from a take's report until the rating is given, nor reveal an unrated take's figures through the overall report.
- **FR-024**: A rating MUST be shown together with its report and MUST be unchangeable once the report has been returned.

**Privacy and platform**

- **FR-025**: The app MUST run as one process that embeds the engine, on the player's machine.
- **FR-026**: The app MUST run on the GNOME desktop on Linux, and show the engine's specific error message in plain words whenever an operation fails.
- **FR-027**: The app MUST hold scores, takes, analyses, reports and ratings only for the life of the session, as the engine does, and MUST warn the player before quitting whenever any take, rating or report would be lost, saying what will be lost (for example "3 takes, 2 ratings and 4 reports will be lost. 1 analysis is still running and will stop.").
  A recording that is running, or finished but not yet saved, counts as lost work too, and the warning says that the recording will be lost.
  The warning offers Cancel (the default) and a destructive Quit.

**Desktop integration**

- **FR-028**: The app's look and behaviour MUST follow the GNOME Human Interface Guidelines: standard window structure and navigation, system file choosers, the system's light or dark style and accent, and standard dialogs for warnings and confirmations.
- **FR-029**: The app MUST adapt its layout to window widths from a narrow phone-like width to a full-screen desktop, without hiding any function and without horizontal scrolling of anything but the score.
- **FR-030**: Every function MUST be reachable and usable by keyboard alone, with the usual GNOME shortcuts, and MUST expose its controls and states to screen readers.
  Reports MUST NOT rely on colour alone to tell sharp from flat or early from late.
- **FR-031**: The app MUST work when sandboxed, reading only the files the player has chosen through the system's file chooser.
- **FR-032**: The app MUST ship in English, and all user-facing text, including plain-word states and engine reasons, MUST go through the system's standard translation mechanism, so that a language can be added without changing code.

### Deviation marks

- Every analysed note carries up to two marks.
  Intonation sits above the note: a triangle pointing up for sharp and down for flat.
  Onset sits below the note: a chevron pointing left for early and right for late.
  Sharp and flat, and early and late, also differ by colour hue, but direction is never carried by colour alone.
- Size shows the amount in four tiers.
  The first tier stays within the engine's finding threshold.
  The intonation tiers are set in cents.
  The onset tiers follow the note fractions of FR-036, so a mark and its details text always agree: tier 1 is "on the beat" or 1/32 note, tier 2 is 1/16, tier 3 is 1/8, tier 4 is 1/4 note or over.
  The tier cut-offs are tuning, adjustable from the usability test (SC-008).
- A note played with the wrong pitch has its notehead circled and no intonation mark.
  A missed note has a dashed ring around its notehead.
  An extra note is marked with a small `+` after the nearest preceding matched note.
  A jump is a labelled arrow at the measure it starts from, naming the target ("Restart to m. 9", "Skip to m. 9").
- Notes left out of the analysis (double stops, grace notes, ornaments, harmonics) carry no mark; **About this analysis** counts them in one line.
- Mark colours follow the system's light, dark and high-contrast styles, with a contrast of at least 3:1 against the notation's background.
- A low-confidence or not-analysable take shows no marks, and the take page shows a banner with the reason (FR-018).
- When any note was played more than once, the take page shows a switcher between passes and attempts (default: latest).
- Selecting a note shows its pitch, measure, beat, string and position, then each playing's cents, onset and status, as a scale or status symbol (FR-038) with the exact values in tooltips (the note fraction of FR-036, and milliseconds only when that preference is on) at the precision of FR-039.
  The same values are announced to screen readers in words when the note is selected.

### Reports

- Every take report shows at its top the inferred concert pitch (FR-035).
- Every report (take and overall) shows the intonation reference as "Reference: {name} (version {version})" and the score's review status at report time (on the take page, in **About this analysis**), the unreviewed notice where it applies, and the n beside each figure.
- The take **at-a-glance panel** reads like a short verdict in three tiles: "A4 ≈ 436 Hz" with "Your concert pitch. The marks are measured against it."; "Steady" with "Rushing a little in the second section."; "46 of 52" with "notes played as written; a few missed near the end." Each tile shows the number of notes it rests on in secondary text.
  The wording rests on the engine's tuning offset (turned into Hz for the headline), tempo drift and note counts.
  Words such as "steady" apply below a presentation threshold that does not change what the engine reports and is adjustable from the usability test (SC-013).
  Where a take has fewer notes than a tile needs, that tile says so instead of guessing.
  Left-out notes get one line in **About this analysis** ("3 notes left out: double stops, grace notes") that is absent when there are none.
  Jumps appear on the notation (Deviation marks), not in the panel.
- The tiles follow these rules, whose thresholds are tuning adjustable from the usability test (SC-013):
  - **Concert pitch**: A4 is 440 Hz · 2^(tuning offset in cents / 1200), rounded to the nearest whole Hz, so a take 14 cents low reads "A4 ≈ 436 Hz" and one 20 cents high "A4 ≈ 445 Hz"; neither the cents nor "440" appear in the text. The tile is present for analysed and low-confidence takes with a tuning offset, and absent for takes without one.
  - **Tempo**: "Steady" ("No section sped up or slowed down much.") while no section pass drifts by 3 % or more; otherwise "Rushing" ("Speeding up in the second section.") when the pass with the largest drift sped up, or "Dragging" ("Slowing down in …") when it slowed down, naming that section ("through the piece" for a single-section piece). With fewer than 8 matched notes the tile reads "Not enough notes" ("Too few notes to judge the tempo.").
  - **Accuracy**: "{correct} of {written}", where written is the correct, wrong-pitch and missed notes, with the phrase "notes played as written" followed by each non-zero count of missed, wrong-pitch and extra notes, largest first. With fewer than 8 written notes the tile reads "Not enough notes".
  - **Left-out line** (behind **About this analysis**): "{total} notes left out: {reasons}", naming the non-zero reasons among double stops, grace notes, ornaments, harmonics and rhythm not fitted, and absent when none were left out.
  - A tile never shows a table or list, and with ear training on and no rating the panel and the header show nothing from the report (FR-023).
- **Analyse Again** shows one sentence under the tiles, and again behind **About this analysis**, either "Same result as before" or "Result changed: concert pitch {a} → {b} Hz, {n} of {m} notes differ".
  The versions behind each report ("Analysis {analysis version} · Reference {name} {version} · Decoder {decoder}") sit behind **About this analysis**, away from the tiles.
  Earlier reports stay reachable from a "Previous reports" list.
- The **Overview** shows groups with mean, spread and n (onset mean and spread as note fractions per FR-036, with milliseconds as a byline when that preference is on; cents to the precision of FR-039), findings with their n, a "Low sample" banner where it applies, left-out takes by reason, and the count of notes left out of the string and position groups.

### Error and state wording

Each engine error gets a plain-word sentence with the file name and limits filled in.
These cover an invalid score or sidecar, an inconsistent score, an undecodable file, a video without audio, a file over the size or duration limit, a file that changed while being copied, and a read that stopped part-way.
A stored copy that is missing or changed reads "The saved copy of this recording is missing or has changed, so it cannot be analysed again. The earlier report is kept."
Any reason the app does not know is shown as the engine's own message.

### Keyboard

| Keys | Action |
|---|---|
| Ctrl+O | Open Score… (replaces the loaded score) |
| Ctrl+Shift+O | Add Takes… (loaded score) |
| Ctrl+R | Analyse Again (open take) |
| Ctrl+, | Preferences |
| Ctrl+? | Keyboard Shortcuts |
| Ctrl+W / Ctrl+Q | Close window / Quit (with the Quit? dialog when needed) |
| Ctrl+Shift+R | Record (Score view of a loaded score) |
| Ctrl+Shift+S | Stop recording and save (while recording) |
| Ctrl+Shift+D | Discard the recording, after the question (while recording or stopped) |
| F10 | Main menu |
| F9 | Show or hide the take page's side panel |
| Alt+1 … Alt+3 | Switch view on the score page |
| Score notation: ← → | Previous / next note |
| Score notation: ↑ ↓ | Previous / next system |
| Score notation: Home / End, Page Up / Page Down | First / last note, scroll by a screen |
| Score notation: Enter | Move focus to the note details |
| Score notation: Escape | Clear the selection |
| F11 | Enter or leave full-screen score (Score view of a loaded score) |
| Full-screen score: Escape | Leave full-screen score |
| Full-screen score: → / Page Down / Space, ← / Page Up, Home / End | Next page, previous page, first / last page |

Every control can be reached with Tab and Shift+Tab, and every dialog has a default and a cancel response.

### Key Entities

- **Score**: A piece as the engine holds it: notation, provenance, review status, consistency flag with issues, unfolded order, sections.
  The app shows one at a time, the loaded score, on the score page.
- **Take**: One recording of a score, added from an audio or video file.
  Has a state, a label, a duration, the audio track used, a possible rating, and the reason of the last failure.
- **Analysis**: The result of processing one take against one score, with progress, outcome and the versions that made it.
- **Report**: An immutable view of one analysis (take report) or of several (overall report), with the named reference, the score's status, groups, findings and counts.
- **Self-rating**: The player's own assessment of a take, given before seeing its report.
- **App settings**: Ear training on or off; milliseconds beside note fractions on or off; cents scale range narrow, normal or wide; onset scale range narrow or normal.

## Success Criteria

- **SC-001**: In 100% of test sessions, the app opens an audio input device only while a recording the player started is running, and no performance-derived figure, mark or sound is available for a take before its file is complete.
- **SC-002**: A player who has a MusicXML file and a recording can go from launching the app to reading a first take report in under 3 minutes, plus the time needed to analyse.
- **SC-003**: After a take of up to 5 minutes is added, its report is shown within the take's own length on a typical laptop (a recent consumer machine without a dedicated GPU), with a target of under 30 seconds.
- **SC-004**: While analysis runs, every interaction (scrolling a score, opening a take, switching scores) responds in under 100 ms.
- **SC-005**: 100% of reports shown state their intonation reference, their sample counts and the review status of their score, and 100% of reports on unreviewed scores show the notice.
- **SC-006**: With ear training on, in 100% of test cases no figure, finding or mark of an unrated take can be reached anywhere in the app before it is rated.
- **SC-008**: In usability testing, at least 9 of 10 players find a given note's deviation on the notation and say whether it was sharp or flat, early or late, without help.
- **SC-009**: In 100% of test cases where a score is inconsistent, adding takes and analysis are unavailable for it and the player is told why.
- **SC-010**: In 100% of test cases, a file that cannot be used is rejected with a specific reason in plain words, and produces no report.
- **SC-011**: The app passes a review against the GNOME Human Interface Guidelines with no open findings, and every function can be completed with the keyboard alone.
- **SC-012**: At the narrowest supported width (360 px) all functions remain usable, and the score and reports stay readable.
- **SC-013**: In usability testing, at least 9 of 10 players, after looking at an analysed take's page for 10 seconds, say correctly which concert pitch the take was played at and whether they rushed or dragged, and the notation and the whole panel of any analysed take fit one window together on a typical laptop screen without scrolling the panel.
- **SC-014**: In 100% of test cases, opening a score while the loaded one has takes, ratings or reports asks first and loses nothing on Cancel, and a failed or cancelled open leaves the loaded score as it was.
- **SC-015**: In 100% of analysed and low-confidence take reports, the inferred concert pitch and the note about what the marks are measured against are visible on opening without scrolling or selecting, or the concert pitch is in the header where the panel is hidden; and in usability testing at least 9 of 10 players, asked what pitch the app inferred and what the marks are relative to, answer both correctly.

## Assumptions

- A single player uses the app on their own machine, so there are no accounts or sign-in.
- The instrument is the cello, as in the engine.
- The player works on one piece at a time.
  Going back to an earlier score means opening its file again; nothing is kept between scores or sessions anyway.
  A replaced score's takes, ratings and reports are gone for good, and opening the same file again starts that score afresh.
- The at-a-glance panel applies to the take page only.
  The score's Overview keeps its groups and findings (FR-019) for the loaded score.
- The app builds on the engine and does not change what the engine analyses or reports.
  Where the app needs something the engine lacks, that is a separate engine change.
  FR-036 rests on one such change, delivered in [001-headless-backend](../001-headless-backend/spec.md) (FR-029): per-note and per-group onset figures in beats at the local tempo, next to the millisecond ones.
  Findings keep the engine's own wording, so a finding about timing may still be phrased in milliseconds until the engine changes it.
- Each take reaches the engine as one finished audio or video file, as the engine requires.
  The player may record with a tool of their choice or in the app, and recording in the app keeps the silence rule of constitution Principle I (FR-003).
- Nothing is kept after the app quits: the session is the unit of use, as for the engine.
  Durable storage, deletion and carrying a sidecar's review status across sessions belong to a later feature, together with the engine change they need.
  The player's own score and recording files are never touched, so the player can open them again next session.
- The player may read the score from the screen while playing.
  The notation does not move by itself, since automatic page turns would follow the player's position.
- The interface is English only; all text is prepared for translation.
- Listening back to a take, editing scores, converting PDFs, showing a live tuner and zooming the notation are out of scope.
  Zoom is a later feature; until then the system's text scale is the way to enlarge the notation.
- The app is delivered as a native executable built from source.
  Packaging and distribution are in [006-delivery](../006-delivery/spec.md); working sandboxed (FR-031) is checked there against the shipped manifest.
- The target is the GNOME desktop on Linux (x86_64 and aarch64), GNOME 47 or later.
  macOS and Windows are not targeted, although the engine itself runs on macOS.
- Design scale: one user, pieces of up to about 3,000 unfolded notes, takes of up to 30 minutes, a few dozen takes per score.

## Known gaps

- Ending the app with SIGTERM or SIGINT does not shut the engine down, so the stored copies of the player's recordings stay in a `/tmp/hindsight-*` directory.
  This falls short of FR-027 (nothing outlives the session) and needs a signal handler.
- With the Notes view gone, the announced note details are the only screen-reader route to exact deviations (FR-016), so the manual Orca check in `crates/hindsight-app/tests/manual/hig-review.md` carries more weight.
- The checks that need a person are not automated: Orca speech output, the portal file chooser inside the sandbox, a real full-screen run with its idle hold, the HIG review (SC-011) and the usability test (SC-008).
  The file-choosing actions are tested from the paths they hand over, not through the chooser itself.

## Constitution Check (Principle I)

The app captures audio only while the player records (FR-001) and gives no live feedback: it obtains nothing derived from a take before the file is complete (FR-002), and shows only static notation, with no meter or display while recording (FR-003).
Reports are reachable only for a complete, analysed take (FR-021), and with ear training on only after rating (FR-023).

## Related decisions

- [ADR 0020: GTK 4 with libadwaita, widgets built in code](../../docs/adr/0020-gtk4-libadwaita-gui.md)
- [ADR 0021: reports only, and polling for progress](../../docs/adr/0021-reports-only-and-polling.md)
- [ADR 0027: the take page is one view with a side panel](../../docs/adr/0027-take-page-is-one-view-with-a-side-panel.md), which supersedes [ADR 0022](../../docs/adr/0022-notes-table-is-the-screen-reader-view-of-the-notation.md)
- [ADR 0028: an engine lives exactly as long as its score](../../docs/adr/0028-an-engine-lives-exactly-as-long-as-its-score.md)
- [ADR 0029: the full-screen score is a paged second canvas on its own window page](../../docs/adr/0029-full-screen-score-is-a-paged-second-canvas-on-its-own-page.md)
- [ADR 0030: the note details are drawn by small widgets](../../docs/adr/0030-note-details-are-drawn-widgets-not-text-or-stock-widgets.md)
- [ADR 0031: the note details show only the selected note's playings, with no text beside the scales](../../docs/adr/0031-note-details-show-the-selected-notes-playings.md)
- [ADR 0032: the onset scale is logarithmic, and a range option changes only the outermost value](../../docs/adr/0032-onset-scale-is-logarithmic-and-ranges-keep-the-drawn-length.md)
- [ADR 0023: sandbox behaviour is verified with a test-only Flatpak](../../docs/adr/0023-sandbox-is-verified-with-a-test-only-flatpak.md), superseded by [ADR 0025](../../docs/adr/0025-one-flatpak-manifest-for-release-and-sandbox-check.md)
- [ADR 0024: UI tests run against a private headless compositor](../../docs/adr/0024-ui-tests-run-in-a-private-headless-compositor.md)
- [ADR 0013: a native, GTK-free notation renderer](../../docs/adr/0013-native-notation-renderer.md) and [ADR 0014](../../docs/adr/0014-text-in-renderer-reserved-frames.md)
- [ADR 0002: in-process library API, no IPC](../../docs/adr/0002-in-process-library-api-no-ipc.md)
- Engine contract: [engine API](../001-headless-backend/contracts/engine-api.md)

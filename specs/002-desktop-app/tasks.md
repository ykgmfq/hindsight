---

description: "Task list for the Desktop App (002-desktop-app)"
---

# Tasks: Desktop App

**Input**: Design documents from `/specs/002-desktop-app/`

**Prerequisites**: [plan.md](./plan.md), [spec.md](./spec.md), [research.md](./research.md) (R1–R21), [data-model.md](./data-model.md), [contracts/ui.md](./contracts/ui.md), [quickstart.md](./quickstart.md)

**Tests**: Included. The plan fixes a test strategy (R16, R17) and the constitution requires automated checks for the silence and gate guarantees.
Within each story, tests come first and must fail before the implementation.

**Organization**: Tasks are grouped by user story. The story phases follow the plan's order (US1, US2, US3, then US5 before US4, so the Overview is built gate-aware).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1–US5, from spec.md
- Constrained fields are cited as `data-model.md` `Entity.field`; the canonical rule lives there.
  The engine entities (Score, Take, Analysis, Report, SelfRating, Settings) are cited by their engine API 2.0.0 names, and the app never copies their constraints.

## Path conventions

- App crate: `crates/hindsight-app/` (new). Sources in `src/`, pure logic in `src/present/`, widgets in `src/ui/`.
- Tests: `crates/hindsight-app/tests/`. The `present` and `ui` suites are directories with a `main.rs` (one test target each), so tasks can add test files without sharing a file.
- Score fixtures: `crates/hindsight-core/tests/fixtures/scores/`. Media fixtures: `crates/hindsight-io/tests/fixtures/media/`. (The quickstart's `media/` path means the latter.)
- Build env: `export LIBRARY_PATH` to the Homebrew lib dir before `cargo` (see memory), and build GTK in the toolbox (R18). Use `uv` for any Python.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: The crate exists, builds in the workspace and in CI, and has its translation scaffolding.

- [X] T001 Create the crate `crates/hindsight-app/` with `Cargo.toml` (workspace edition, version, lints; a `[lib]` for `src/lib.rs` and a `[[bin]]` named `hindsight-app` for `src/main.rs`; path dependencies `hindsight-core`, `hindsight-io`, `hindsight-notation`; `gtk4` with feature `v4_16`, `libadwaita` with feature `v1_6`, and `glib`/`gio` from the same gtk-rs release; `gettext-rs`; a `[[test]] name = "ui" path = "tests/ui/main.rs" harness = false`), a `src/lib.rs` that declares `pub mod present;` and `pub mod session;`, and a `src/main.rs` that only prints a placeholder. The library target is what lets `tests/` reach `present` (the plan lists a binary only). Confirm `cargo build -p hindsight-app` passes.
- [X] T002 [P] Create `crates/hindsight-app/src/i18n.rs`: `init()` binds text domain `hindsight-app` (locale dir from `HINDSIGHT_LOCALEDIR`, else the system default), and `tr`, `ntr`, `ptr` wrappers over `gettext`, `ngettext`, `pgettext`. When env `HINDSIGHT_PSEUDO_LOCALE=1`, the wrappers return the text wrapped as `⟦…⟧` (R12, used by T062). Register it in `src/lib.rs`.
- [X] T003 [P] Create `po/POTFILES.in` (the app's `src/**/*.rs`), an empty `po/LINGUAS`, and `tools/update-pot.sh` (runs `xgettext --language=Rust` with keywords `tr`, `ntr:1,2`, `ptr:1c,2` into `po/hindsight-app.pot`; falls back to `xtr`) (R12, FR-032).
- [X] T004 [P] Extend `.github/actions/setup/action.yml` so the clippy and test jobs can build the app crate: add the GTK 4, libadwaita, gettext, strace and mutter development/runtime packages to the apt step, and keep `core-without-ffmpeg` in `.github/workflows/ci.yml` unchanged (R18). The runner's packages must provide GTK ≥ 4.16 and libadwaita ≥ 1.6; if the runner image does not, run those jobs in a container image that does, and record the choice in a comment.

**Checkpoint**: `cargo build --workspace` and `cargo fmt --all --check` pass locally.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Shared pure helpers, the engine session, the window skeleton and the test harnesses that every story needs.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

- [X] T005 [P] Create `crates/hindsight-app/tests/present/main.rs` (declares the test modules added by later tasks) and `tests/present/format.rs`: failing tests for the formatters in the plan (cents to ±0.1 with sign, ms to ±1, qpm, percent, “n = {n}”), including negative zero and rounding at the displayed precision (research R21).
- [X] T006 [P] Create `crates/hindsight-app/src/present/mod.rs` and `src/present/format.rs`: pure formatting functions that make T005 pass. All text through `i18n`.
- [X] T007 [P] Create `crates/hindsight-app/tests/present/errors.rs`: failing tests that every engine `ErrorKind` row of the Error sentences table in [contracts/ui.md](./contracts/ui.md#error-sentences-fr-013-fr-026) gives its sentence with `{file}`, `{limit}`, `{n}`, `{problem}` filled, that the three reason codes (`stored_copy_changed`, `source_failed`, `decode_error`) map as listed, and that an unknown kind or code returns the engine's message unchanged.
- [X] T008 Create `crates/hindsight-app/src/present/errors.rs` (depends on T006): `ErrorKind` + `detail` → translatable sentence, and the analysis reason-code sentences, per the contract tables. Make T007 pass.
- [X] T009 [P] Create `crates/hindsight-app/tests/deps_audit.rs` (R16 layers 1 and 2): fail if `cargo tree -p hindsight-app` lists a capture crate (`cpal`, `gstreamer*`, `pipewire*`, `alsa*`, `pulse*`, `v4l*`) or a networking crate (`reqwest`, `hyper`, `tokio`, `ureq`); fail if any file under `src/` mentions `GtkMediaStream`, `GtkVideo`, `CaptureSource`, the capture interface, or reads the `result` field of an `Analysis` (R4: figures come from reports only).
- [X] T010 Create `crates/hindsight-app/src/session.rs`: `Session` per [data-model.md](./data-model.md) `Session.engine` (`Engine::new` with `EngineConfig::default()`; `shutdown()` on quit), `Session.report_history`, `Session.attach_queue` and `Session.polling` as empty, typed fields, plus `ReportRecord` (`ReportRecord.report_id`, `.analysis_id`, `.versions`, `.result_digest`). No behaviour beyond construction and shutdown yet.
- [X] T011 Create `crates/hindsight-app/src/ui/window.rs` (and `src/ui/mod.rs`): `AdwApplicationWindow` with an `AdwNavigationSplitView` (sidebar “Scores”, content), an `AdwBreakpoint` that collapses it below 600 sp, minimum width 360 px (R10, SC-012), the empty state `AdwStatusPage` “Open a MusicXML score to begin” with an **Open Score…** button, and the main menu (Preferences, Keyboard Shortcuts, About) wired to named, not yet implemented, actions. Declare `ui` in `src/main.rs` only (the library stays GTK-free).
- [X] T012 Replace `crates/hindsight-app/src/main.rs`: `i18n::init()`, `adw::Application` with id `io.github.ykgmfq.Hindsight`, create the `Session`, present the window from T011, shut the engine down at exit. Make `cargo run -p hindsight-app` open an empty window.
- [X] T013 Create the UI test harness: `crates/hindsight-app/tests/ui/main.rs` (`harness = false`; starts `mutter --headless --wayland --virtual-monitor 1280x800` and tears it down, initialises GTK and libadwaita on the main thread, runs registered tests and exits non-zero on any failure; modules register with `pub fn tests() -> Vec<Test>`), and `tests/support/mod.rs` (fixture path helpers for the score and media directories named above, a main-context “run until condition” helper with timeout, an engine-backed `Session` helper with a temporary `EngineConfig.work_dir`). Add a smoke test that the empty window shows the empty state.

**Checkpoint**: `cargo test -p hindsight-app` passes (format, errors, deps audit), `cargo test -p hindsight-app --test ui` opens the empty window headlessly.

---

## Phase 3: User Story 1 - Open a score and trust it (Priority: P1) 🎯 MVP

**Goal**: Open a MusicXML score with the right provenance and review status, see it as static notation, and see inconsistencies, duplicates and errors in plain words.

**Independent Test**: Open a hand-authored score, an OMR score with a sidecar, and `bad_measure.musicxml`. Each shows its provenance and status, and no take can be added to the inconsistent score (quickstart scenarios 1–8).

### Tests for User Story 1 ⚠️ write first, they must fail

- [X] T014 [P] [US1] Create `crates/hindsight-app/tests/present/import.rs`: failing transition tests for `PendingImport` as in [data-model.md](./data-model.md#pendingimport): defaults (`PendingImport.provenance` hand-authored, `PendingImport.review_status` unreviewed), the origin dialog is required only when `PendingImport.has_sidecar` is false, `AmbiguousPart` leads to `NeedsPart` and then `Importing` with `PendingImport.part_id` set, and cancelling at any state adds nothing.
- [X] T015 [P] [US1] Create `crates/hindsight-app/tests/ui/import.rs` (register in `tests/ui/main.rs`): headless UI tests for US1 acceptance 1–8 with the fixtures `scale_g_major.musicxml`, `omr_piece.mxl`, `bad_measure.musicxml`, `repeats_endings.musicxml`, `scale_g_major_edited.musicxml`, `ambiguous_parts.musicxml`: Score Origin dialog defaults and cancel; sidecar skips the dialog; inconsistent banner lists measure, voice, expected and actual length and disables **Add Takes…** with its reason; playing order shown; duplicate toast naming the score; name-clash banner; review status changes in list, page and header while earlier report records keep theirs; invalid file and invalid sidecar give the contract sentences and add nothing; Choose Part dialog lists the engine's parts.
- [X] T016 [P] [US1] Create `crates/hindsight-app/tests/ui/canvas.rs` (register in `tests/ui/main.rs`): failing tests for the score canvas: it lays out at the fixed staff size times the system text scale and lays out again when width or text scale changes (R5, R20), paints only systems that intersect the viewport, repaints on `notify::dark`, `notify::high-contrast` and `notify::accent-color` (R11), moves the selection along `NoteEntry.order` with ← → ↑ ↓ Home End Page Up Page Down, clears it with Escape, and selects by click through `Layout::note_at`. There is no zoom control or shortcut.

### Implementation for User Story 1

- [X] T017 [P] [US1] Create `crates/hindsight-app/src/present/import.rs`: the pure `PendingImport` state machine and transitions from [data-model.md](./data-model.md#pendingimport) (`PendingImport.path`, `.has_sidecar`, `.provenance`, `.review_status`, `.part_id`). Make T014 pass.
- [X] T018 [US1] Extend `crates/hindsight-app/src/session.rs`: `import(PendingImport)` that runs `Engine::import_score` through `gio::spawn_blocking` and awaits it on the main context (R9), returns imported / duplicate / name clash / needs-part / failed with the engine error mapped through `present::errors`; plus thin cached reads of `Engine::scores`, `Engine::score`, `Engine::notation`, and `set_review_status` (depends on T010, T017).
- [X] T019 [P] [US1] Create `crates/hindsight-app/src/ui/score_list.rs`: the sidebar list of scores, each row showing title, provenance, review-status badge and an “inconsistent” badge (FR-005, guarantee 4); selecting a row selects the score in the window.
- [X] T020 [US1] Create `crates/hindsight-app/src/ui/dialogs.rs` with **Score Origin** (`AdwAlertDialog` with extra child: Origin “Written by hand” preselected / “Publisher MusicXML”; Review status “Unreviewed” preselected / “Checked” / “Corrected”; **Import** / **Cancel**, plus **Add OMR sidecar…** when the sidecar cannot be determined) and **Choose Part** (radio list of the parts named in the engine's `detail`), as in [contracts/ui.md](./contracts/ui.md#dialogs). Defaults come from `PendingImport.provenance` and `PendingImport.review_status`.
- [X] T021 [US1] Add the **Change Review Status** dialog to `crates/hindsight-app/src/ui/dialogs.rs` (Unreviewed / Checked / Corrected → `Session::set_review_status`) (depends on T020).
- [X] T022 [US1] Create `crates/hindsight-app/src/ui/score_canvas.rs`: a custom widget that holds `CanvasState` ([data-model.md](./data-model.md#notation-layout-from-hindsight-notation): `CanvasState.layout`, `.request`, `.render_cache`), calls `hindsight_notation::layout` with the width, `DEFAULT_STAFF_SPACE` times the system text scale and `reserve_mark_room` as set by its owner, paints `Item`s through `GtkSnapshot` and `gsk::Path` with ink from `Widget::color`, fits each `Text` item into its frame, caches one render node per system, culls to the viewport, lays out again on width or text-scale change, and redraws on the three style notifications. Horizontal scrolling only when a measure is wider than the window (FR-029). The canvas places nothing itself (R5, R19).
- [X] T023 [US1] Extend `crates/hindsight-app/src/ui/score_canvas.rs` with selection (`CanvasState.selected` as a `NoteEntry.order`), hit testing by `Layout::note_at`, the keyboard model from [contracts/ui.md](./contracts/ui.md#keyboard) (arrows, Home/End, Page Up/Down, Enter moves focus to the details, Escape clears), and a drawn selection highlight around `NoteEntry.head`. Emits a `note-selected` signal carrying the engine note id (depends on T022).
- [X] T024 [US1] Create `crates/hindsight-app/src/ui/score_page.rs`: the content page with the `AdwViewStack` (**Score** now; the Takes and Overview stack pages are added by later stories) and the Score tab: canvas without mark room, consistency banner listing the issues, provenance and review row (opens the Change Review Status dialog), playing order next to the written structure (FR-008), name-clash banner, header title and badge, and **Add Takes…** disabled with its reason for an inconsistent score (FR-007, SC-009) (depends on T019, T021, T023).
- [X] T025 [US1] Wire the import flow in `crates/hindsight-app/src/ui/window.rs`: the `Ctrl+O` action and **Open Score…** buttons open a `GtkFileDialog` filtered to `.musicxml`, `.xml`, `.mxl`, detect `<stem>.omr.json` beside the file, run Score Origin when there is none, Choose Part on `AmbiguousPart`, show the duplicate toast and select the existing score, show errors as `AdwAlertDialog` sentences from `present::errors`, and never write to the user's files (FR-014) (depends on T018, T020, T024).

**Checkpoint**: US1 works alone: open, inspect and re-status scores; quickstart scenarios 1–8 pass.

---

## Phase 4: User Story 2 - Add a take from a file (Priority: P1)

**Goal**: Choose one or more audio or video files, store each as a take through the engine, and show each take's state in plain words, including rejections and retry.

**Independent Test**: Add an audio file and a video file to a fixture score: each becomes a take, is analysed, and shows which audio track was used (quickstart scenarios 9–12).

### Tests for User Story 2 ⚠️ write first, they must fail

- [X] T026 [P] [US2] Create `crates/hindsight-app/tests/present/take_status.rs`: failing tests for `present::take_status` on every row of the table in [contracts/ui.md](./contracts/ui.md#take-states-in-plain-words-fr-012), including first-match precedence (`media_in_progress` before `last_media_error`), the stage words and the progress fraction. Rows for analysed, low confidence, not analysable and failed-with-earlier-report are asserted here too; the awaiting-rating row is asserted in T049.
- [X] T027 [P] [US2] Create `crates/hindsight-app/tests/ui/takes.rs` (register in `tests/ui/main.rs`): headless UI tests for US2 acceptance 1–10 with `scale_g_major.m4a`, `video_audio.mp4`, `two_audio_tracks.mkv`, `corrupt.m4a`, `video_only.mp4`, and a generated 0.5 s silent WAV: two files chosen together become two takes labelled by file name and the second shows **Queued**; the video take says only its audio is used; the track used and why is shown; a rejected file shows **Recording not usable**, the specific sentence and **Choose Another File…**, which retries on the same take; an inconsistent score adds nothing; a not-yet-complete take shows only its state; the user's file has an unchanged sha256 and mtime (FR-014).

### Implementation for User Story 2

- [X] T028 [US2] Create `crates/hindsight-app/src/present/take_status.rs`: `TakeStatus` and `take_status(take, latest_analysis, settings)` exactly per [data-model.md](./data-model.md#takestatus) and the contract table, with the plain words and stage words through `i18n`. It reads only `Take` fields and `Analysis` state, progress, `outcome` and `outcome_reason` (never `Analysis.result`). Make T026 pass.
- [X] T029 [US2] Extend `crates/hindsight-app/src/session.rs` with the attach queue: `add_takes(score, paths)` creates each take at once with `create_take(score, Some(file_name))`, pushes a `PendingMedia` onto `Session.attach_queue` (`PendingMedia.take_id`, `PendingMedia.path`), and one sequential task per queue runs `Engine::attach_source` with `Arc::new(hindsight_io::FileSource::new(path))` through `gio::spawn_blocking`, then `start_analysis` when the take is complete (R9). `retry_media(take, path)` re-attaches to the same take after a rejection. Refuse without calling the engine when the score is inconsistent (US2 acceptance 9) (depends on T018).
- [X] T030 [US2] Extend `crates/hindsight-app/src/session.rs` with polling: start a `glib::timeout_add_local` every 200 ms stored in `Session.polling` only while some analysis is `queued` or `running`, refresh takes and analyses from the engine, notify the UI, and stop when none remain (R9, FR-015, data-model rule that the app re-reads the engine on refresh).
- [X] T031 [US2] Add the **Takes** page to `crates/hindsight-app/src/ui/score_page.rs`: take list rows with label, state in plain words from `present::take_status`, a spinner while copying, a progress bar with stage and fraction only while analysing, the media error sentence plus **Choose Another File…**, and the audio track used with its reason and a “only the audio was used” note for video (FR-011, FR-012, FR-013). Rows show no performance figure.
- [X] T032 [US2] Add the **Add Takes…** action (`Ctrl+Shift+O`) in `crates/hindsight-app/src/ui/window.rs`: a `GtkFileDialog` filtered to audio and video with multiple selection, passing the paths to `Session::add_takes`; disabled with a reason for an inconsistent score or when no score is selected (depends on T029, T031).

**Checkpoint**: US2 works alone: takes are added, queued, rejected with plain reasons and retried; quickstart scenarios 9–12 pass.

---

## Phase 5: User Story 3 - Read the report on a take (Priority: P1)

**Goal**: Show a take's report: tuning offset, per-note deviation marks on the notation with exact values on selection, tempo drift, jumps, wrong, extra and missed notes, left-out counts, the reference and the review status, plus Analyse Again with a comparison.

**Independent Test**: Add a take of a fixture score, wait for analysis, and read a report with tuning offset, marks on the notation, the reference name and the unreviewed notice (quickstart scenarios 13–18a).

### Tests for User Story 3 ⚠️ write first, they must fail

- [X] T033 [P] [US3] Create `crates/hindsight-app/tests/marks.rs` and `tests/support/reports.rs` (hand-built `TakeReport` values, not produced by the code under test): failing tests for `present::marks` against the table and the tier cut-offs in [contracts/ui.md](./contracts/ui.md#deviation-marks): sharp/flat triangles above, early/late chevrons below, `wrong_pitch` ring with no intonation mark, missed dashed ring, extra mark placed after `after_note_id` (`None` before the first note), jump arrows with the translated labels “Restart to m. {to}” and “Skip to m. {to}” using the notation to turn measure numbers into measure indices, the four tiers at their boundaries (4.9/5.0/14.9/15.0/29.9/30.0 cents, 19.9/20/49.9/50/99.9/100 ms), excluded notes unmarked, an empty `notes` list (low confidence) giving no marks, and `OccurrenceChoice` `Latest`, `Pass(n)`, `Attempt(n)` choosing which occurrence is marked.
- [X] T034 [P] [US3] Create `crates/hindsight-app/tests/present/compare.rs`: failing tests for `present::compare` ([data-model.md](./data-model.md#reportcomparison), R21): equal `ReportRecord.result_digest` gives `Same`; otherwise `Changed` with both tuning offsets and counts of notes matched on `(note_id, pass, attempt)` whose cents or ms differ at the displayed precision (±0.1 cent, ±1 ms), over `notes_compared` matched notes.
- [X] T035 [P] [US3] Create `crates/hindsight-app/tests/present/palette.rs`: failing tests that each `Role` colour in each style (light, dark, high contrast) has contrast ≥ 3:1 against that style's canvas colour (R11), and that the roles used for sharp/flat and early/late are four distinct colours per style.
- [X] T036 [P] [US3] Create `crates/hindsight-app/tests/ui/report.rs` (register in `tests/ui/main.rs`): headless UI tests for US3 acceptance 1–9 and scenarios 13–18a: while analysing only stage and fraction show and the UI stays responsive; the Summary shows tuning offset, reference “Reference: {name} (version {version})”, review status, the unreviewed `AdwBanner`, tempo by section, counts of correct/wrong/extra/missed and left-out counts with reasons; selecting a note shows its cents and ms in the details panel and announces the same text; the Notes table lists the same values and its selection follows the canvas; the occurrence switcher appears only when a note has more than one occurrence and the details list every occurrence; low confidence and not analysable show no marks and the banner; **Analyse Again** (`Ctrl+R`) shows both reports with their version line and “Same result as before”, and with a stored copy altered under `EngineConfig.work_dir` shows the stored-copy sentence and keeps the earlier report in view.

### Implementation for User Story 3

- [X] T037 [P] [US3] Create `crates/hindsight-app/src/present/marks.rs`: `OccurrenceChoice` (default `Latest`, [data-model.md](./data-model.md#occurrencechoice)) and `marks(report, notation, occurrence) -> Vec<hindsight_notation::Mark>` with the table, tier constants named in one place, and no input other than its arguments. Make T033 pass.
- [X] T038 [P] [US3] Create `crates/hindsight-app/src/present/compare.rs`: `ReportComparison` and `compare(previous, previous_report, latest, latest_report)` per [data-model.md](./data-model.md#reportcomparison). Make T034 pass.
- [X] T039 [P] [US3] Create `crates/hindsight-app/src/present/palette.rs`: GTK-free `Role` → RGBA per style (light, dark, high contrast), derived from the GNOME palette, with the canvas background colour per style. Make T035 pass.
- [X] T040 [US3] Extend `crates/hindsight-app/src/session.rs`: on a finished analysis fetch the take's report with `Engine::take_report` only (R4) and append a `ReportRecord` to `Session.report_history`; `report_by_id` through `Engine::report` for earlier reports; `analyse_again(take)` through `start_analysis`; keep the earlier report in view when the new analysis fails with `stored_copy_changed` (R21).
- [X] T041 [US3] Extend `crates/hindsight-app/src/ui/score_canvas.rs` with the mark layer: `draw_marks` over a finished layout into `CanvasState.marks`, recomputed on report or occurrence change, painted with `Role` → colour from `present::palette` and the system accent where the palette says so; static, with no time-driven state (FR-003) (depends on T023, T037, T039).
- [X] T042 [US3] Create `crates/hindsight-app/src/ui/take_page.rs`: the pushed take page with header (take label, **Analyse Again**, `Ctrl+R`), the `AdwViewStack` **Notation** (canvas with `reserve_mark_room = true`, occurrence switcher “Pass n / Attempt n”, banner with the reason for low confidence and not analysable), a note details panel of labelled rows (pitch, measure, beat, string and position, then every occurrence's cents ±0.1, ms ±1 and status) announced through `Accessible::announce`, and the report header (reference name and version, review status at report time, the unreviewed `AdwBanner`) (depends on T040, T041).
- [X] T043 [US3] Add the **Summary** view to `crates/hindsight-app/src/ui/take_page.rs`: tuning offset “{±x} cents”, tempo by section pass with drift %, counts of correct, wrong-pitch, extra and missed notes, left-out counts with reasons, recorded jumps, n beside each figure, the rating when present, and the low-confidence status, reason and tuning offset with a note that the take is left out of the overall figures (FR-016, FR-017, FR-018).
- [X] T044 [P] [US3] Create `crates/hindsight-app/src/ui/notes_table.rs`: a `GtkColumnView` of every analysed note with the same values as the details panel, its selection kept in step with the canvas (R8); the screen-reader equivalent of the canvas.
- [X] T045 [US3] Add the **Notes** view and the Analyse Again presentation to `crates/hindsight-app/src/ui/take_page.rs`: embed T044; after a re-run show the new report next to the previous one, each with “Analysis {analysis_version} · Reference {name} {version} · Decoder {decoder}”, the line “Same result as before” or “Result changed: tuning offset {a} → {b} cents, {n} of {m} notes differ”, a “Previous reports” list reachable through `Session::report_by_id`, and on `stored_copy_changed` the engine-reason sentence with the earlier report kept (FR-020, R21) (depends on T038, T042, T043, T044).
- [X] T046 [US3] Open the take page from a take row: in `crates/hindsight-app/src/ui/score_page.rs` activate a row to push `take_page` onto the `AdwNavigationView` and refresh it on every polling tick; a take that is not complete shows only its state and no figure, and reports are requested only for a complete, analysed take (FR-021) (depends on T031, T045).

**Checkpoint**: US1–US3 work: a take shows its report with marks on the notation; quickstart scenarios 13–18a pass.

---

## Phase 6: User Story 5 - Rate yourself before the report (Priority: P2)

**Goal**: With ear training on, ask for a rating first and show no figure, finding, mark or outcome of an unrated take anywhere.

**Independent Test**: Switch ear training on, add a take, and verify that no figure from it is reachable until a rating is given (quickstart scenarios 20–21).

### Tests for User Story 5 ⚠️ write first, they must fail

- [X] T047 [P] [US5] Create `crates/hindsight-app/tests/gate.rs`: failing matrix tests for `present::gate` ([data-model.md](./data-model.md#reportvisibility-the-gate)): ear training off → `Shown` once analysed; on, analysis succeeded, no rating → `Hidden { prompt_rating: true }`; on and rated, or a report already returned → `Shown`; not yet succeeded → hidden without a prompt.
- [X] T048 [P] [US5] Create `crates/hindsight-app/tests/ui/gate.rs` (register in `tests/ui/main.rs`): headless UI tests for US5 acceptance 1–5 and SC-006 with ear training on: an unrated take shows only “Analysis finished — rate this take to see the report” in its row and page, with no figure, mark, finding, outcome, tooltip or announcement anywhere (walk every widget's text, tooltip and accessible label); the Overview lists the take as left out without revealing it; rating (poor, average, above average) returns the report with the rating beside it and the rating cannot be changed; toggling the setting affects takes whose report has not been returned and leaves returned reports unchanged.
- [X] T049 [US5] Add the awaiting-rating row assertions to `crates/hindsight-app/tests/present/take_status.rs` (ear training on, succeeded, no rating → `AwaitingRating`, and the outcome is not exposed) (depends on T026).

### Implementation for User Story 5

- [X] T050 [P] [US5] Create `crates/hindsight-app/src/present/gate.rs`: `Visibility` and `gate(settings, take, report_record)` per [data-model.md](./data-model.md#reportvisibility-the-gate). Make T047 and T049 pass.
- [X] T051 [US5] Create `crates/hindsight-app/src/ui/preferences.rs`: an `AdwPreferencesDialog` with the switch “Rate takes before seeing the report”, off by default, applied with `Engine::set_settings`; open it with `Ctrl+,` and from the main menu (FR-022, R13). No GSettings schema.
- [X] T052 [US5] Add the rating prompt to `crates/hindsight-app/src/ui/take_page.rs`: when the gate returns `Hidden { prompt_rating: true }` the prompt replaces the whole page content; choosing a rating calls `Engine::set_rating` and then `take_report`, and the report is shown with the rating beside it, unchangeable (FR-023, FR-024) (depends on T050).
- [X] T053 [US5] Make every view that can show a take's figures ask the gate first (`crates/hindsight-app/src/ui/score_page.rs` take rows, `src/ui/take_page.rs` Notation, Summary, Notes, tooltips and announcements, and `src/ui/notes_table.rs`): while hidden, make no report call for display and show neither figure, mark nor outcome; the take row shows the awaiting-rating words only (guarantee 3, R13). Make T048 pass (depends on T050, T052).

**Checkpoint**: US5 works: ear training hides everything until rating; quickstart scenarios 20–21 pass.

---

## Phase 7: User Story 4 - See patterns across takes (Priority: P2)

**Goal**: Show a score's combined report with grouped deviations, n, findings, and what was left out.

**Independent Test**: With three or more analysed takes on one score, open the Overview and see groups with n and at least one finding when the samples support it (quickstart scenario 19).

### Tests for User Story 4 ⚠️ write first, they must fail

- [X] T054 [P] [US4] Create `crates/hindsight-app/tests/ui/overview.rs` (register in `tests/ui/main.rs`): headless UI tests for US4 acceptance 1–6 with `etude_marked.musicxml` and three or more analysed takes: groups by pitch, string, position, section and subdivision each show mean, sd and n; a finding reads as a pattern with its n and appears only where the engine gives one; a single-take report shows the “Low sample” banner, n and no findings; left-out takes are counted by reason (low confidence, not analysable, not analysed, unrated); notes without string or fingering marks are counted as left out of the string and position groups; an unreviewed score shows the unreviewed notice; the reference line is present.

### Implementation for User Story 4

- [X] T055 [US4] Create `crates/hindsight-app/src/ui/overview.rs`: the aggregate report page from `Engine::aggregate_report` only: the report header (reference “Reference: {name} (version {version})”, review status, unreviewed `AdwBanner`), groups by pitch, string, position, section and subdivision with mean, sd and n, the findings text with its n, the “Low sample” banner when `low_sample` is set, left-out takes by reason and the count of notes left out of the string and position groups (FR-019, FR-017). It needs no gate of its own: the engine leaves unrated takes out and the page lists them under `excluded.unrated` (R13).
- [X] T056 [US4] Add the **Overview** page to the `AdwViewStack` in `crates/hindsight-app/src/ui/score_page.rs` with the switcher in the header when wide and an `AdwViewSwitcherBar` when narrow (R10), refreshed on every polling tick and after a rating (depends on T055).

**Checkpoint**: All five stories work; quickstart scenario 19 passes.

---

## Phase 8: Polish & Cross-Cutting Concerns

**Purpose**: Quit safety, adaptivity, keyboard and accessibility passes, translation, silence and network proof, sandbox, review and docs.

- [X] T057 [P] Create `crates/hindsight-app/tests/present/loss.rs`: failing tests for `present::loss_summary` ([data-model.md](./data-model.md#losssummary)) counts of takes, ratings, reports and running or queued analyses, and the sentence “3 takes, 2 ratings and 4 reports will be lost. 1 analysis is still running and will stop.” with plurals through `ntr`; the dialog is needed when `takes > 0`, and scores alone never warn (R14).
- [X] T058 Create `crates/hindsight-app/src/present/loss.rs` (make T057 pass), add the **Quit?** `AdwAlertDialog` (Cancel default, destructive Quit) to `crates/hindsight-app/src/ui/dialogs.rs`, and show it from `close-request` and `app.quit` (`Ctrl+W`, `Ctrl+Q`) in `src/ui/window.rs` (FR-027). Add a UI test case for it in `tests/ui/takes.rs`.
- [ ] T059 [P] Add the 360 px pass to `crates/hindsight-app/tests/ui/` as `adaptive.rs` (register in `main.rs`): at 360 px width the split view is collapsed, every action is reachable, nothing but the score canvas scrolls horizontally, and the view switcher bar replaces the header switcher (FR-029, SC-012). Fix any layout in `src/ui/*.rs` it exposes.
- [ ] T060 [P] Add `crates/hindsight-app/tests/ui/keyboard.rs` (register in `main.rs`): every function in the keyboard table of [contracts/ui.md](./contracts/ui.md#keyboard) works with keys alone, Tab and Shift+Tab reach every control, every dialog has a default and a cancel response, and controls and states expose accessible names and roles (FR-030, SC-011).
- [X] T061 Implement the shortcuts not yet wired in `crates/hindsight-app/src/ui/window.rs`: `Alt+1…Alt+3` switch the current view stack, `F10` opens the main menu, `Ctrl+?` opens a Keyboard Shortcuts window listing the table (depends on T060).
- [ ] T062 [P] Add `crates/hindsight-app/tests/ui/pseudo.rs` (register in `main.rs`): run the main screens, dialogs and take states with `HINDSIGHT_PSEUDO_LOCALE=1` and fail on any visible label, tooltip or accessible name without the `⟦…⟧` markers (R12, FR-032). Fix any string that bypasses `i18n` in `src/ui/*.rs` and `src/present/*.rs`, and regenerate `po/hindsight-app.pot` with `tools/update-pot.sh`.
- [X] T063 [P] Add a style-following test to `crates/hindsight-app/tests/ui/canvas.rs`: switching `AdwStyleManager` between light, dark and forced high contrast repaints the canvas and the mark colours at once (R11, FR-028).
- [X] T064 [P] Create `tools/check-silence-and-network.sh` (R16 layer 3): runs a scripted session (quickstart scenarios 1, 9 and 14, driven through the UI test harness's headless mutter) under `strace -f`, and fails on `socket(AF_INET|AF_INET6|AF_PACKET…)`, an `open` of `/dev/snd/*` or `/dev/video*`, or a `connect` to a PipeWire or PulseAudio socket (SC-001, SC-007).
- [ ] T065 [P] Create the test-only sandbox manifest `crates/hindsight-app/tests/sandbox/io.github.ykgmfq.Hindsight.Devel.json` (R15): `org.gnome.Sdk` with the `rust-stable` extension, permissions `--socket=wayland`, `--socket=fallback-x11`, `--share=ipc`, `--device=dri` only, no filesystem, network or audio; FFmpeg from the SDK or as its own LGPL demuxer-and-decoder module if the SDK lacks the headers or codecs (record which in a manifest comment). Run quickstart section 5 and note the result.
- [X] T066 [P] Create `crates/hindsight-app/tests/manual/hig-review.md`: the HIG checklist for SC-011 (window structure, navigation, dialogs, file choosers, adaptive layout, keyboard, accessibility, style) plus the Orca check of the Notes table and the SC-008 usability-test script (10 players: find a note's deviation and say sharp or flat, early or late; target ≥ 9 of 10; where the tier cut-offs in `present/marks.rs` get tuned).
- [X] T067 [P] Write ADR `docs/adr/0020-gtk4-libadwaita-gui.md` (R1, R2 rejected alternatives, R10) and ADR `docs/adr/0021-reports-only-and-polling.md` (R4 and R9), in the format of the existing ADRs.
- [X] T068 Correct the quickstart: in `specs/002-desktop-app/quickstart.md` change the fixture note to name `crates/hindsight-io/tests/fixtures/media/` for media and `crates/hindsight-core/tests/fixtures/scores/` for scores.
- [ ] T069 Run the full automated suite and fix what fails: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo test -p hindsight-app --test ui` (quickstart section 1).
- [ ] T070 Walk through quickstart sections 2–4 (scenarios 1–23, the silence and network script) and check after each file-adding scenario that the original file's sha256 and mtime are unchanged (FR-014); record deviations as follow-up tasks.
- [ ] T071 Run the `docs-curator` agent over the new crate's comments and rustdoc, `po/`, `tools/`, the new ADRs and this feature's spec documents, as the last step before closing the feature.

---

## Dependencies & Execution Order

### Phase dependencies

- **Setup (Phase 1)**: none. T002, T003, T004 can start after T001.
- **Foundational (Phase 2)**: needs Phase 1; blocks every story.
- **US1 (Phase 3)**: needs Phase 2. This is the MVP.
- **US2 (Phase 4)**: needs Phase 2 and the score page, window wiring and session import from US1 (T018, T024, T025).
- **US3 (Phase 5)**: needs US2 (takes and polling) and the canvas from US1.
- **US5 (Phase 6)**: needs the take page and rows from US3.
- **US4 (Phase 7)**: needs the score page (US1) and takes (US2); built after US5 so it is gate-aware.
- **Polish (Phase 8)**: needs all stories; T057–T058 can start once Phase 4 exists.

### Story dependencies

- **US1**: independent after Foundational.
- **US2**: integrates with the US1 score page; testable with a score imported through the engine directly.
- **US3**: integrates with US2 takes; pure parts (`marks`, `compare`, `palette`) are independent of everything.
- **US5**: layers onto US3 views, and its pure part (`gate`) is independent.
- **US4**: independent of US3 and US5 apart from sharing the score page.

### Within each story

- Tests first, and they fail before the implementation.
- Pure `present` modules before the `session` and `ui` code that uses them.
- `session.rs`, `score_canvas.rs`, `score_page.rs`, `take_page.rs`, `dialogs.rs` and `window.rs` are each edited by several tasks: those tasks run in the order listed.

### Parallel opportunities

- Phase 1: T002, T003, T004 together.
- Phase 2: T005, T007, T009 together, then T006 with T008 after them.
- US1 tests T014, T015, T016 together; T017 and T019 together.
- US2 tests T026 and T027 together.
- US3 tests T033–T036 together, and the pure modules T037, T038, T039 together, with T044 in parallel with T040–T043.
- US5: T047 and T048 together.
- Polish: T057, T059, T060, T062–T067 touch separate files.

### Parallel example: User Story 3 pure layer

```text
Task: "tests/marks.rs  present::marks table, tiers, occurrences"            (T033)
Task: "tests/present/compare.rs  ReportComparison"                          (T034)
Task: "tests/present/palette.rs  contrast >= 3:1 per style"                 (T035)
Then together:
Task: "src/present/marks.rs"  Task: "src/present/compare.rs"  Task: "src/present/palette.rs"
```

---

## Implementation Strategy

### MVP first (User Story 1 only)

1. Phase 1 (Setup), then Phase 2 (Foundational).
2. Phase 3 (US1): open, trust and read a score.
3. **Stop and validate**: quickstart scenarios 1–8 and the US1 UI tests.

US1 alone does not yet deliver the product's purpose (a report).
The smallest useful release is US1 + US2 + US3, all P1.

### Incremental delivery

1. Setup and Foundational: an empty, translatable, tested window.
2. US1: scores on screen with provenance and status.
3. US2: takes from files, with plain-word states.
4. US3: the take report with marks. **P1 complete.**
5. US5: the ear-training gate.
6. US4: the Overview, gate-aware.
7. Polish: quit safety, 360 px, keyboard, pseudo-locale, silence and network proof, sandbox, HIG review, ADRs.

### Parallel team strategy

After Phase 2, one developer can take the pure `present` modules (T017, T028, T037–T039, T050) while others take widgets; the shared widget files above are the serialisation points.

---

## Notes

- [P] tasks touch different files and have no dependency on an unfinished task.
- Figures and marks come from report objects only; never read `Analysis.result` (R4). T009 guards this.
- Nothing is persisted (FR-027), and the app never opens a capture device or a network socket (FR-001, FR-025).
- Commit after each task or logical group, with no co-authored-by lines (project rule).
- Plan deviations made here, all small: a `[lib]` target so integration tests can reach `present`; `present/import.rs` and `present/palette.rs` as pure modules for the import state machine and the colour roles; `tests/present/` and `tests/ui/` as directories with a `main.rs` each, instead of single files.

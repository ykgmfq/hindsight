---

description: "Tasks for recording and saving a take in the desktop app"
---

# Tasks: Record and save a take

**Input**: [plan.md](plan.md), [spec.md](spec.md) (FR-040, User Stories 6 to 8), [research.md](research.md), [data-model.md](data-model.md), [contracts/recording-api.md](contracts/recording-api.md), [quickstart.md](quickstart.md)

**Tests**: included. The constitution asks for automated tests on capture and analysis behaviour, and the plan lists them.

**Organization**: by user story. User Stories 1 to 5 of the spec are delivered; this list adds Stories 6 to 8.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US6 record and save, US7 never lose a recording, US8 problems and limits
- Build and test only in the devcontainer or Flatpak, one package at a time (CLAUDE.md). "Run" below means `cargo test -p <package> ...` there.

## Path Conventions

Rust workspace: `crates/hindsight-io` (the only crate that may touch audio devices and FFmpeg), `crates/hindsight-app` (GTK 4 and libadwaita front end), specs in `specs/`, packaging in `packaging/flatpak/`, decisions in `docs/adr/`.

---

## Phase 1: Setup

- [ ] T001 Run the current tests of `hindsight-io` and `hindsight-app` in the devcontainer, including `capture_pipewire`, and note anything that already fails, so later failures are known to be new.

---

## Phase 2: Foundational (blocks every story)

**Purpose**: the specs that must change first (005 says so), and the shared recorder loop that records at a rate other than the engine's.

- [ ] T002 Amend [specs/005-io-module/spec.md](../005-io-module/spec.md) as plan.md lists: a client now records ("no client uses capture yet", FR-017 and the out-of-scope line), the one converter takes a target rate (seam rate for a capture source, 48 kHz for a recording), the `Recording` type with its silence rule, and that a failed capture's samples may leave only as a saved file while the source itself still never yields an analysable take.
- [ ] T003 [P] Amend [specs/006-delivery/spec.md](../006-delivery/spec.md): the permission set gains `filesystem=xdg-run/pipewire-0;` (research R6) and FR-007's wording changes with it, the bundle now also encodes Opus (royalty-free) so the line that it "decodes the audio only" changes, a new `encode` check step sits next to `decode`, and the seeded-failure list gains a broader filesystem entry.
- [ ] T004 Give the one converter a target sample rate in [crates/hindsight-io/src/convert.rs](../../crates/hindsight-io/src/convert.rs), defaulting to the seam rate for every existing caller. Run `seam_conversion` and `golden_split` unchanged: the seam output must not move.
- [ ] T005 Pass a target rate through the recorder loop (`Recorder`, `pull`, `pull_blocks`) in [crates/hindsight-io/src/capture/mod.rs](../../crates/hindsight-io/src/capture/mod.rs); `CaptureSource` keeps the seam rate. Run `capture_api`, `capture_standin`, `capture_unavailable` and `capture_pipewire` unchanged. Depends on T004.

**Checkpoint**: specs amended, existing capture tests unchanged, the loop can record at 48 kHz.

---

## Phase 3: User Story 6 - Record a take and save it (Priority: P1) 🎯 MVP

**Goal**: Record, Stop, save an `.opus` file, and have it analysed as a take.

**Independent Test**: with a stand-in input playing a known tone, Record then Stop and save; the file exists, becomes a take of the loaded score and is analysed (quickstart, automated steps 1, 3 and 4).

### Tests for User Story 6 (write first, see them fail)

- [ ] T006 [P] [US6] `crates/hindsight-io/tests/recording.rs`: with the stand-in backend of `tests/support`, `Recording` goes Idle, Recording, Stopped, Saving, Saved and writes a file that `FileSource` reads back with the recording's length within one Opus frame; start refuses a second time; `discard` drops it; and a source check fails if `src/recording.rs` has any `pub` item returning samples, levels, lengths or counts (contract, silence rule).
- [ ] T007 [P] [US6] `crates/hindsight-io/tests/opus_writer.rs`: the Opus encoder and Ogg Opus muxer are found; the file is mono 48 kHz Opus; the same samples give the same bytes (bit-exact flags); and a synthetic performance from the engine's generator (included by path as in `tests/perf.rs`), saved and analysed through the engine, matches the analysis of the same recording converted straight to 22 050 Hz within 3 cents of tuning and one analysis frame for every onset, with the first onset not moved (research R2).
- [ ] T008 [P] [US6] `crates/hindsight-app/tests/present/recording.rs` (and its `mod` line in `tests/present/main.rs`): elapsed time text `m:ss`, the bar's words and the state sentences, with the limit stated once.
- [ ] T009 [P] [US6] `crates/hindsight-app/tests/ui/recording.rs` (registered in `tests/ui/main.rs`): with a stand-in backend injected through the window's recording factory, Record shows the bar and disables the other functions, Stop hands the test the save path (the chooser cannot be driven headless, as `tests/ui/takes.rs` says), the file becomes a take and is analysed, a narrow window shows the recording page, and Record is unavailable without a consistent score.
- [ ] T010 [P] [US6] Update `crates/hindsight-app/tests/deps_audit.rs`: sources may name `Recording`, `RecordingState` and `StopReason`, and still may not name `CaptureSource`, `CaptureBackend`, `CaptureSession` or `capture::`.

### Implementation for User Story 6

- [ ] T011 [US6] `crates/hindsight-io/src/opus.rs`: the Opus/Ogg writer on FFmpeg's `libopus` encoder (48 kHz, mono, 96 kbps variable bitrate, bit-exact flags, for samples at 48 kHz, as defined under "The saved file" in [data-model.md](data-model.md)) and a public check that the encoder and muxer exist. Makes T007 pass.
- [ ] T012 [US6] `crates/hindsight-io/src/recording.rs` and its exports in `crates/hindsight-io/src/lib.rs`: the `Recording` type of [contracts/recording-api.md](contracts/recording-api.md) with `native`, `with_backend`, `start`, `stop`, `state`, `save_to` and `discard`, following the state table and rules of [data-model.md](data-model.md) (Recording: states and Rules). Uses the loop of T005 at 48 kHz and the writer of T011; the limit and the failure paths come in US8. Makes T006 pass. Depends on T005, T011.
- [ ] T013 [P] [US6] `crates/hindsight-app/src/present/recording.rs`, declared in `crates/hindsight-app/src/present/mod.rs`: the words of the bar and page, the elapsed-time text and the state sentences, all through `tr()` (FR-032). Makes T008 pass.
- [ ] T014 [US6] `crates/hindsight-app/src/session.rs`: hold the one recording and a factory that tests replace, remember the instant of the start and the score (data-model.md Recording session.started at, Recording session.score), run `save_to` on a worker thread (`gio::spawn_blocking`) and hand the saved path to `add_takes`. Depends on T012.
- [ ] T015 [US6] `crates/hindsight-app/src/ui/recording_bar.rs`, declared in `crates/hindsight-app/src/ui/mod.rs`: the bottom bar (the word "Recording", elapsed time updated once a second from the wall clock, the stated limit, **Stop**, **Discard**) and the recording page for narrow windows. No level, waveform or pitch widget. Depends on T013.
- [ ] T016 [US6] `crates/hindsight-app/src/ui/score_page.rs`: host the bar under the notation without moving it, and swap to the recording page at the same width condition as the view switcher bar. Depends on T015.
- [ ] T017 [US6] `crates/hindsight-app/src/ui/window.rs`: the header **Record** button on the Score view of a loaded, consistent score, the Record, Stop and Discard actions, and a disabled list like `disabled_in_fullscreen` that makes every other function insensitive while a recording runs (FR-040). Depends on T014, T016.
- [ ] T018 [US6] `crates/hindsight-app/src/ui/window.rs`: on Stop open `gtk::FileDialog::save_future` with a name made from the score's title and the time and an `.opus` filter, save to the chosen path, then call `add_takes_paths` so the Takes view shows the new take. Depends on T017.
- [ ] T019 [US6] Accelerators Ctrl+Shift+R, Ctrl+Shift+S and Ctrl+Shift+D (spec Keyboard table) in `crates/hindsight-app/src/ui/window.rs`, and their rows in the Keyboard Shortcuts window in `crates/hindsight-app/src/ui/dialogs.rs`. Depends on T017.
- [ ] T020 [US6] Accessible names and descriptions for the bar, page and buttons, and screen-reader announcements when recording starts and stops, not every second (FR-030), in `crates/hindsight-app/src/ui/recording_bar.rs` and `window.rs`. Depends on T015, T017.
- [ ] T021 [P] [US6] `packaging/flatpak/io.github.ykgmfq.Hindsight.json` and `packaging/flatpak/permissions.expected`: add `--filesystem=xdg-run/pipewire-0` and its line in the expected permissions, and in `meson.build` add an `encode` test next to `decode` (line 59) that writes and reads back a short Opus file with the runtime's FFmpeg.
- [ ] T022 [US6] Run T006 to T010 and the quickstart's automated steps 1, 3 and 4; update `po/hindsight-app.pot` for the new strings.

**Checkpoint**: the player can record, save and analyse a take. This is the MVP.

---

## Phase 4: User Story 7 - Never lose a recording by accident (Priority: P1)

**Goal**: nothing throws a recording away without asking, and saving never blocks or loses it.

**Independent Test**: Stop, cancel the chooser, Keep returns to it; quit while recording names the recording (quickstart, UI step).

### Tests for User Story 7

- [ ] T023 [P] [US7] `crates/hindsight-app/tests/ui/recording_safety.rs` (registered in `tests/ui/main.rs`): cancel then Keep, cancel then Discard, the Discard button's question, Quit? while recording and while stopped or saving with Cancel as the default, opening a score unavailable while a recording exists, and Discard and a second save unavailable while Saving.
- [ ] T024 [P] [US7] `crates/hindsight-app/tests/present/loss.rs`: a recording counts as lost work, in the sentence of FR-027 and in the counts, alone and together with takes.

### Implementation for User Story 7

- [ ] T025 [US7] `crates/hindsight-app/src/present/loss.rs`: `LossSummary` counts a running, stopped or saving recording and says it will be lost. Makes T024 pass.
- [ ] T026 [US7] `crates/hindsight-app/src/ui/dialogs.rs`: the "Discard this recording?" dialog with **Keep** (default) and a destructive **Discard**.
- [ ] T027 [US7] `crates/hindsight-app/src/ui/window.rs`: ask it on **Discard** and on a cancelled chooser, return to the chooser on Keep, include the recording in `loss()` and `request_quit` (Cancel leaves the recording as it was), and keep Open Score unavailable until the recording is saved or discarded. Depends on T025, T026.
- [ ] T028 [US7] `crates/hindsight-app/src/ui/recording_bar.rs` and `window.rs`: the Saving state shown on the bar or page, Discard and a second save unavailable meanwhile, and closing or quitting waits for the save to end while still showing the warning. Depends on T027.
- [ ] T029 [US7] Run T023 and T024.

**Checkpoint**: Stories 6 and 7 together are safe to hand to a player.

---

## Phase 5: User Story 8 - Recording copes with problems (Priority: P2)

**Goal**: missing inputs, a missing encoder, a lost input, the limit and a failing write each end in plain words, and keep what can be kept.

**Independent Test**: stand-in backends that fail at start, fail mid-recording and run past the limit; an encoder-unavailable switch; a read-only target directory.

### Tests for User Story 8

- [ ] T030 [P] [US8] `crates/hindsight-io/tests/recording_limits.rs`: the recording stops by itself within one block of the limit and the saved file holds no more than the limit; a device lost mid-recording leaves `Failed` with the captured samples, which `save_to` writes; `start` fails with a plain reason and opens no input when the backend has none or the Opus check fails (through a test hook); a failing write returns the state to what it was with the samples intact.
- [ ] T031 [P] [US8] Extend `crates/hindsight-io/tests/capture_pipewire.rs`: `Recording` over the private PipeWire server records a 440 Hz tone, saves it and the saved file's pitch is within 5 Hz; "PipeWire is not running" and "no audio input found" come from `Recording::native` before any input is opened.
- [ ] T032 [P] [US8] `crates/hindsight-app/tests/ui/recording_problems.rs` (registered in `tests/ui/main.rs`): each scenario of User Story 8 with stand-in backends: the dialog wording, the chooser offered after a lost input and after the limit, and the chooser reopened after a write failure.
- [ ] T033 [P] [US8] `crates/hindsight-app/tests/present/errors.rs`: sentences for the recording's failures, with the IO module's own message as the fallback (FR-026).

### Implementation for User Story 8

- [ ] T034 [US8] `crates/hindsight-io/src/capture/mod.rs`: count samples in the recorder loop and stop the session at the limit, and keep the samples captured before a device failure instead of dropping them. Existing `capture_*` tests stay unchanged. Makes the first half of T030 pass.
- [ ] T035 [US8] `crates/hindsight-io/src/recording.rs`: the `Stopped(LimitReached)` and `Failed(.., has_audio)` states, the Opus check at `start` (refuse before any input opens), `save_to` leaving the state unchanged on failure, and the test hook for a missing encoder. Depends on T034, T011.
- [ ] T036 [US8] `crates/hindsight-app/src/present/errors.rs`: the plain-word sentences for no server, no input, no Opus encoder, lost input, limit reached and write failure. Makes T033 pass.
- [ ] T037 [US8] `crates/hindsight-app/src/session.rs`: read the duration limit from the same `EngineConfig` the engine gets and pass it as `limit_seconds`, and notice a recording that stopped by itself from the once-a-second poll.
- [ ] T038 [US8] `crates/hindsight-app/src/ui/window.rs` and `recording_bar.rs`: the dialogs and flows of the scenarios: refusal at Record, lost input and limit leading to the save chooser, and a write failure showing its reason and then reopening the chooser. Depends on T035, T036, T037.
- [ ] T039 [US8] Run T030 to T033 and the private-server test.

**Checkpoint**: all three stories work and fail well.

---

## Phase 6: Polish & Cross-Cutting

- [ ] T040 Measure on real cello audio, in the container: the Opus file size per minute at 96 kbps, the encoding time of a 30-minute recording, and the recorder's peak memory. Compare with plan.md (about 22 MB, "well under a minute", about 346 MB), set the bitrate constant in `crates/hindsight-io/src/opus.rs` and correct plan.md and research.md if the figures differ.
- [ ] T041 Sandbox check: build the Flatpak, run the permission check against `permissions.expected`, and do quickstart manual steps 1 to 5 on a desktop session; record the results in `crates/hindsight-app/tests/manual/flatpak-bundle.md` and `hig-review.md`.
- [ ] T042 [P] ADRs in `docs/adr/`: 0034 for the `Recording` facade and 0035 for saving as Opus through FFmpeg at 48 kHz; a note in 0003, 0016, 0018 and 0033 where the new behaviour changes what they say (FFmpeg now also encodes, the converter's target rate, a client now uses capture, and the permission ADR 0033 asked for).
- [ ] T043 [P] Check [README.md](../../README.md): add one plain sentence about recording only if it lists what the app does.
- [ ] T044 Run `cargo fmt` and `cargo clippy` per package, `cargo tree -p hindsight-core` (no multimedia crate), every test of `hindsight-io` and `hindsight-app`, and the quickstart end to end.
- [ ] T045 Close the feature with `/speckit-wrapup-finish`: update the living specs, keep the ADRs, and remove plan.md, tasks.md, research.md and the other delivery documents.

---

## Dependencies & Execution Order

### Phase dependencies

- **Phase 1** has no dependency. **Phase 2** follows it and blocks all stories: T002 and T003 are specs and can run in parallel with T004; T005 needs T004.
- **US6** needs Phase 2. **US7** needs US6 (the window, bar and `Recording`). **US8** needs US6, and T035 also needs T011; it can start in parallel with US7 where files differ.
- **Polish** needs the stories it measures: T040 and T041 need US6 at least, and T044 and T045 need everything.

### Within a story

Tests first and failing, then `hindsight-io`, then the app: T011 and T012 before T014, T015 before T016 and T017, T017 before T018 to T020.

### Files touched by more than one task (do not run these in parallel)

`crates/hindsight-app/src/ui/window.rs` (T017 to T020, T027, T028, T038), `crates/hindsight-app/src/ui/recording_bar.rs` (T015, T020, T028, T038), `crates/hindsight-io/src/recording.rs` (T012, T035), `crates/hindsight-io/src/capture/mod.rs` (T005, T034).

## Parallel Example: User Story 6

```text
Tests together (different files):
  T006 crates/hindsight-io/tests/recording.rs
  T007 crates/hindsight-io/tests/opus_writer.rs
  T008 crates/hindsight-app/tests/present/recording.rs
  T009 crates/hindsight-app/tests/ui/recording.rs
  T010 crates/hindsight-app/tests/deps_audit.rs

Then, together:
  T011 crates/hindsight-io/src/opus.rs
  T013 crates/hindsight-app/src/present/recording.rs
  T021 packaging/flatpak and meson.build
```

## Implementation Strategy

### MVP first (User Story 6)

1. Phase 1 and Phase 2.
2. Phase 3, stopping at its checkpoint.
3. Validate with the quickstart's automated steps, then manual step 1 on a real input.

This gives a working recorder, but not yet a safe one: do not ship the MVP alone, because losing a recording needs only a cancelled chooser. US7 follows at once.

### Incremental delivery

1. Setup and Foundational, then US6 (record and save).
2. US7 (protect the recording), the first shippable increment.
3. US8 (problems and limits).
4. Polish, the sandbox check and wrap-up.

## Notes

- The recording must never expose anything derived from the audio before the file exists (FR-003, plan Constitution Check I); T006 and T010 keep it true by tests, not by review.
- Shortcuts Ctrl+Shift+R, S and D are proposals in the spec's Keyboard table; change them there and in T019 together.
- Commit after each task or logical group, with messages that say why.

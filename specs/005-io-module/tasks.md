# Tasks: PipeWire capture backend

**Input**: [plan.md](plan.md), [spec.md](spec.md) (FR-025 to FR-027, SC-009), [research.md](research.md), [data-model.md](data-model.md), [contracts/capture-backend.md](contracts/capture-backend.md), [quickstart.md](quickstart.md)

**Tests**: required. FR-026 asks for server-free tests and a real-server test, so tests come first in the story phase.

**Where to run**: cargo in the `hindsight-work` container, `podman exec -e CARGO_TARGET_DIR=/workspace/target hindsight-work sh -c 'cd /workspace && cargo ...'`, one package at a time (`-p hindsight-io`, `-p hindsight-core`, `-p hindsight-app`).

**Scope**: only User Story 3 of the spec changes (a capture backend now exists on Linux). User Stories 1 and 2 are untouched and must stay green.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- Paths are relative to the repository root

---

## Phase 1: Setup

- [x] T001 Add PipeWire to the devcontainer and CI environment: `libpipewire-0.3-dev pipewire pipewire-bin wireplumber` in `.devcontainer/Dockerfile` and `.github/actions/setup/action.yml` (done while planning, commit `0b12443`)
- [x] T002 Add `pipewire = "0.10"` (no `v0_3_*` features) to `crates/hindsight-io/Cargo.toml` under `[target.'cfg(target_os = "linux")'.dependencies]` with a comment saying why, and add `[[test]] name = "capture_pipewire"` with `harness = false`; update `Cargo.lock`; confirm `tools/third-party.sh` still lists a licence for every package (research D1, D7)
- [x] T003 Read the minimum `libpipewire-0.3` version that `pipewire-sys` requires from the crate's build script, and add it as `pkg-config --atleast-version=<minimum> libpipewire-0.3` in `.github/actions/setup/action.yml`, like the GTK check (plan, Environment)

---

## Phase 2: Foundational (blocks the story)

**Purpose**: change selection so a platform can answer "unavailable" with its own message, without any backend yet.

- [x] T004 Change `native_backend()` in `crates/hindsight-io/src/capture/platform.rs` to return `Result<Box<dyn CaptureBackend>, SourceError>`: the non-Linux arm returns `SourceError::unavailable("audio capture is not available on this build")`; the Linux arm temporarily returns the same error; and move the message constant so `platform.rs` owns it (research D3)
- [x] T005 Make `CaptureSource::native()` in `crates/hindsight-io/src/capture/mod.rs` return the `Result` of `native_backend()` wrapped by `CaptureSource::new`, keeping its public signature (contracts/capture-backend.md, Selection)
- [x] T006 Run `cargo test -p hindsight-io` in the container: every existing test, including `crates/hindsight-io/tests/capture_unavailable.rs`, still passes unchanged

**Checkpoint**: behaviour is as before; selection can now carry a message per platform.

---

## Phase 3: User Story 3 - A Linux capture backend behind the interface (Priority: P3)

**Goal**: on Linux, `CaptureSource::native()` yields a PipeWire-backed source that records the default input and, once ended, behaves like any other source, while nothing in the application calls it.

**Independent test**: `cargo test -p hindsight-io` (server-free tests, reworked unavailable test) and `cargo test -p hindsight-io --test capture_pipewire` (private server, known tone), as in [quickstart.md](quickstart.md) steps 2 and 3.

### Tests first (write them, see them fail)

- [x] T007 [P] [US3] Server-free unit tests in `crates/hindsight-io/src/capture/pipewire/blocks.rs` (`#[cfg(test)]`): SPA chunk offset, size and stride to a sample slice (empty chunk, size not a multiple of the frame, offset past the end); node choice from a list of globals (source and virtual source count, sink and monitor do not, none gives "no audio input found"); stream state to `StreamFailed` message mapping (research D5, D7)
- [x] T008 [P] [US3] Rework `crates/hindsight-io/tests/capture_unavailable.rs`: keep the non-Linux test as it is; on Linux, re-run the test binary as a child with `PIPEWIRE_REMOTE` pointing at a socket that does not exist (the `HINDSIGHT_UI_TESTS_CHILD` pattern of `crates/hindsight-app/tests/ui/main.rs`), and in the child expect `Unavailable` with `PipeWire is not running` three times and an unchanged descriptor list (contracts/capture-backend.md, Selection; FR-017, FR-027, SC-005)
- [x] T009 [P] [US3] Integration test `crates/hindsight-io/tests/capture_pipewire.rs` (`harness = false`): skip with a printed reason when `pipewire` or `wireplumber` is not on `PATH`; otherwise start both with a private `XDG_RUNTIME_DIR` in a temp dir, create a virtual `Audio/Source` through the `pipewire` crate that plays a 440 Hz tone, re-run itself as a child against that server, and in the child run `CaptureSource::native()`, `begin()`, `end()`, attach the source to an engine as `crates/hindsight-io/tests/capture_standin.rs` does, and assert `verify_stream` passes, the length matches the played tone, and the pitch is within the stand-in test's tolerance (FR-026, SC-009; quickstart step 3)
- [x] T010 [US3] Extend `crates/hindsight-io/tests/capture_pipewire.rs` with the failure and silence cases, run in the same private server: dropping the virtual source mid-capture leaves the source `Failed` and the take not analysable; a server with no input gives `Unavailable("no audio input found")`; while capturing, `prepare` and `open` still fail `StillCapturing`; the server's node list during a capture holds one input stream of ours and no output stream (research D5, D6; FR-019)

### Implementation

- [x] T011 [US3] Create `crates/hindsight-io/src/capture/pipewire/blocks.rs` with the pure helpers T007 tests: chunk to samples, node choice by media class, state to error mapping, using the messages in contracts/capture-backend.md
- [x] T012 [P] [US3] Create `crates/hindsight-io/src/capture/pipewire/probe.rs`: connect a main loop and context, list registry globals after one `core.sync` round trip (2 s limit), choose with `blocks.rs`, close the connection, return `Unavailable("PipeWire is not running")` or `Unavailable("no audio input found")`, and create no stream (research D3; FR-027)
- [x] T013 [US3] Create `crates/hindsight-io/src/capture/pipewire/stream.rs`: the loop thread that owns main loop, context, core and an input stream (`F32` interleaved, rate and channels open, `AUTOCONNECT | MAP_BUFFERS`, `media.category=Capture`, `media.role=Music`), a `process` callback that only copies into the block channel, a `param_changed` callback that fixes the native format, a state callback that sends `Block::Failed`, and a `pipewire::channel` quit receiver; `start` waits up to 5 s for streaming (research D2, D4, D5, D6; data-model.md `PipewireSession.format`, `Block`, `Quit`)
- [x] T014 [US3] Create `crates/hindsight-io/src/capture/pipewire/mod.rs` with `PipewireBackend` (`platform()` is `"pipewire"`, `start` accepts `SystemDefault`) and `PipewireSession` implementing `CaptureSession` (20 ms `recv_timeout` returning an empty block, drain after stop, stored error after the received blocks, `Drop` quits and joins), and declare the module in `crates/hindsight-io/src/capture/mod.rs` under `cfg(target_os = "linux")` (data-model.md `PipewireBackend`, `PipewireSession`, States)
- [x] T015 [US3] In `crates/hindsight-io/src/capture/platform.rs`, make the Linux arm of `native_backend()` run the probe and return `PipewireBackend`, with the doc comment saying that a backend is one module per `target_os` (FR-025, FR-027)
- [x] T016 [US3] Make T007 to T010 pass in the container; also check by hand, with virtual inputs of 1, 2 and 6 channels, that capture ends in the seam format (research D4, *verify*), and fix what fails

### Dependency audits

- [x] T017 [P] [US3] In `crates/hindsight-core/tests/deps_audit.rs` change `the_io_crate_reaches_no_audio_device_crate` to allow only PipeWire crates among `AUDIO_DEVICE_CRATES` for `hindsight-io`, add a test that no crate other than `hindsight-io` has a `pipewire` crate among its direct dependencies, keep `pipewire` on the denylists of the engine, seam and notation tests, and update the module comment and the failing message that still says capture backends are a later feature (research D8; FR-002)
- [x] T018 [P] [US3] In `crates/hindsight-app/tests/deps_audit.rs` remove `pipewire` from `FORBIDDEN_CRATES` (size becomes 9), keep the source test that forbids `CaptureSource` and `capture::` in the app's sources, and say in the module comment that the app reaches PipeWire only through `hindsight-io` and never calls capture (research D8; FR-017)
- [x] T019 [US3] Run `cargo test -p hindsight-core --test deps_audit` and `cargo test -p hindsight-app --test deps_audit` in the container and confirm both pass

**Checkpoint**: the backend works against a real PipeWire server, selection reports unavailability in plain words, and no client calls it.

---

## Phase 4: Polish and cross-cutting

- [x] T020 [P] Write `docs/adr/0033-pipewire-backend-runs-its-own-loop-thread.md` in the format of the other ADRs (status, date 2026-12-19, feature 005-io-module): the `pipewire` crate, the loop thread that ends ADR 0018's "backends stay single-threaded", the connect-time probe, the private-server test; and add a note at the top of `docs/adr/0018-live-capture-offers-no-read-access-until-it-ends.md` pointing to it for the backend and for the dependency-audit consequence
- [x] T021 [P] Pin the pitch tolerance of SC-009 in `specs/005-io-module/spec.md` to the number `crates/hindsight-io/tests/capture_standin.rs` uses, instead of "the tolerance used for the stand-in backend"
- [x] T022 [P] Update the doc comments that still say no backend exists: the module header of `crates/hindsight-io/src/capture/mod.rs`, the crate header of `crates/hindsight-io/src/lib.rs`, the `description` in `crates/hindsight-io/Cargo.toml`, and `docs/adr/0015-audio-source-seam-and-io-crate.md` only if it states the fact the code now contradicts
- [x] T023 Run `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` per package in the container, then `cargo test` for `-p hindsight-audio`, `-p hindsight-core`, `-p hindsight-io`, `-p hindsight-cli` and `-p hindsight-app --test deps_audit`, and confirm the file-source and engine tests (User Stories 1 and 2) are unchanged and green
- [x] T024 Walk through [quickstart.md](quickstart.md) steps 1 to 4 in the container, and step 5 (`bundle` workflow or the local sandbox check) to confirm the app still starts with libpipewire linked and `packaging/flatpak/permissions.expected` unchanged
- [ ] T025 Run `/speckit-wrapup-finish` when everything above is done (living spec, ADRs, remove plan, tasks, research and the other delivery artifacts)

---

## Dependencies and order

- Phase 1 before Phase 2 (T002 gives the crate; T001 is done). T003 is independent of the rest.
- Phase 2 blocks Phase 3: T004, then T005, then T006.
- Within Phase 3: tests T007 to T010 first and failing; T011 before T012 to T014 (they use its helpers); T012 and T013 touch different files and can run in parallel after T011; T014 needs T013; T015 needs T012 and T014; T016 needs T015.
- T017 and T018 are independent of T011 to T016 (different files), but T019 needs both and T015.
- Phase 4: T020, T021, T022 in parallel after T016; T023 and T024 last, then T025.

## Parallel examples

```text
After T006:      T007  T008  T009        (three test files)
After T011:      T012  T013              (probe.rs and stream.rs)
Any time later:  T017  T018              (two audit files)
After T016:      T020  T021  T022        (docs and comments)
```

## Implementation strategy

There is one story, so the minimum increment is Phases 1 to 3.
Build bottom-up: the pure helpers (T011), then the probe (T012), which already gives a useful, testable answer for `native()`, then the stream (T013) and the session (T014).
Stop and run quickstart step 3 after T016 before touching the audits, because a failing real-server test can change D2 to D5 of the research.
Ship nothing that calls `CaptureSource::native()`: no consumer is added in this feature.

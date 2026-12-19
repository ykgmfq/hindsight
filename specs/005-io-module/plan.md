# Implementation Plan: PipeWire capture backend

**Branch**: `007-pipewire-capture-backend` | **Date**: 2026-12-19 | **Spec**: [spec.md](spec.md) (FR-025 to FR-027, SC-009; FR-017 and SC-005 reworded)

**Input**: A PipeWire capture backend for the capture interface of `hindsight-io`, with no consumer, and PipeWire brought into the development container and CI.

## Summary

`hindsight-io` gains one `CaptureBackend` for Linux that records the system's default audio input through PipeWire.
The engine, the audio seam crate, the CLI and the GUI do not change, and nothing calls `CaptureSource::native()`.
Selection moves from "no backend" to a probe at request time (FR-027): connect to PipeWire, list inputs, open no stream.
The interface of ADR 0018 stays as it is.
Verification has two layers (FR-026): server-free tests of the pure parts, and one test against a private headless PipeWire server in the style of ADR 0024.
PipeWire (daemon, session manager and development files) is added to the devcontainer image and to the CI setup action, which already say they must stay in sync.

## Technical Context

**Language/Version**: Rust 2024, toolchain pinned in `rust-toolchain.toml`; workspace lint `unsafe_code = "deny"` still holds, because the `pipewire` crate has a safe API.

**Primary Dependencies**: new `pipewire` 0.10 (safe Rust bindings, MIT) in `hindsight-io` for `target_os = "linux"` only, with no `v0_3_*` version features.
Its `-sys` crates need `libpipewire-0.3` development files, `pkg-config` and libclang (already present for FFmpeg).
The linked client library must be a release that has the symbols of those bindings; the runtimes below satisfy that.

**Storage**: N/A. A capture is held in memory by the existing recorder until it ends (ADR 0018).

**Testing**: `cargo test -p hindsight-io`. Server-free unit tests next to the code, plus one `harness = false` integration test that starts a private `pipewire` and `wireplumber` and re-runs itself against them (ADR 0024).

**Target Platform**: Linux with PipeWire, in the Debian trixie devcontainer, the `ubuntu-26.04` CI runners and the GNOME 51 Flatpak runtime.
Other platforms keep `Unavailable`.

**Project Type**: Rust workspace; this feature touches the library crate `hindsight-io`, its tests, and build environment files.

**Performance Goals**: none beyond keeping up with real time. The recorder drains blocks continuously.

**Constraints**: no consumer (FR-017); no sample, level or length readable before the capture ends (FR-019); no input stream opened by selection (FR-027); no network.

**Scale/Scope**: one backend of about 400 lines in four small modules, one test file, two audit tests changed, one ADR, two environment files.

## Constitution Check

*GATE: passed before Phase 0 and re-checked after Phase 1.*

| Principle or constraint | Result |
|---|---|
| I. Silence While Playing | Pass. The backend only copies blocks into the recorder's channel. It creates no output stream, no monitor, no meter and no tap, and the source still has no accessor before `Ended`. A server-free test checks that a session exposes nothing but `read_block`. |
| II. Offline analysis | Unchanged. Analysis starts only after the take ended. |
| III, IV, VI | Not touched. |
| V. Local-first, simple | Pass. One new dependency, justified in [research.md](research.md) D1. No network, no telemetry. |
| Compiled codebase | Pass. Rust. |
| Single process, in-process calls | Pass. PipeWire is the operating system's audio service, as ALSA would be. Hindsight's own components still call each other directly. The backend adds a thread inside the process, recorded in ADR 0033. |
| Check against Principle I (workflow rule) | Done above. |

No violations, so Complexity Tracking is empty.

## Project Structure

### Documentation (this feature)

```text
specs/005-io-module/
├── spec.md          # Living spec, clarified 2026-12-19
├── plan.md          # This file
├── research.md      # Decisions D1 to D10
├── data-model.md    # Backend, probe, session and block types
├── contracts/
│   └── capture-backend.md
├── quickstart.md
└── tasks.md         # Not created here (/speckit-tasks)
```

### Source code (repository root)

```text
crates/hindsight-io/
├── Cargo.toml                       # + pipewire, target-gated to Linux
├── src/capture/
│   ├── mod.rs                       # native() uses the Result of native_backend()
│   ├── platform.rs                  # native_backend() -> Result<_, SourceError>; Linux returns PipeWire
│   └── pipewire/                    # new, compiled on Linux only
│       ├── mod.rs                   # PipewireBackend, PipewireSession
│       ├── probe.rs                 # connect, list inputs, no stream
│       ├── stream.rs                # the loop thread, stream callbacks
│       └── blocks.rs                # pure: SPA chunk to samples, node choice, state to error
└── tests/
    ├── capture_unavailable.rs       # reworked: non-Linux unchanged; Linux with no server
    └── capture_pipewire.rs          # new: private server, known tone, harness = false

crates/hindsight-core/tests/deps_audit.rs   # IO crate may reach PipeWire crates and nothing else of AUDIO_DEVICE_CRATES
crates/hindsight-app/tests/deps_audit.rs    # `pipewire` leaves the app's forbidden list; the source test stays
.devcontainer/Dockerfile                    # + PipeWire packages
.github/actions/setup/action.yml            # + the same packages, version check
docs/adr/0033-pipewire-backend-runs-its-own-loop-thread.md   # new; 0018 gets a pointer
```

**Structure Decision**: the backend is a submodule of the existing `capture` module, selected from `platform.rs` under `cfg(target_os = "linux")`, exactly as ADR 0018 and the comment in `platform.rs` prescribe.
No new crate: nothing else needs to name it.

## Environment (the container request)

- `.devcontainer/Dockerfile` and `.github/actions/setup/action.yml` install `libpipewire-0.3-dev` (build), plus `pipewire`, `pipewire-bin` and `wireplumber` (the private server of the integration test).
  The Dockerfile comment already says the two lists must be kept in sync.
- The action also checks `pkg-config --atleast-version=<minimum> libpipewire-0.3`, as it does for GTK.
  The minimum is the one the `pipewire-sys` crate states; the implementation reads it from the crate.
- The running `hindsight-work` container already has these four packages installed by hand, so work can start there.
  That install is lost when the container is recreated, so the Dockerfile change is what makes it permanent.
- Flatpak needs no change in this feature: the GNOME runtime and SDK ship libpipewire, `permissions.expected` stays as it is (the delivery spec fixes it, and no client captures), and inside the sandbox the probe finds no server and reports `Unavailable`.
  The first feature that records must add the sandbox permission and amend the delivery spec.
  The bundle build and its `start` step are what prove the library resolves.

## Complexity Tracking

Empty: no constitution violation.

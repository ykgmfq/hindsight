# Quickstart: check the PipeWire backend

Prerequisites: the devcontainer (or `hindsight-work`) with PipeWire installed, see [plan.md](plan.md#environment-the-container-request).
Run cargo in the container as usual, with `CARGO_TARGET_DIR=/workspace/target` when the shared target volume is not writable.

## 1. The environment has PipeWire

```sh
pkg-config --modversion libpipewire-0.3     # 1.4.2 on trixie
command -v pipewire wireplumber pw-cli       # all three found
```

## 2. Server-free tests (FR-026, first part)

```sh
cargo test -p hindsight-io
```

Expected: all pass, including the block, node-choice and error-mapping tests, and `capture_unavailable`, which on Linux expects `PipeWire is not running` against a missing socket.
Without `pipewire` on `PATH` the integration test prints why it is skipped and passes.

## 3. A real server (FR-026 second part, SC-009)

```sh
cargo test -p hindsight-io --test capture_pipewire -- --nocapture
```

Expected: the test starts a private server, records a 440 Hz tone from a virtual input, and reports the seam format, a length within a tolerance of the played tone, and a pitch within the tolerance of the stand-in test.
It never opens the machine's own microphone.

Failure drill: with `PIPEWIRE_REMOTE` pointing at nothing, `CaptureSource::native()` is `Unavailable` with `PipeWire is not running`; with a server and no input it is `no audio input found`.

## 4. Nothing else changed

```sh
cargo test -p hindsight-core --test deps_audit      # engine, seam, notation: no PipeWire; IO crate: PipeWire only
cargo test -p hindsight-app --test deps_audit       # the app's sources still never name capture
cargo clippy --workspace --all-targets -- -D warnings
```

The CLI and the GUI tests need no change and no PipeWire.

## 5. Packaging

The Flatpak build (`bundle` workflow or the local sandbox check) still passes with an unchanged `permissions.expected`, and the app starts.

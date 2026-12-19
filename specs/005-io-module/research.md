# Research: PipeWire capture backend

No `NEEDS CLARIFICATION` remains. Items marked *verify* are confirmed during implementation.

Checked in the `hindsight-work` container (Debian trixie, PipeWire 1.4.2, WirePlumber 0.5.8):
- `pipewire` and `wireplumber` start headless with a private `XDG_RUNTIME_DIR`.
- `pw-loopback` creates a virtual `Audio/Source` (`vmic`) and its feeding sink. WirePlumber makes it the default source.
- A 440 Hz tone played into the sink arrived in a capture of the source at full amplitude (8000 of 8000), 48 kHz stereo.
- `cargo info pipewire` resolves to 0.10.1 (MIT, rust-version 1.80), and `libpipewire-0.3-dev` 1.4.2 satisfies `pkg-config`.

## D1. Bind PipeWire with the `pipewire` crate

- **Decision**: depend on `pipewire` 0.10 in `hindsight-io`, target-gated to Linux.
- **Rationale**: the spec asks for a PipeWire backend. The crate is the maintained safe binding, so `unsafe_code = "deny"` holds and no C is written. MIT, so `tools/third-party.sh` lists it.
- **Alternatives**: `cpal` reaches PipeWire only through ALSA compatibility and adds a device abstraction the spec does not want. Running `pw-cat` as a child process needs an executable that the Flatpak does not have and gives no failure detail. Raw `libpipewire` through `unsafe` is denied by the workspace lint.

## D2. The backend runs its own loop thread

- **Decision**: `start` spawns a thread that owns the PipeWire main loop, context, core and stream, and returns once the stream is streaming or has failed, within 5 s. The stream's `process` callback copies each buffer into a channel. `read_block` receives from that channel with a 20 ms timeout and returns an empty block on timeout. `stop` sends a quit message into the loop through `pipewire::channel`, and the thread ends and drops the sender.
- **Rationale**: PipeWire objects are not `Send` and are callback driven, but `CaptureSession` is `Send` and pull driven. A thread with a channel turns one into the other. Starting inside `start` keeps the spec's rule that a device that cannot start fails `begin()` itself.
- **Alternative**: drive the loop from `read_block` on the recorder thread with `loop.iterate`. It saves a thread, but the session would have to be built lazily on the recorder thread, so a missing device would show up at `end()` instead of `begin()`. Rejected.
- **Consequence**: ADR 0018 said backends are single threaded. ADR 0033 records the exception.

## D3. Selection is a probe that opens no stream (FR-027)

- **Decision**: `platform::native_backend()` returns `Result<Box<dyn CaptureBackend>, SourceError>`. On Linux it connects a context, lists globals once after a `core.sync` round trip (2 s limit), and looks for a node of class `Audio/Source` or `Audio/Source/Virtual`. A failed connection is `Unavailable("PipeWire is not running")`. No such node is `Unavailable("no audio input found")`. The connection is closed before returning. On other platforms it returns the existing "not available on this build" error.
- **Rationale**: the answer reaches the client before any recording starts, as the clarified spec requires. A connection is not an input stream, so no device is opened.
- **Alternative**: always return the backend and fail in `start`. Rejected in clarification.
- **Limit**: the answer can go stale before `begin()`, and then `begin()` fails as `StreamFailed`. This is accepted; the probe is advisory.

## D4. Format: take what the input has

- **Decision**: connect an input stream with `AUTOCONNECT | MAP_BUFFERS`, `media.category=Capture`, `media.role=Music`, and format `F32` interleaved with rate and channels left open. `NativeFormat` is read from the first `param_changed` format.
- **Rationale**: ADR 0018 puts every conversion in one converter, so the backend must not resample or remix. PipeWire's adapter already delivers interleaved `f32` when asked.
- **Edge**: `packed_f32_frame` takes a default layout for the channel count, so more than two channels downmix by that default. A device with more channels is not a target of this feature. *verify* with 1, 2 and 6 channel virtual inputs.

## D5. A device that vanishes (FR-027, edge cases)

- **Decision**: the state callback maps `Error` to `StreamFailed` with the server's message, and `Unconnected` after streaming and before a stop to `StreamFailed("the audio input was disconnected")`. The failure goes into the channel after the samples already received, so `read_block` returns it once the channel is drained. A start that never reaches streaming within 5 s is `StreamFailed("no audio input found")`.
- **Rationale**: matches the contract that a failed capture never yields an analysable take. *verify* by dropping the virtual input during a capture in the integration test.

## D6. Silence while playing

- **Decision**: only an input stream is created. The `process` callback only copies. No level, meter, tap, monitor or playback node exists, and the stream is not a monitor of a sink.
- **Rationale**: Principle I and FR-019. The recorder's private buffer is unchanged.
- **Check**: a server-free test asserts that the session type exposes no method but the three of `CaptureSession`, and the integration test lists the server's nodes during a capture and finds one input stream of ours and no output stream.

## D7. Test design (FR-026, SC-009)

- **Server-free tests**, next to `blocks.rs`: SPA chunk offset, size and stride to a sample slice (empty chunk, size not a multiple of the frame, offset past the end); node choice from a list of globals (source, virtual source, sink and monitor ignored, none); state to error mapping.
- **Integration test** `capture_pipewire.rs`, `harness = false` like the UI tests of ADR 0024: it starts a private `pipewire` and `wireplumber` in a temporary runtime directory, creates a virtual source whose stream plays a 440 Hz tone (built with the same crate, so no `pw-loopback` or `pw-cat` binaries are needed), and re-runs itself as a child against that server. The child asks `CaptureSource::native()`, begins, ends, attaches the source to an engine, and checks the seam format, the length and the pitch within the tolerance of `capture_standin.rs`.
- **Re-running as a child** is needed because `set_var` is `unsafe` and the workspace denies unsafe code, and ADR 0024 uses the same device.
- **Skip**: if `pipewire` or `wireplumber` is not on `PATH`, the test prints why and passes. Because it always uses its own server, a developer's real microphone is never opened, and the test does not depend on a server being reachable.
- **`capture_unavailable.rs`**: its descriptor check holds on non-Linux. On Linux, the child runs with `PIPEWIRE_REMOTE` pointing at a socket that does not exist, expects `Unavailable("PipeWire is not running")` three times and no descriptor left open.
- **Alternative rejected**: only a mocked PipeWire. It would not check the callback and format negotiation, which is where backends fail.

## D8. The dependency audits change

- **Decision**: in `crates/hindsight-core/tests/deps_audit.rs`, `the_io_crate_reaches_no_audio_device_crate` becomes "the IO crate reaches no audio-device crate except PipeWire's", and a new test asserts that no crate except `hindsight-io` depends on a `pipewire` crate. The engine, audio and notation tests keep `pipewire` on their denylists. In `crates/hindsight-app/tests/deps_audit.rs` the tree test drops `pipewire` from `FORBIDDEN_CRATES`, because the app's tree now holds it through `hindsight-io`. The source test (no `CaptureSource` or `capture::` in app sources) is what keeps the app from capturing, and it stays.
- **Rationale**: the audits guard "no client captures", and what holds that now is source-level and graph-level, not "the crate is absent".

## D9. Container and CI packages

- **Decision**: add `libpipewire-0.3-dev pipewire pipewire-bin wireplumber` to the Dockerfile and to the setup action, and a `pkg-config` version check. The integration test needs the daemon, the session manager is what links a stream to the default source, and `pw-cli` from `pipewire-bin` helps debugging.
- **Risk**: the CI runner image and WirePlumber differ from trixie. *verify* on the first CI run. If WirePlumber misbehaves headless there, the test skips and says so, and the failure is visible in the log.

## D10. Flatpak

- **Decision**: no manifest or permission change now.
- **Rationale**: nothing captures, and the delivery spec fixes the permission set. The runtime provides the library, which the bundle's `start` step proves.
- **Open for the recording feature**: the sandbox permission to reach the audio server, and the amendment of the delivery spec.

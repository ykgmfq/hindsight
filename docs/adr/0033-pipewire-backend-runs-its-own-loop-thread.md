# 0033. The PipeWire capture backend runs its own loop thread, and selection is a connect-time probe

- Status: Accepted
- Date: 2026-12-19
- Feature: 005-io-module

## Context
[0018](0018-live-capture-offers-no-read-access-until-it-ends.md) fixed the capture interface and shipped no backend.
Linux is the first platform to get one, and the spec asks for PipeWire.
PipeWire's objects are callback driven and not `Send`, while a `CaptureSession` is pull driven and `Send`, and 0018 said backends stay single-threaded.
The spec also asks that a platform without a usable input says so when the source is requested, not when recording starts, and that asking opens no input.

## Decision
- **The backend uses the `pipewire` crate**, target-gated to Linux in `hindsight-io`.
  It is a safe binding, so `unsafe_code = "deny"` still holds.
- **A session owns a loop thread.**
  `start` spawns a thread that owns the main loop, context, core and one input stream, and returns once the stream is streaming or has failed, within 5 s.
  The stream's `process` callback only copies each buffer into a channel, `read_block` drains it with a 20 ms timeout, and `stop` and drop send a quit message into the loop and join the thread.
  This ends 0018's "backends stay single-threaded": the thread is inside the backend, and nothing of it crosses the seam.
- **`native_backend()` returns a `Result`, and on Linux it probes.**
  It connects, lists the registry once after a round trip (2 s limit), and closes.
  A refused connection is `Unavailable("PipeWire is not running")`, no `Audio/Source` or `Audio/Source/Virtual` node is `Unavailable("no audio input found")`.
  A connection is not an input stream, so no device is opened.
  The answer is advisory: a device that vanishes before `begin()` fails there as `StreamFailed`.
- **The backend takes what the input has.**
  It asks for interleaved `f32` with rate and channels open, and converts nothing, so the one converter of 0018 stays the only one.
- **Tests run against a private server.**
  `capture_pipewire` starts its own `pipewire` and `wireplumber` in a temporary runtime directory, creates a virtual input playing a known tone with the same crate, and re-runs itself as a child against it, as the UI tests do for their compositor ([0024](0024-ui-tests-run-in-a-private-headless-compositor.md)).
  It never opens the machine's own microphone, and skips with a reason when the two programs are not installed.
- **The dependency audits follow.**
  The IO crate may reach PipeWire crates and no other audio-device crate, no other crate may depend on one, and the app's tree now holds the library through `hindsight-io`.
  What keeps the app from capturing is the source audit that forbids `CaptureSource` and `capture::` in its sources.

## Alternatives considered
- **`cpal`**: reaches PipeWire only through ALSA compatibility and adds a device abstraction nobody asked for.
- **Running `pw-cat` as a child process**: needs an executable the Flatpak does not have, and gives no failure detail.
- **Driving the loop from `read_block`**: saves a thread, but the session would be built on the recorder thread, so a missing device would show at `end()` instead of `begin()`.
- **Always returning the backend and failing in `start`**: the client would learn that capture is impossible only after the player began.
- **A mocked PipeWire only**: it would not exercise format negotiation and the callbacks, which is where backends fail.

## Consequences
- A capture costs one more thread, joined when the session is dropped.
- A build needs `libpipewire-0.3` development files, and the development container and CI install them with the daemon and session manager the integration test uses.
- Inside the Flatpak sandbox the probe finds no server unless the audio socket is granted.
  The manifest now grants it: `--filesystem=xdg-run/pipewire-0`, one socket and no player files, listed in `permissions.expected` ([0025](0025-one-flatpak-manifest-for-release-and-sandbox-check.md)).
  `--socket=pulseaudio` does not expose the PipeWire socket a native client needs.

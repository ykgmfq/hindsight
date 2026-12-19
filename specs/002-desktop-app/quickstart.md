# Quickstart: validate recording

Build and test only in the devcontainer or Flatpak, as for the rest of the project (CLAUDE.md), and one package at a time.

## Automated

1. **IO module** (no device, no server):
   `cargo test -p hindsight-io --test recording`
   Stand-in backend: start, stop, save, read back through `FileSource`; limit stop; failure with partial audio; the saved file's length and tone pitch match the recording (the bounds of research R2); the Opus encoder check; no accessor of audio (compile-fail style check in the contract tests).
2. **IO module on a real server** (skips without `pipewire` and `wireplumber`):
   `cargo test -p hindsight-io --test capture_pipewire`
   A 440 Hz tone from a virtual input, recorded through `Recording`, saved, and the saved file's pitch is within 5 Hz (SC-009 style).
3. **App presentation and audit**:
   `cargo test -p hindsight-app --test present --test deps_audit`
   Words and outcome sentences; the quit warning counts a recording; the source audit allows only `Recording`.
4. **App UI** (private headless compositor):
   `cargo test -p hindsight-app --test ui recording`
   With a stand-in backend injected: Record shows the bar and disables the rest; narrow width shows the page; Stop opens the chooser path (a test hook gives the path); the saved file becomes a take; cancel then Keep, and cancel then Discard; quit while recording asks; the limit stops by itself; a lost input offers the partial audio.

## Manual, once per release candidate

Recorded in `crates/hindsight-app/tests/manual/hig-review.md` and `flatpak-bundle.md`.

1. **Real input**: on a desktop session, open a fixture score, press **Record**, play a few notes, **Stop**, save, and read the report of the new take. Check that no meter, level or cursor appeared while recording (FR-003).
2. **Sandbox**: install the Flatpak bundle, and repeat step 1. Check `flatpak info --show-permissions` against `permissions.expected` (the `xdg-run/pipewire-0` entry is the only addition). If recording says "PipeWire is not running" inside the sandbox, the permission is missing (research R6).
3. **Narrow window**: resize to 360 px while recording; the page shows only the time, **Stop** and **Discard**; Stop still works by keyboard.
4. **Orca**: the start and stop are announced, and **Stop** and **Discard** are reachable by Tab.
5. **Lost input**: unplug or disable the microphone mid-recording; the app says so and offers the captured part for saving.

## Done when

All automated steps pass in the container, the manual list is recorded, the 005 and 006 specs and FR-014 of the 002 spec are amended, and `cargo tree -p hindsight-core` still shows no multimedia crate.

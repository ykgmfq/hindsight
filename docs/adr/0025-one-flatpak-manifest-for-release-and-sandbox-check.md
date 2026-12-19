# 0025. One Flatpak manifest serves the release bundle and the sandbox check

- Status: Accepted
- Date: 2026-12-15
- Feature: 006-delivery
- Supersedes: [0023](0023-sandbox-is-verified-with-a-test-only-flatpak.md)

## Context
ADR 0023 verified the sandbox with a test-only manifest under a `.Devel` application id and said packaging must start from its permission list and never widen it.
Delivery needs a manifest for the release bundle.
Two manifests would let two permission lists drift apart.

## Decision
`packaging/flatpak/io.github.ykgmfq.Hindsight.json` builds the release bundle, the proposed-change check and the local sandbox check.

- **Application id**: the real `io.github.ykgmfq.Hindsight`, so the `--own-name` workaround of 0023 is gone.
- **Permissions**: Wayland, IPC and DRI, and since recording the PipeWire socket (`--filesystem=xdg-run/pipewire-0`, [0033](0033-pipewire-backend-runs-its-own-loop-thread.md)). Fallback X11, which 0023 had, is dropped: the app is a Wayland-only GNOME app, and Flatpak 1.16 (the CI runner) lists that socket as `x11;wayland;fallback-x11;` where Flatpak 1.18 lists `fallback-x11;wayland;`, so one expected set could not hold on both.
  `packaging/flatpak/permissions.expected` writes the set down, and `tools/check-bundle.sh` fails when the installed app differs.
- **FFmpeg**: from the runtime and its `codecs-extra` extension, as in 0023. The bundle ships none.
- **Crates**: fetched at build time with `cargo build --locked`, with the network permission in the build arguments only.
  Vendoring is the route to Flathub and can be added without changing the permission list.
- **Single-file bundle**: built with `--runtime-repo` pointing at the Flathub repository file, so installing it on a machine without Flathub configured offers to add the remote and fetches the runtime (and the `codecs-extra` extension with it) without a manual step.
- **Build system**: the module uses `"buildsystem": "meson"`. `meson.build` runs `cargo build --release --locked` and installs the executable, desktop entry, icons, metainfo, licence texts and third-party list, so the manifest holds no list of shell commands and the install locations are declared once.
  Cargo stays the compiler driver, so `cargo build` and `cargo test` work unchanged for development. `Cargo.toml` stays the only version (no `version` in `meson.build`).
- **Checks**: Meson tests in `meson.build`, run by `ninja test` after the build (`run-tests`): `metadata-appstream` and `metadata-desktop` validate the metainfo and the desktop entry, and `decode` runs the `hindsight-io` tests, which decode the committed audio and video fixtures with the runtime's FFmpeg. `encode` runs the Opus writer test, which writes and reads back a short Opus file with it ([0035](0035-recordings-are-saved-as-opus-at-48-khz.md)).
  A missing icon, desktop entry or metainfo fails earlier, when Meson configures, because `install_data` needs the file.
  The build files are the one place that says what the build checks, so the manifest has no test commands and the bundle script only builds and packs.
- **File chooser**: the portal walkthrough stays manual, once per release candidate (`crates/hindsight-app/tests/manual/flatpak-bundle.md`), because a `GtkFileDialog` cannot be driven in CI.

## Alternatives considered
- **Keeping the `.Devel` manifest beside a release manifest**: two permission lists, and the check would not test what ships.
- **A bundled LGPL FFmpeg**: a long extra build per machine type and a version to track; only needed if a later runtime drops the decoders the fixtures use.
- **An "open this file" command line in the app**: product code that exists only for the check.
- **CMake or Autotools**: the same shape as Meson with less use among GNOME apps and more files, for no gain.
- **Meson's own Rust support**: `rust.workspace()` (Meson 1.12 in the GNOME 51 SDK) fetches the crates of `Cargo.lock` and compiled all but six of 114 targets unchanged, but Meson does not run `build.rs`. The six crates (`serde_core`, `ffmpeg-sys-next`, `rustix`, `zip`, `serde_derive`, `thiserror-impl`) would each need an overlay or patch inside third-party code, which the project does not make, so Cargo stays the compiler.

## Consequences
- The sandbox claim and the shipped permissions are one file.
- A release needs network at build time and, for the player, once at install to fetch the runtime.
- Moving to a newer GNOME runtime changes the SDK extension branch and the FFmpeg major version, and is its own change.

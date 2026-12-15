# 0023. Sandbox behaviour is verified with a test-only Flatpak manifest

- Status: Superseded by [0025](0025-one-flatpak-manifest-for-release-and-sandbox-check.md)
- Date: 2026-12-15
- Feature: 002-desktop-app

## Context
The app must work sandboxed and read only the files the player chose through the system file chooser (FR-031).
Packaging (Flatpak, desktop entry, icon, app metadata, Flathub) is a later feature, but the sandbox behaviour must be tested now, so that later packaging does not reveal a design that needs file access the sandbox will not give.
Portal paths (`/run/user/…/doc/…`) only appear for a sandboxed app that has an app id.

## Decision
A test-only Flatpak manifest, `crates/hindsight-app/tests/sandbox/io.github.ykgmfq.Hindsight.Devel.json`, builds the executable in `org.gnome.Sdk` with the `rust-stable` and `llvm21` SDK extensions and runs it as a development app.
It is never published and has no desktop entry, icon or metainfo.

- **App id**: `io.github.ykgmfq.Hindsight.Devel`.
  The app registers as `io.github.ykgmfq.Hindsight`, so the manifest adds `--own-name=io.github.ykgmfq.Hindsight`, or startup fails with `Failed to register: ServiceUnknown`.
- **Permissions**: `--socket=wayland`, `--socket=fallback-x11`, `--share=ipc` and `--device=dri` only.
  There is no filesystem permission, no network and no audio device.
- **FFmpeg**: the GNOME SDK has the headers, and the runtime's `codecs-extra` libraries (libavformat 61, libavcodec 61, libswresample 5) are linked directly, so the manifest needs no FFmpeg module.
  If a later runtime lacks the AAC or H.264 decoders the fixtures use, the manifest builds an LGPL FFmpeg with demuxers and decoders only.
- **Build details**: the SDK extensions must be on the branch the SDK declares (25.08 for GNOME 50), and bindgen needs `BINDGEN_EXTRA_CLANG_ARGS` for clang's resource headers.

The manual check opens a score and media from outside the sandbox through the file chooser portal, and confirms that import, attach and analysis work, and that `flatpak info --show-permissions` lists no filesystem access.

## Alternatives considered
- **`flatpak run org.gnome.Platform` with the plain binary**: there is no app id, so portal behaviour is undefined.
- **A bubblewrap wrapper script**: it gets no portals, so it cannot exercise the file chooser path that FR-031 is about.

## Consequences
- The sandbox claim is checked by a real portal path, not simulated.
- The portal file-chooser steps and AAC or H.264 decoding inside the sandbox need a person at the window, so they are a manual check.
- When the packaging feature arrives, it starts from this manifest's permission list and must not widen it.
- Inside the sandbox the app may not see an OMR sidecar beside the score, so the Score Origin dialog offers **Add OMR sidecar…** as a second file chooser.

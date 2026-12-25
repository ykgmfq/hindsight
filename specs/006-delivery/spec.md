# Delivery

**Status**: Living spec (delivered 2026-12-18)
**Origin**: 006-delivery

This is the contract for how Hindsight reaches a player.
Change it first when behaviour changes, then change the packaging, workflows and checks.
Requirement and criterion numbers are stable identifiers: do not renumber them.
Design rationale is in the ADRs listed under [Related decisions](#related-decisions).

## Overview

Every release of Hindsight comes with a Flatpak bundle for each supported machine type.
A cellist downloads one file, installs it and starts Hindsight like any other desktop application, without a toolchain and without installing media libraries.

The bundle carries the desktop app of [002-desktop-app](../002-desktop-app/spec.md) and the `hindsight` command-line tool of the [engine API](../001-headless-backend/contracts/engine-api.md), which verifies MusicXML scores.
It adds no product behaviour. The app inside the bundle does what the app built from source does, and it keeps everything on the player's machine.

The release page is the delivery channel. Publishing to an app store (Flathub) is not part of this contract.

## User Scenarios

### User Story 1 - Install and start Hindsight from a release (Priority: P1)

A cellist who has never built software opens the project's release page, downloads the Flatpak bundle of the latest release, installs it, and starts Hindsight from their application menu.

**Independent test**: on a clean machine with Flatpak installed and nothing else from the project, install the bundle from the downloaded file and start the app from its application menu entry. The main window opens.

**Acceptance scenarios**:

1. **Given** a release, **When** the player looks at its page, **Then** the Flatpak bundle is listed as a downloadable file next to a checksum for it, with the release version in its name.
2. **Given** a machine with Flatpak and no other Hindsight dependency, **When** the player installs the downloaded bundle, **Then** installation completes without asking them to install anything else by hand, and Hindsight appears in the application menu with its name and icon.
3. **Given** Hindsight is installed from the bundle, **When** the player starts it, **Then** the main window opens, and the app reports the same version as the release.
4. **Given** an older release is installed, **When** the player installs the bundle of a newer release, **Then** it replaces the older one, and the player's data is kept as the app keeps it for any other update.
5. **Given** Hindsight is installed from the bundle, **When** the player removes it with the usual Flatpak uninstall, **Then** the application menu entry disappears and nothing the player owns (their score and recording files) is touched.

### User Story 2 - The installed app does real work, in its sandbox (Priority: P1)

The player uses the installed app for the whole workflow: they open a score, add a recording of their playing as a take, and read the report.
Recordings in the formats the app supports from source (audio files, video files, and the usual browser and phone recording formats) decode in the installed app too.

**Independent test**: install the bundle, then open a fixture score and add one fixture take of each supported media kind through the file chooser. Each take is analysed and reported as it is in the app built from source.

**Acceptance scenarios**:

1. **Given** the installed app, **When** the player chooses a score and a recording through the system file chooser, **Then** the app can read exactly those files and the workflow completes as in the app built from source.
2. **Given** the installed app, **When** it is asked to read a file the player has not chosen (for example in their home folder), **Then** it cannot, and no broader file access was granted at install time.
3. **Given** a recording in each media kind the app supports (audio file, video file, a recording with several audio tracks), **When** the player adds it, **Then** it decodes and produces the same report as the app built from source on the same machine class, with the decoder version recorded.
4. **Given** the installed app, **When** it runs, **Then** it has no network access, so no audio, score or practice data can leave the machine.
5. **Given** the installed app, **When** the player plays their cello while the app is open, **Then** the app shows or sounds nothing about the performance, exactly as the app built from source does (silence rule).

### User Story 3 - A release produces its bundle without manual work (Priority: P2)

The maintainer publishes a release, and the Flatpak bundle for it appears on the release page, built from the tagged source, with no hand-made files.

**Independent test**: publish a release candidate version. Its page gets the bundles and checksums for every supported machine type, and each passes the installation check of User Story 1.

**Acceptance scenarios**:

1. **Given** the maintainer marks a version as a release, **When** the automated release run finishes, **Then** the release page lists one bundle and one checksum per supported machine type (x86_64 and aarch64).
2. **Given** the same tagged source, **When** the release run is repeated, **Then** it produces a bundle of the same version with the same contents (same files, same declared permissions, same app metadata).
3. **Given** a change that breaks the bundle (the app no longer starts, a needed library is missing, a permission is added that was not meant), **When** it is proposed as a change that bumps the workspace version (the release commit), **Then** the check that builds and smoke-tests the bundle fails before it can be merged, not at release time.
4. **Given** the bundle build fails during a release, **When** the maintainer looks at the release page, **Then** it carries no partial or unverified bundle, and the failure says which step failed.
5. **Given** a bundle was built, **When** the release run finishes, **Then** the bundle has been installed in a clean environment, the app has started and quit normally, the fixture recordings have decoded and a short Opus file has been written and read back in the same runtime, before the bundle is attached to the release.

### User Story 4 - The app looks like a proper desktop application (Priority: P3)

In the application menu, in software centres and in the window switcher, Hindsight shows its real name, a recognisable icon, a short summary, a longer description, its licence and its version history.

**Independent test**: validate the app metadata with the standard checks, and look at the installed app in the application menu and the window switcher.

**Acceptance scenarios**:

1. **Given** the installed app, **When** the player looks in the application menu, **Then** it shows the name "Hindsight", the icon, and a category that places it among music applications.
2. **Given** the app's metadata, **When** it is checked with the standard validation tools, **Then** there are no errors, and each release has a dated entry with its notes.
3. **Given** the app is running, **When** the player looks at the window switcher, **Then** the window is shown with the same name and icon as in the menu.
4. **Given** the metadata, **When** a person reads the description, **Then** it states that Hindsight speaks only after the player has played, that everything stays on the machine, and which file formats it takes.

## Edge cases

- A player whose desktop session is X11 only: the app has no X11 access and does not start there, so the release page states that Hindsight needs a Wayland session.
- A player on a machine type with no bundle (for example 32-bit or another architecture): the release page states which machine types are covered, and the player is not given a bundle that will not run.
- A player downloads the bundle but the download was truncated or corrupted: the published checksum lets them detect it before installing, and the installer refuses a damaged file.
- A player installs the bundle on a system with the system-wide media libraries missing or of another version: the bundle does not rely on any library from the host, so results do not depend on what the host has.
- The version in the bundle name, the app, its metadata and the release disagree: this must be impossible, and the release run stops if it detects it.
- Two releases are installed one after the other, or the same bundle is installed twice: the result is one installed Hindsight at the later version.
- The player starts the app twice: behaviour is the same as for the app built from source.
- A release is published from a tag that was not tested: the bundle is built and smoke-tested from that tag, regardless of earlier runs.
- A media library licence or a codec patent would forbid redistribution: the bundle ships only components that may be redistributed, and it handles audio only: it decodes it and writes Opus, which is royalty-free (as the app does from source).

## Requirements

### Functional requirements

**The bundle**

- **FR-001**: Every release MUST include one installable Flatpak bundle of the desktop app per supported machine type (x86_64 and aarch64), each with a published checksum, and the version in each file name.
- **FR-002**: A bundle MUST install on a machine that has Flatpak and nothing else from the project, with no manual installation of media libraries or toolchains.
- **FR-003**: A bundle MUST contain the desktop app of [002-desktop-app](../002-desktop-app/spec.md), the `hindsight` command-line tool, and everything they need at run time, including the media decoding and the Opus encoding it needs, so that behaviour does not depend on libraries on the host.
- **FR-004**: The components shipped in a bundle MUST be ones that may be redistributed, and each shipped third-party component and its licence MUST be listed for the player.
- **FR-005**: Installing a bundle of a newer release over an older one MUST replace it, and uninstalling MUST remove the app without touching the player's own score and recording files.

**Sandbox and privacy**

- **FR-006**: The installed app MUST be granted no network access.
- **FR-007**: The installed app MUST be granted no access to the player's files beyond what the player gives it through the system file chooser, and no access to devices beyond the graphics device and the one audio-server socket (`xdg-run/pipewire-0`) that recording needs.
  That socket is a single file in the runtime directory, not a folder of the player's.
  The bundle's declared permissions MUST be written down in one place and checked on every proposed change that bumps the workspace version.
- **FR-008**: The installed app MUST show no real-time feedback during capture or playing, as the app built from source does (constitution Principle I).
  Packaging MUST NOT add any such feature.

**Desktop identity**

- **FR-009**: The installed app MUST have a stable application identifier, an application menu entry with name, icon and music category, and a window that carries the same name and icon.
- **FR-010**: The app MUST ship metadata with a summary, a description that states the silence rule and local-only operation, the licence, screenshots, a project link, and a dated release note for each release, and that metadata MUST pass the standard validation checks without errors.
- **FR-011**: The version shown by the app, by the metadata, in the bundle file name and on the release page MUST be the same.

**Building and checking**

- **FR-012**: Bundles MUST be built by an automated run from the tagged source of a release, with no hand-made input, and the same source MUST produce a bundle with the same contents.
- **FR-013**: Before a bundle is attached to a release, the run MUST install it in a clean environment, start the app, decode the fixture recordings and write and read back a short Opus file in the same runtime, and it MUST attach nothing if any step fails.
  The walkthrough through the system file chooser (open a score, add a take, read the report) cannot be driven by automation, so it is a manual check on each release candidate.
- **FR-014**: The same build and smoke test MUST also run on a proposed change that bumps the workspace version, and merging that change MUST require it to pass, so that a broken bundle is found before the release commit is merged. Other proposed changes do not build the bundle.
- **FR-015**: The release page MUST state which machine types are covered and how to install the bundle, in plain words.
- **FR-016**: The bundle MUST build and install through a declared build system, not through a list of shell commands in the manifest.
  The build files state what is installed (the executables, the shared libraries, the desktop entry, the icons, the metainfo and the licence texts) and what the build checks.
  The metadata validation, the decode check and the encode check MUST run as tests of that build, so that the build files are the one place that says what the build checks. The script that builds the bundle only builds and packs.
  Third-party crates are built as published, with no patch or overlay of ours inside them.
- **FR-017**: A module that more than one shipped executable uses MUST be in a shared library the bundle holds once, never a copy in each.

### Key entities

- **Release**: a tagged version of Hindsight (`v<version>`), with release notes and the files attached to it. It is either not published (checks running or failed, nothing attached) or published with all files attached; there is no half-attached state.
- **Bundle**: the single installable file for one release and one machine type, named `hindsight-<version>-<arch>.flatpak`. It has a version, a machine type, a checksum and a list of shipped components with licences.
- **App identity**: the identifier, name, icon, category, summary, description, licence and release notes by which the desktop shows the app.
- **Permission set**: the documented list of what the installed app may reach: the display, the graphics device, shared inter-process communication, the audio-server socket and the file chooser, and nothing else.

## The contract

### Files on the release page

For each release `v<version>`, and for each of `x86_64` and `aarch64`:

| File | Meaning |
|---|---|
| `hindsight-<version>-<arch>.flatpak` | The Flatpak bundle. |
| `hindsight-<version>-<arch>.flatpak.sha256` | One line in `sha256sum` format, checked with `sha256sum -c`. |

The release page text states the covered machine types, the install command (`flatpak install --user hindsight-<version>-<arch>.flatpak`), that the first install fetches the GNOME runtime from Flathub, and the release notes.
No other file is attached: no separate command-line tool, no signature, and no source archive beyond what the hosting adds on its own.

### What the installed app provides

- Application id `io.github.ykgmfq.Hindsight`, launched by `flatpak run io.github.ykgmfq.Hindsight` or from the application menu.
- The command-line tool `hindsight`, run with `flatpak run --command=hindsight io.github.ykgmfq.Hindsight`.
  `hindsight verify` checks a MusicXML or MXL score without analysing anything, and says what is faulty.
  The sandbox hides the player's files from it too, so the caller grants a folder for that run, for example `--filesystem="$PWD":ro`.
- A desktop entry named "Hindsight" in the Music category, and a full-colour and a symbolic icon under the application id.
- Metainfo that passes `appstreamcli validate --no-net` with no error and no warning, and `desktop-file-validate` for the desktop entry.
- The licence texts and the third-party list under `/app/share/licenses/io.github.ykgmfq.Hindsight/`.
- The permissions below, and no others.
- No FFmpeg and no translations (English only; no language is shipped yet).

### The permission set

`packaging/flatpak/permissions.expected` holds what `flatpak info --show-permissions` prints for the installed app:

```text
[Context]
shared=ipc;
sockets=wayland;
devices=dri;
filesystems=xdg-run/pipewire-0;
```

The one filesystem entry is the audio server's socket, which a native PipeWire client needs to record (`--socket=pulseaudio` does not expose it).
There is no other filesystem entry, no network share and no bus talk or own-name entry.
A change to this file is a change to what the app may reach and is reviewed as such.

### What the checks cover

Each step of a run reports pass or fail by name, so a failed run says where it stopped: `version`, `build`, `shared`, `metadata`, `decode`, `encode`, `install`, `permissions`, `sandbox`, `cli`, `start`.

| Step | Proves |
|---|---|
| `version` | The tag is `v<workspace version>`, and the newest metainfo release entry has the same version. |
| `build` | The app builds and installs in the SDK from the checked-out tree, and every file the bundle installs exists (a missing installed file stops the build before the compile). |
| `shared` | A test of the build: both executables load `libhindsight.so`. |
| `metadata` | A test of the build: the desktop entry and the metainfo validate. |
| `decode` | A test of the build: the committed audio and video fixtures decode with the runtime's FFmpeg. |
| `encode` | A test of the build: a short Opus file is written and read back with the runtime's FFmpeg, so a runtime without the Opus encoder fails the build and not a player's recording. |
| `install` | The bundle installs into an empty Flatpak installation from the file alone. |
| `permissions` | The installed app's permissions equal the permission set above. |
| `sandbox` | Only the loopback interface exists inside the sandbox, and a marker file in the host's home is not visible. |
| `cli` | The installed `hindsight` verifies an OMR fixture from a folder granted for that run and reports its OMR tool. |
| `start` | Under a private session bus and a headless compositor, the app owns its bus name within 20 seconds and exits with status 0 when asked to quit. |

Seeded failures are caught before a bundle exists (`metadata`, `decode` and `encode` run in the build, after the compile) or at the named step: an executable that is not installed fails the build; `--share=network`, `--filesystem=home` or any filesystem entry other than the audio socket added to the manifest fails `permissions`.
The check never touches the desktop session it runs in.

### Manual check per release candidate

The walkthrough in `crates/hindsight-app/tests/manual/flatpak-bundle.md` (install from the file, open a fixture score through the file chooser, add the audio, video and multi-track fixture takes, uninstall) is done once per release candidate on a machine with a real desktop session, and its result is recorded in that file.

## Success criteria

- **SC-001**: A cellist with Flatpak already on their machine goes from the release page to a running Hindsight window in under 5 minutes, with no step beyond download, install and start.
- **SC-002**: 100 % of releases published carry a bundle and checksum for each supported machine type, and every one of them has passed the install, start and fixture-decoding check before publishing, and each release candidate has had the manual file-chooser walkthrough.
- **SC-003**: Every supported media kind in the fixture set yields the same take and report in the installed app as in the app built from source, in 100 % of fixture cases.
- **SC-004**: The installed app can open zero files the player did not choose, and has zero network access, as confirmed by inspecting its declared permissions and by an automated attempt on each build.
- **SC-005**: A broken bundle is caught by the check on a version-bumping proposed change in 100 % of seeded failures (app does not start, a needed library missing, an unintended permission added), before it reaches a release.
- **SC-006**: Building the same tagged source twice gives bundles that agree on version, file list, permissions and metadata.
- **SC-007**: The metadata passes the standard validation with zero errors on every release.

## Assumptions and constraints

- **Silence rule (Principle I)**: packaging adds no capture and no playback feature, so it cannot show real-time feedback; FR-008 and User Story 2 scenario 5 keep it that way.
- **Licence**: the app is licensed under the GNU GPL, version 3 or later, and the bundle carries the licence text. The Bravura glyph data stays under its own SIL OFL 1.1 text.
- **Channel**: a downloadable file on the project's release page.
- **Machine types**: x86_64 and aarch64 Linux, the machine types that 002-desktop-app targets.
- **Signing**: the checksum protects against corruption; cryptographic signing is not provided. A player who needs stronger assurance can build from source.
- **Release trigger**: a release is a version tag `v*` that the maintainer pushes. The workspace version in `Cargo.toml` is the single source of the version.
- **Data kept between updates**: the app keeps nothing after it quits (see 002-desktop-app), so an update has no data of its own to migrate.
- **Decoder and encoder**: audio only is decoded and the only thing encoded is Opus ([ADR 0003](../../docs/adr/0003-ffmpeg-for-media-decoding.md), [ADR 0035](../../docs/adr/0035-recordings-are-saved-as-opus-at-48-khz.md)), and the runtime supplies FFmpeg, so the bundle ships none and has no codec to relicense.
- **Network**: installing needs network once, to fetch the runtime. The installed app has none. Building fetches crates; the app never does.
- **Target users**: the cellist is on a GNOME-based Linux desktop where Flatpak is available; the bundle does not install Flatpak itself.
- **Build system**: Cargo stays the compiler, and `Cargo.lock` stays the source of what is built ([ADR 0025](../../docs/adr/0025-one-flatpak-manifest-for-release-and-sandbox-check.md)).
- **Runtime**: GNOME 51, with FFmpeg 8 from the runtime. Moving to another runtime changes the FFmpeg major version and is its own change with its own run of the decode and encode checks.

## Out of scope

- Flathub, a project-hosted Flatpak repository, and any auto-update mechanism.
- Signing of bundles, and bit-identical reproducible bundles.
- Other machine types, other runtimes, macOS and Windows.
- Translations, until the first language exists.
- Hermetic offline builds (vendored crates), until Flathub is wanted.

## Related decisions

- [0003 FFmpeg decodes take media](../../docs/adr/0003-ffmpeg-for-media-decoding.md)
- [0024 UI tests run in a private headless compositor](../../docs/adr/0024-ui-tests-run-in-a-private-headless-compositor.md)
- [0025 One Flatpak manifest serves the release bundle and the sandbox check](../../docs/adr/0025-one-flatpak-manifest-for-release-and-sandbox-check.md), which also records the build system and the build-time tests
- [0026 Release bundles are built natively per machine type and attached by a separate job](../../docs/adr/0026-release-bundles-are-built-natively-and-attached-by-a-separate-job.md)

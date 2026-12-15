# Feature Specification: Delivery

**Feature Branch**: `006-delivery`

**Created**: 2026-12-15

**Status**: Draft

**Input**: User description: "delivery. flatpak bundle as release artifact"

## Overview

Today a cellist can only get Hindsight by building it from source.
This feature gives them a finished file instead: every release of Hindsight comes with a single Flatpak bundle that they download, install and start like any other desktop application, without a toolchain and without installing media libraries.

The bundle carries the desktop app delivered by [002-desktop-app](../002-desktop-app/spec.md), which deferred packaging, desktop entry, icon and app metadata to this feature.
It adds no product behaviour: the app inside the bundle does what the app built from source does, and it keeps everything on the player's machine.

Publishing to an app store (Flathub) is not part of this feature.
The release page is the delivery channel.

## Clarifications

### Session 2026-12-15

- Q: Should the Flatpak bundle contain only the desktop app, or the command-line tool as well? → A: Desktop app only; the command-line tool stays a source-built developer tool.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Install and start Hindsight from a release (Priority: P1)

A cellist who has never built software opens the project's release page, downloads the Flatpak bundle of the latest release, installs it, and starts Hindsight from their application menu.

**Why this priority**: This is the delivery itself.
Without an installable file, nobody but developers can use Hindsight.

**Independent Test**: On a clean machine with Flatpak installed and nothing else from the project, install the bundle from the downloaded file and start the app from its application menu entry.
The main window opens.

**Acceptance Scenarios**:

1. **Given** a release, **When** the player looks at its page, **Then** the Flatpak bundle is listed as a downloadable file next to a checksum for it, with the release version in its name.
2. **Given** a machine with Flatpak and no other Hindsight dependency, **When** the player installs the downloaded bundle, **Then** installation completes without asking them to install anything else by hand, and Hindsight appears in the application menu with its name and icon.
3. **Given** Hindsight is installed from the bundle, **When** the player starts it, **Then** the main window opens, and the app reports the same version as the release.
4. **Given** an older release is installed, **When** the player installs the bundle of a newer release, **Then** it replaces the older one, and the player's data is kept as the app keeps it for any other update.
5. **Given** Hindsight is installed from the bundle, **When** the player removes it with the usual Flatpak uninstall, **Then** the application menu entry disappears and nothing the player owns (their score and recording files) is touched.

---

### User Story 2 - The installed app does real work, in its sandbox (Priority: P1)

The player uses the installed app for the whole workflow: they open a score and add a recording of their playing as a take, and they read the report.
Recordings in the formats the app supports from source (audio files, video files, and the usual browser and phone recording formats) decode in the installed app too.

**Why this priority**: A bundle that starts but cannot read the player's recordings, or cannot reach their files, is not a delivery.
The sandbox is where packaging most easily breaks the product.

**Independent Test**: Install the bundle, then open a fixture score and add one fixture take of each supported media kind through the file chooser.
Each take is analysed and reported as it is in the app built from source.

**Acceptance Scenarios**:

1. **Given** the installed app, **When** the player chooses a score and a recording through the system file chooser, **Then** the app can read exactly those files and the workflow completes as in the app built from source.
2. **Given** the installed app, **When** it is asked to read a file the player has not chosen (for example in their home folder), **Then** it cannot, and no broader file access was granted at install time.
3. **Given** a recording in each media kind the app supports (audio file, video file, a recording with several audio tracks), **When** the player adds it, **Then** it decodes and produces the same report as the app built from source on the same machine class, with the decoder version recorded.
4. **Given** the installed app, **When** it runs, **Then** it has no network access, so no audio, score or practice data can leave the machine.
5. **Given** the installed app, **When** the player plays their cello while the app is open, **Then** the app shows or sounds nothing about the performance, exactly as the app built from source does (silence rule).

---

### User Story 3 - A release produces its bundle without manual work (Priority: P2)

The maintainer publishes a release, and the Flatpak bundle for it appears on the release page, built from the tagged source, with no hand-made files.

**Why this priority**: A delivery that depends on one person's laptop gets forgotten or goes stale.
It matters less than having a bundle at all, so it comes second.

**Independent Test**: Publish a release candidate version.
Its page gets the bundles and checksums for every supported machine type, and each passes the installation check of User Story 1.

**Acceptance Scenarios**:

1. **Given** the maintainer marks a version as a release, **When** the automated release run finishes, **Then** the release page lists one bundle and one checksum per supported machine type (x86_64 and aarch64).
2. **Given** the same tagged source, **When** the release run is repeated, **Then** it produces a bundle of the same version with the same contents (same files, same declared permissions, same app metadata).
3. **Given** a change that breaks the bundle (the app no longer starts, a needed library is missing, a permission is added that was not meant), **When** it is proposed, **Then** the check that builds and smoke-tests the bundle fails before it can be merged, not at release time.
4. **Given** the bundle build fails during a release, **When** the maintainer looks at the release page, **Then** it carries no partial or unverified bundle, and the failure says which step failed.
5. **Given** a bundle was built, **When** the release run finishes, **Then** the bundle has been installed in a clean environment, the app has started and quit normally, and the fixture recordings have decoded in the same runtime, before the bundle is attached to the release.

---

### User Story 4 - The app looks like a proper desktop application (Priority: P3)

In the application menu, in software centres and in the window switcher, Hindsight shows its real name, a recognisable icon, a short summary, a longer description, its licence and its version history.

**Why this priority**: A first impression of "a program with a blank icon" damages trust, but the app works without it.

**Independent Test**: Validate the app metadata with the standard checks, and look at the installed app in the application menu and the window switcher.

**Acceptance Scenarios**:

1. **Given** the installed app, **When** the player looks in the application menu, **Then** it shows the name "Hindsight", the icon, and a category that places it among music applications.
2. **Given** the app's metadata, **When** it is checked with the standard validation tools, **Then** there are no errors, and each release has a dated entry with its notes.
3. **Given** the app is running, **When** the player looks at the window switcher, **Then** the window is shown with the same name and icon as in the menu.
4. **Given** the metadata, **When** a person reads the description, **Then** it states that Hindsight speaks only after the player has played, that everything stays on the machine, and which file formats it takes.

---

### Edge Cases

- A player on a machine type with no bundle (for example 32-bit or another architecture): the release page states which machine types are covered, and the player is not given a bundle that will not run.
- A player downloads the bundle but the download was truncated or corrupted: the published checksum lets them detect it before installing, and the installer refuses a damaged file.
- A player installs the bundle on a system with the system-wide media libraries missing or of another version: the bundle does not rely on any library from the host, so results do not depend on what the host has.
- The version in the bundle name, the app, its metadata and the release disagree: this must be impossible, and the release run stops if it detects it.
- Two releases are installed one after the other, or the same bundle is installed twice: the result is one installed Hindsight at the later version.
- The player starts the app twice: behaviour is the same as for the app built from source.
- A release is published from a tag that was not tested: the bundle is built and smoke-tested from that tag, regardless of earlier runs.
- A media library licence or a codec patent would forbid redistribution: the bundle ships only components that may be redistributed, and it decodes the audio only (as the app does from source).

## Requirements *(mandatory)*

### Functional Requirements

**The bundle**

- **FR-001**: Every release MUST include one installable Flatpak bundle per supported machine type (x86_64 and aarch64), each with a published checksum, and the version in each file name.
- **FR-002**: A bundle MUST install on a machine that has Flatpak and nothing else from the project, with no manual installation of media libraries or toolchains.
- **FR-003**: A bundle MUST contain the desktop app of [002-desktop-app](../002-desktop-app/spec.md) and everything it needs at run time, including the media decoding it needs, so that behaviour does not depend on libraries on the host.
- **FR-004**: The components shipped in a bundle MUST be ones that may be redistributed, and each shipped third-party component and its licence MUST be listed for the player.
- **FR-005**: Installing a bundle of a newer release over an older one MUST replace it, and uninstalling MUST remove the app without touching the player's own score and recording files.

**Sandbox and privacy**

- **FR-006**: The installed app MUST be granted no network access.
- **FR-007**: The installed app MUST be granted no access to the player's files beyond what the player gives it through the system file chooser, and no access to devices (audio capture, cameras) that the app does not use.
  The bundle's declared permissions MUST be written down in one place and checked on every proposed change.
- **FR-008**: The installed app MUST show no real-time feedback during capture or playing, as the app built from source does (constitution Principle I).
  Packaging MUST NOT add any such feature.

**Desktop identity**

- **FR-009**: The installed app MUST have a stable application identifier, an application menu entry with name, icon and music category, and a window that carries the same name and icon.
- **FR-010**: The app MUST ship metadata with a summary, a description that states the silence rule and local-only operation, the licence, screenshots, a project link, and a dated release note for each release, and that metadata MUST pass the standard validation checks without errors.
- **FR-011**: The version shown by the app, by the metadata, in the bundle file name and on the release page MUST be the same.

**Building and checking**

- **FR-012**: Bundles MUST be built by an automated run from the tagged source of a release, with no hand-made input, and the same source MUST produce a bundle with the same contents.
- **FR-013**: Before a bundle is attached to a release, the run MUST install it in a clean environment, start the app, and decode the fixture recordings in the same runtime, and it MUST attach nothing if any step fails.
  The walkthrough through the system file chooser (open a score, add a take, read the report) cannot be driven by automation, so it is a manual check on each release candidate.
- **FR-014**: The same build and smoke test MUST also run on proposed changes that touch the app or its packaging, so that a broken bundle is found before merge.
- **FR-015**: The release page MUST state which machine types are covered and how to install the bundle, in plain words.

### Key Entities *(include if feature involves data)*

- **Release**: A tagged version of Hindsight, with a version number, release notes, and the files attached to it.
- **Bundle**: The single installable file for one release and one machine type. It has a version, a machine type, a checksum and a list of shipped components with licences.
- **App identity**: The identifier, name, icon, category, summary, description, licence and release notes by which the desktop shows the app.
- **Permission set**: The documented list of what the installed app may reach: the display, the graphics device and the file chooser, and nothing else.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A cellist with Flatpak already on their machine goes from the release page to a running Hindsight window in under 5 minutes, with no step beyond download, install and start.
- **SC-002**: 100 % of releases published after this feature lands carry a bundle and checksum for each supported machine type, and every one of them has passed the install, start and fixture-decoding check before publishing, and each release candidate has had the manual file-chooser walkthrough.
- **SC-003**: Every supported media kind in the fixture set yields the same take and report in the installed app as in the app built from source, in 100 % of fixture cases.
- **SC-004**: The installed app can open zero files the player did not choose, and has zero network access, as confirmed by inspecting its declared permissions and by an automated attempt on each build.
- **SC-005**: A broken bundle is caught by the check on a proposed change in 100 % of seeded failures (app does not start, a needed library missing, an unintended permission added), before it reaches a release.
- **SC-006**: Building the same tagged source twice gives bundles that agree on version, file list, permissions and metadata.
- **SC-007**: The metadata passes the standard validation with zero errors on every release.

## Assumptions

- **Silence rule check (Principle I)**: Packaging adds no capture and no playback feature, so it cannot show real-time feedback; FR-008 and User Story 2 scenario 5 keep it that way.
- **What the bundle ships**: only the desktop app of [002-desktop-app](../002-desktop-app/spec.md), as clarified above. No release file carries the command-line tool.
  That app is merged on the main branch.
- **Licence**: the app is licensed under the GNU GPL, version 3 or later, and the bundle carries the licence text.
- **Channel**: a downloadable file on the project's release page. Flathub, a project-hosted repository and any auto-update mechanism are out of scope and may follow as a later feature.
- **Machine types**: x86_64 and aarch64 Linux, the machine types that 002-desktop-app targets. macOS and Windows are not targeted.
- **Signing**: the checksum protects against corruption; cryptographic signing of the bundle is not required for the first delivery. A player who needs stronger assurance can build from source.
- **Release trigger**: a release is a version tag that the maintainer publishes. How versions are numbered is the project's existing choice and is not changed here.
- **Data kept between updates**: the app keeps nothing after it quits (see 002-desktop-app), so an update has no data of its own to migrate.
- **Decoder**: audio only is decoded (ADR 0003), so a decoder build without video codecs is enough, which keeps the redistribution question simple.
- **Target users**: the cellist is on a GNOME-based Linux desktop where Flatpak is available; the feature does not install Flatpak itself.
- **Screenshots and icon**: the project provides the artwork. A first icon and a first set of screenshots are part of this feature's work, and better ones can replace them in a later release without a spec change.

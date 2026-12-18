# Implementation Plan: Delivery

**Branch**: `006-delivery` | **Date**: 2026-12-15 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/006-delivery/spec.md`

## Summary

Every tagged release of Hindsight gets one Flatpak bundle per machine type (x86_64, aarch64) of the desktop app (`hindsight-app`), with a checksum, attached to its release page.
One manifest, one desktop entry, one metainfo file, an icon and a permission list live under `packaging/flatpak/`.
The same manifest builds the bundle on proposed changes, on releases, and for the manual sandbox check, so there is one permission list.
It supersedes the test-only manifest of [ADR 0023](../../docs/adr/0023-sandbox-is-verified-with-a-test-only-flatpak.md).
A reusable workflow builds the bundle (the metadata validation and the media decode check are Meson tests that the build runs), installs the bundle into an empty Flatpak installation, checks the permissions and the sandbox, starts the app under a headless compositor, and (in the release run only) attaches the verified files.
The module builds and installs through Meson (FR-016), which drives Cargo and installs the executable, desktop entry, icons, metainfo and licence texts, so the manifest holds no list of shell commands.
The app crate gets no new behaviour and no new dependency.

## Technical Context

**Language/Version**: Rust (unchanged, pinned by `rust-toolchain.toml` for development; the bundle builds with the SDK's `rust-stable` extension). Packaging glue is POSIX shell and YAML; build tooling is exempt from the compiled-code rule (constitution, Technical Constraints).

**Primary Dependencies**: `flatpak-builder`, the GNOME 51 runtime and SDK (which ship Meson 1.12 and Ninja 1.13), SDK extensions `rust-stable` and `llvm23` (branch 26.08), `appstreamcli` and `desktop-file-validate` for validation, `jq` for the third-party list. None enters the shipped code.

**Storage**: N/A. The app keeps nothing after it quits (spec 002).

**Testing**: the build runs Meson tests (`ninja test`, which `flatpak-builder` runs for a module with `run-tests`): `appstreamcli` and `desktop-file-validate` on the sources, and the engine's media decode tests; shell checks run by CI against the installed bundle (see [quickstart.md](quickstart.md)); the portal file-chooser walkthrough stays manual (see Complexity Tracking).

**Target Platform**: Linux with Flatpak, GNOME desktop, x86_64 and aarch64.

**Project Type**: packaging and release automation for the existing desktop app.

**Performance Goals**: the release page has both bundles within 60 minutes of the tag. The proposed-change check finishes in under 30 minutes with a warm cache.

**Constraints**: no network permission and no filesystem permission in the bundle; no product code change; bundle contents determined by the tagged source and `Cargo.lock`.

**Scale/Scope**: one app, two machine types, one runtime branch.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Rule | Status |
|---|---|
| I. Silence While Playing | Pass. Packaging adds no capture, playback or live display. FR-008 and the spec's User Story 2 scenario 5 keep it so. |
| II. Offline analysis | Not affected. |
| III. Context-aware reference | Not affected. |
| IV. Aggregated reports | Not affected. |
| V. Local-first, private, simple | Pass. The bundle has no network permission and no filesystem permission (the file chooser portal is the only way to a file). The build uses the network to fetch crates, the app never does. No new dependency in shipped code. The simplest design is chosen where two exist: crates are fetched at build time instead of vendored, and one manifest serves tests and release. |
| VI. Provenance and review status | Not affected. |
| Compiled codebase | Pass. Shipped code is the existing native executable. Meson, the shell scripts and the workflows are build and CI tooling. |
| Single full-stack process | Pass. The bundle starts one executable. |
| In-process communication | Pass. Not affected. |
| User-provided scores | Pass. The sandbox gives the app only the files the player chooses. |

Post-design re-check: unchanged. The design adds no data, no process and no permission.

## Project Structure

### Documentation (this feature)

```text
specs/006-delivery/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── release-artifacts.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
packaging/flatpak/
├── io.github.ykgmfq.Hindsight.json          # manifest: one module with "buildsystem": "meson"; replaces the test-only .Devel manifest
├── io.github.ykgmfq.Hindsight.desktop
├── io.github.ykgmfq.Hindsight.metainfo.xml  # one <release> per version, newest first
├── icons/
│   ├── io.github.ykgmfq.Hindsight.svg
│   └── io.github.ykgmfq.Hindsight-symbolic.svg
├── screenshots/                             # referenced by metainfo
└── permissions.expected                     # the one written-down permission set
tools/
├── release-version.sh      # fails unless tag, workspace version and newest metainfo release agree
├── third-party.sh          # crate names, versions and licences from Cargo.lock, for /app/share/licenses
└── check-bundle.sh         # permissions, network, file access, start and quit, run against an installed bundle
.github/workflows/
├── bundle.yml              # reusable: build, validate, install, check; uploads the files as a run artifact
├── release.yml             # on a version tag: calls bundle.yml, then attaches files to the release
└── ci.yml                  # gains a job that calls bundle.yml when `changes` reports code
meson.build                 # repository root: Cargo build target, every install rule of the bundle, and the metadata and decode tests
LICENSE                     # GPL-3.0 text, absent before; the bundle ships it
```

**Structure Decision**: packaging files sit in one top-level directory so that the CI "inert paths" filter and reviewers see them together. The workflows reuse the setup action only for the native checks, since the bundle build runs in the SDK and needs none of its packages.

## Complexity Tracking

| Deviation | Why needed | Simpler alternative rejected because |
|---|---|---|
| The portal file-chooser step of the fixture workflow is manual, not automated (the spec asked for it automated: changed in the spec, see Spec changes below). | A `GtkFileDialog` cannot be driven in CI, and a portal backend plus a driver for it would be a large, brittle fixture ([ADR 0024](../../docs/adr/0024-ui-tests-run-in-a-private-headless-compositor.md) already records this). | An app command-line open path would be product code added for tests, and file associations are a feature of their own. |
| `--share=network` during the build only. | `cargo` fetches crates; the app's runtime permissions stay network-free and the check proves it. | Vendoring (flatpak-cargo-generator) needs a generated 250-crate source list kept in step with `Cargo.lock`. It becomes worth it only for Flathub, which is out of scope. |

## Spec changes made while planning

- FR-013, User Story 3 scenario 5 and SC-002: the automated fixture check is the media decode tests inside the runtime plus install and start; the portal chooser walkthrough is a manual check on each release candidate.
- Key Entities, "Permission set": it lists display, GPU and the file chooser portal, not only the file chooser, because a window needs the first two.
- FR-016 (clarified 2026-12-18): the metadata validation and the decode check are Meson tests, not a script step and a manifest test command. A missing installed file now fails at Meson configuration, which is the `build` step.
- Runtime: GNOME 51 instead of 50, with the 26.08 extensions (research R1). A Meson-compiled workspace was tried and rejected because it needs overlays in third-party crates (research R12); third-party crates stay unmodified and Meson keeps driving Cargo.
- Assumptions: the desktop app is merged on `main`, so the dependency note is satisfied.

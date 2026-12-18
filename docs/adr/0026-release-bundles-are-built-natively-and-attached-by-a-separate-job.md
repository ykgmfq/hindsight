# 0026. Release bundles are built natively per machine type and attached by a separate job

- Status: Accepted
- Date: 2026-12-18
- Feature: 006-delivery

## Context
A release carries one Flatpak bundle for each of x86_64 and aarch64.
The app is a Rust build with generated FFmpeg bindings, so a build is long.
A broken bundle must fail before merge (not at release time), and a failed release must leave no partial or unverified file on the release page.
Attaching files needs write permission on the repository, and the build runs the whole dependency tree.

## Decision
- **Native build**: `bundle.yml` is a reusable workflow with a matrix of two jobs, each on a runner of its own machine type (`ubuntu-26.04` and `ubuntu-26.04-arm`), running `flatpak-builder --arch` natively.
  Each job builds the bundle, installs it into an empty Flatpak installation from the file alone, and runs `tools/check-bundle.sh`.
- **One workflow for both triggers**: the proposed-change check (`ci.yml`, when a change bumps the workspace version) and the release (`release.yml`, on a pushed tag `v*`) call the same workflow, so both machine types are built and checked before the release commit is merged.
- **One required check**: `ci.yml` has a `bundle check` job that passes when the bundle was skipped or built and fails when it failed or was cancelled.
  The ruleset on `main` requires that job, because a skipped reusable-workflow call reports no names for its matrix jobs.
- **Separate attach job**: only the last job of `release.yml`, `publish`, has `contents: write`.
  It does no building. It downloads the files the matrix produced, requires exactly four (a bundle and a checksum per machine type), and creates the release with the notes of the matching metainfo entry.
  Every other job and workflow runs with `contents: read`.
- **Version gate first**: `tools/release-version.sh` fails the release run unless the tag is `v<workspace version>` and the newest metainfo release entry has the same version.

## Alternatives considered
- **QEMU emulation of the second machine type on one runner**: several times slower for a Rust and bindgen build. Kept only as a fallback if no native runner is available.
- **Building only x86_64 on proposed changes**: a break specific to aarch64 would surface at release, which the spec forbids.
- **Building the bundle on every code change**: the original decision. It cost two long builds per proposed change and delayed every merge, and the release commit is the only change that has to ship.
- **Attaching from the build job**: simpler, but write permission would then be present while the whole dependency tree builds.
- **Hermetic vendored builds for the workflow**: see [0025](0025-one-flatpak-manifest-for-release-and-sandbox-check.md); it is the Flathub route and not needed here.

## Consequences
- A failed check on either machine type leaves no release files; the failing step is named in the run.
- Only a version-bumping proposed change pays for two bundle builds, one per machine type.
- A change that breaks the bundle without bumping the version is found at the next version bump, not at its own merge.
- The release page is complete or absent: there is no half-attached state.
- A change of runner labels or of the supported machine types is a change to the matrix in `bundle.yml`, and to the count of four in `release.yml`.

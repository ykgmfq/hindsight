---
description: "Task list for the Flatpak delivery feature"
---

# Tasks: Delivery

**Input**: Design documents from `/specs/006-delivery/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/release-artifacts.md](contracts/release-artifacts.md), [quickstart.md](quickstart.md)

**Tests**: The checks are the deliverable here (`tools/check-bundle.sh`, the version and metadata checks, the workflows), so each story ends with a task that runs them, including seeded failures. No Rust code changes, so no unit tests.

**Organization**: Tasks are grouped by user story. Paths are relative to the repository root. The application id is `io.github.ykgmfq.Hindsight`, and `<id>` below stands for it.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: the user story of the spec

## Phase 1: Setup

- [X] T001 [P] Add `.flatpak-builder/`, `build-dir/`, `repo/` and `*.flatpak` to `.gitignore`, so builder state and bundles are never committed
- [X] T002 [P] Create the directories `packaging/flatpak/icons/` and `packaging/flatpak/screenshots/`

---

## Phase 2: Foundational (blocks every story)

**Purpose**: one manifest that builds the app in the GNOME 50 SDK with the permission list that may not widen.

- [X] T003 Write `packaging/flatpak/<id>.json` starting from `crates/hindsight-app/tests/sandbox/io.github.ykgmfq.Hindsight.Devel.json`: application id `<id>` (so drop the `.Devel` id and the `--own-name` argument), runtime and SDK `org.gnome.Platform` and `org.gnome.Sdk` branch 50, SDK extensions `rust-stable` and `llvm21` (branch 25.08), command `hindsight-app`, the finish arguments `--socket=wayland`, `--socket=fallback-x11`, `--share=ipc`, `--device=dri` and no others, one module that runs `cargo build --release --locked -p hindsight-app` with `--share=network` in its build arguments only, and installs `target/release/hindsight-app` to `/app/bin`. Source is a `dir` source of the repository root skipping `target`, `.git`, `.flatpak-builder`, `build-dir` and `repo` (research R3 and R4)
- [X] T004 [P] Write `packaging/flatpak/permissions.expected` with exactly the `[Context]` section in the "Permission set" of [data-model.md](data-model.md)
- [X] T005 Build the manifest locally with `flatpak-builder --force-clean --user --install build-dir packaging/flatpak/<id>.json`, run `flatpak run <id>`, and confirm the main window opens and that `flatpak info --show-permissions <id>` matches `packaging/flatpak/permissions.expected`

**Checkpoint**: the app builds and runs from the new manifest.

---

## Phase 3: User Story 1 - Install and start Hindsight from a release (Priority: P1)

**Goal**: a cellist downloads one file per machine type, installs it, finds Hindsight in the menu with its icon, starts it, and sees the release version.

**Independent Test**: build a bundle with `tools/build-bundle.sh`, install it into an empty `FLATPAK_USER_DIR`, start the app from its menu entry, open About, and uninstall.

- [X] T006 [P] [US1] Create `tools/third-party.sh`, a POSIX shell script that prints crate name, version and licence for every package in `Cargo.lock` using `cargo metadata --locked --format-version 1` and `jq`, one line each, sorted. It exits non-zero if a package has no licence field (FR-004)
- [X] T007 [P] [US1] Write `packaging/flatpak/<id>.desktop`: `Name=Hindsight`, `Exec=hindsight-app`, `Icon=<id>`, `Type=Application`, `Categories=AudioVideo;Audio;Music;GTK;GNOME;`, `Keywords=cello;practice;intonation;`, `StartupNotify=true`, and a one-line `Comment`. No `MimeType` entry (research R7)
- [X] T008 [P] [US1] Draw `packaging/flatpak/icons/<id>.svg` (full colour, 128x128 viewBox, GNOME icon style) and `packaging/flatpak/icons/<id>-symbolic.svg` (16x16, single colour, symbolic naming). The About dialog already asks for the icon by the application id (`crates/hindsight-app/src/ui/window.rs`)
- [X] T009 [P] [US1] Write the first version of `packaging/flatpak/<id>.metainfo.xml`: `<id>`, `<name>`, `<summary>`, `<project_license>GPL-3.0-or-later</project_license>`, `<metadata_license>CC0-1.0</metadata_license>`, `<launchable type="desktop-id">`, `<provides>` and one `<release version="0.1.0" date="…">` with notes. The newest release version equals `[workspace.package].version` in `Cargo.toml` ([data-model.md](data-model.md), `Release.version`)
- [X] T010 [US1] Extend `packaging/flatpak/<id>.json` to install the desktop entry to `/app/share/applications`, the two icons to `/app/share/icons/hicolor/scalable/apps` and `.../symbolic/apps`, the metainfo to `/app/share/metainfo`, `LICENSE` and the output of `tools/third-party.sh` to `/app/share/licenses/<id>/` (depends on T003, T006 to T009)
- [X] T011 [US1] Write `tools/release-version.sh <tag>`: exits non-zero with a message naming the mismatch unless the tag is `v` plus the workspace version in `Cargo.toml` and the newest `<release>` in `packaging/flatpak/<id>.metainfo.xml` has that version (`Release.tag`, `Release.version` in [data-model.md](data-model.md))
- [X] T012 [US1] Write `tools/build-bundle.sh <arch> <version>`: runs `flatpak-builder --force-clean --run-tests --arch=<arch> --repo=repo build-dir packaging/flatpak/<id>.json`, then `flatpak build-bundle --arch=<arch> --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo repo hindsight-<version>-<arch>.flatpak <id>`, then writes `hindsight-<version>-<arch>.flatpak.sha256` in `sha256sum -c` format. File names follow `Bundle.name` and `Bundle.checksum` in [data-model.md](data-model.md); the runtime hint is research R2
- [X] T013 [US1] Verify by hand, following [quickstart.md](quickstart.md) step 1: build with T012, install into `FLATPAK_USER_DIR=$(mktemp -d)` from the file only, find Hindsight with its icon in the application menu, start it, check About shows the same version as `Cargo.toml`, install a second bundle of a higher version over it (replaced, one installed), uninstall (menu entry gone, a fixture score file untouched). If `org.freedesktop.Platform.codecs-extra` is not pulled in by the install, record that in [research.md](research.md) R1 and add the extension install to the install instructions in T022

**Checkpoint**: a bundle exists that installs and starts on an empty Flatpak installation.

---

## Phase 4: User Story 2 - The installed app does real work, in its sandbox (Priority: P1)

**Goal**: the installed app reads only what the player chooses, has no network, decodes the supported media kinds, and shows nothing live.

**Independent Test**: run `tools/check-bundle.sh` against the installed bundle, then the manual walkthrough.

- [X] T014 [US2] Add a `test-commands` entry to the module in `packaging/flatpak/<id>.json` that runs `cargo test --release --locked -p hindsight-io`, so `flatpak-builder --run-tests` decodes the committed audio and video fixtures with the runtime's FFmpeg (research R6). Confirm it passes in the SDK sandbox, and that the codec versions it records are those of the `codecs-extra` libraries
- [X] T015 [US2] Write `tools/check-bundle.sh <app id>`: against the installed app, (1) compares `flatpak info --show-permissions` with `packaging/flatpak/permissions.expected`; (2) runs `flatpak run --command=sh <id> -c` to check that only the loopback interface exists in `/proc/net/dev`; (3) creates a marker file in the host home and checks it is invisible inside the sandbox; (4) starts a private session bus and headless `mutter` (as in `crates/hindsight-app/tests/support/` and [ADR 0024](../../docs/adr/0024-ui-tests-run-in-a-private-headless-compositor.md)), runs the app, waits up to 20 seconds for it to own the bus name `<id>`, calls the `app.quit` action through `org.gtk.Actions`, and expects exit status 0. Each step prints its name from the `Check result` list in [data-model.md](data-model.md) (`permissions`, `sandbox`, `start`) and the script stops at the first failure
- [X] T016 [P] [US2] Write `crates/hindsight-app/tests/manual/flatpak-bundle.md`: the per-release-candidate walkthrough of [quickstart.md](quickstart.md) step 5 (open a fixture score and add the audio, video and multi-track fixtures through the file chooser, read each report, confirm no filesystem permission and nothing shown or sounded while playing), with a table for the date, version, machine type, tester and result
- [X] T017 [US2] Run `tools/check-bundle.sh <id>` against the bundle installed in T013 and fix what fails. Then seed each failure of [quickstart.md](quickstart.md) step 4 that this script covers (`--share=network` added, `--filesystem=home` added, executable not installed) in the manifest on a scratch branch, and confirm the script fails at the named step each time. Do the walkthrough of T016 once and record the result in that file

**Checkpoint**: the installed bundle is verified for permissions, network, file access, start and decode.

---

## Phase 5: User Story 3 - A release produces its bundle without manual work (Priority: P2)

**Goal**: pushing a version tag attaches verified bundles and checksums for both machine types to a release, and a proposed change that breaks the bundle fails before merge.

**Independent Test**: push a release-candidate tag on a scratch branch or fork and look at the release page; open a pull request with a seeded failure and see the check fail.

- [X] T018 [US3] Write `.github/workflows/bundle.yml`, a reusable workflow (`workflow_call` with an input `version`) with a matrix of the two machine types, each on a runner of its own type (research R5; check the label of the arm64 runner of the Ubuntu image used in `ci.yml`). Each job: checks out; installs `flatpak`, `flatpak-builder`, `appstream`, `desktop-file-utils`, `jq`, `mutter` and a session bus tool; adds Flathub; installs the GNOME 50 platform and SDK and the `rust-stable` and `llvm21` extensions (branch 25.08); runs `tools/build-bundle.sh`; installs the bundle into an empty `FLATPAK_USER_DIR` from the file only; runs `tools/check-bundle.sh <id>`; uploads the bundle and checksum as a run artifact. `permissions: contents: read`. Action versions are pinned by commit hash as in `ci.yml`
- [X] T019 [P] [US3] Write `tools/release-notes.sh <version>`: prints the release page text in plain words: the covered machine types, the install command `flatpak install --user hindsight-<version>-<arch>.flatpak`, a sentence that the first install fetches the GNOME runtime from Flathub, how to check the checksum, and the notes of that version taken from the metainfo (FR-015, [contracts/release-artifacts.md](contracts/release-artifacts.md))
- [X] T020 [US3] Write `.github/workflows/release.yml`: on `push` of tags `v*`, one job runs `tools/release-version.sh "$GITHUB_REF_NAME"`; a second job calls `bundle.yml`; a third job, which needs both and is the only one with `permissions: contents: write`, downloads the artifacts, creates the release with the text from `tools/release-notes.sh`, and uploads exactly the four files of [contracts/release-artifacts.md](contracts/release-artifacts.md). It never runs when an earlier job failed, so nothing is attached on failure (spec User Story 3 scenarios 4 and 5)
- [X] T021 [US3] Add a job to `.github/workflows/ci.yml` that calls `bundle.yml` with `needs: changes` and `if: needs.changes.outputs.code == 'true'`. Check that `packaging/` and `tools/` are not matched by the `INERT` pattern, so a packaging change always builds the bundle (FR-014)

**Checkpoint**: both machine types build, check and publish without hand-made files.

---

## Phase 6: User Story 4 - The app looks like a proper desktop application (Priority: P3)

**Goal**: name, icon, summary, description, licence, screenshots and release notes show in the menu, the window switcher and software centres, and validate.

**Independent Test**: the validators report no error and no warning, and the installed app shows the same name and icon in the menu and the window switcher.

- [X] T023 [P] [US4] Capture two screenshots of the running app (a score with deviation marks, and a take report) at a normal desktop width with the GNOME default style, save as `packaging/flatpak/screenshots/score.png` and `.../report.png`, using fixture data from `crates/hindsight-core/tests/fixtures/` only
- [X] T024 [US4] Complete `packaging/flatpak/<id>.metainfo.xml`: a `<description>` that states that Hindsight speaks only after the player has played, that everything stays on the machine, and that it takes audio and video files and MusicXML scores; `<screenshots>` with the two images of T023, referenced by the raw URL of the tagged file in the repository; `<content_rating type="oars-1.1"/>`; `<url type="homepage">` and `bugtracker`; `<developer>`; `<branding>` colours; `<categories>` equal to those of the desktop entry
- [X] T025 [US4] Add the validation step to `tools/build-bundle.sh` before the build: `appstreamcli validate --no-net --pedantic packaging/flatpak/<id>.metainfo.xml` and `desktop-file-validate packaging/flatpak/<id>.desktop`, exit non-zero on any error or warning, naming the step `metadata` as in the `Check result` list of [data-model.md](data-model.md)
- [X] T026 [US4] Install the final bundle, check the name and icon in the application menu and the window switcher on a real GNOME session, look at the app in GNOME Software if available, and note the result in `crates/hindsight-app/tests/manual/flatpak-bundle.md`. Seed a missing icon and confirm `tools/build-bundle.sh` fails at `metadata`

---

## Phase 7: Polish and cross-cutting

- [X] T027 Write `docs/adr/0025-one-flatpak-manifest-for-release-and-sandbox-check.md` that supersedes [ADR 0023](../../docs/adr/0023-sandbox-is-verified-with-a-test-only-flatpak.md): the single manifest, the real application id, the unchanged permission list, FFmpeg from the runtime, crates fetched at build time, the manual file-chooser step. Set the status of ADR 0023 to "Superseded by 0025"
- [X] T028 Delete `crates/hindsight-app/tests/sandbox/io.github.ykgmfq.Hindsight.Devel.json` and its directory, and replace the sandbox section of `README.md` with the build, install and check commands of [quickstart.md](quickstart.md) pointing at `packaging/flatpak/<id>.json`, plus a download and install section for players. Update the packaging lines of `specs/002-desktop-app/spec.md` that say packaging is a later feature so they point at `specs/006-delivery/spec.md`
- [X] T030 Wrap up the spec as the living spec, as done for the earlier features: set its status and origin, remove the clarification and checklist scaffolding that no longer applies, and run the docs-curator agent over the changed prose, scripts and workflow comments

---

## Phase 8: A Flatpak-supported build system (FR-016)

**Purpose**: replace the `simple` module's command list with Meson, let the build system run the checks it can run itself, and move the runtime to GNOME 51, without changing what the bundle contains. Meson drives Cargo and does not compile the crates itself, because that needs overlays inside third-party crates (decided 2026-12-18, [research.md](research.md) R12). Tasks T001 to T042 name GNOME 50 and `llvm21`, as they were written; T043 moves them to GNOME 51 and `llvm23`. See [research.md](research.md) R1 and R12 and the clarifications of 2026-12-18 in [spec.md](spec.md).

**Independent Test**: build the bundle with `tools/build-bundle.sh`. The installed file list, the permissions and the third-party list are the same as before the change, `tools/check-bundle.sh` passes, the manifest has no `install` commands and no `test-commands`, and `ninja test` in the build reports the `metadata-appstream`, `metadata-desktop` and `decode` tests.

- [X] T031 Settle how the executable reaches the Meson target ([research.md](research.md) R12): `cargo build --artifact-dir` is nightly-only in the SDK's Cargo 1.98.1, so the target builds into a target directory and copies the executable (recorded in R12)
- [X] T032 Write `meson.build` at the repository root with no project `version`: a `custom_target` for the Cargo build, a `custom_target` for `tools/third-party.sh` output, and `install_data` rules for the desktop entry, both icons, the metainfo, `LICENSE` and `crates/hindsight-notation/BRAVURA-OFL.txt`
- [X] T033 Switch the module in `packaging/flatpak/io.github.ykgmfq.Hindsight.json` to `"buildsystem": "meson"` and delete `build-commands`; keep the network build argument, the SDK `build-options`, `run-tests`, `test-commands` and the `dir` source
- [X] T034 Build with `tools/build-bundle.sh x86_64 0.1.0`, install into an empty `FLATPAK_USER_DIR` and run `tools/check-bundle.sh io.github.ykgmfq.Hindsight`: the build output and the installed `/app` file lists (17 files, same modes) and the `third-party.tsv` hash equal those of the command-list build
- [X] T035 Time a cold build and a build after a one-line source change: 4:08 and 3:56, and the second recompiles all 280 crates. The target directory is inside the build directory, which `flatpak-builder` caches only per unchanged module, and the command-list build had the same behaviour. Record the timings and that no fix is needed (the plan's budget is 30 minutes) in [research.md](research.md) R12
- [X] T040 Add the checks to `meson.build` as Meson tests: `test('metadata-appstream', ...)` running `appstreamcli validate --no-net --pedantic` on `packaging/flatpak/io.github.ykgmfq.Hindsight.metainfo.xml`, `test('metadata-desktop', ...)` running `desktop-file-validate` on the desktop entry, and `test('decode', ...)` running `cargo test --release --locked -p hindsight-io` with the same `--manifest-path` and `--target-dir` as the build target. Use `find_program` for the two validators (research R12, R6; FR-016)
- [X] T041 Remove what the tests replace: the `test-commands` entry in `packaging/flatpak/io.github.ykgmfq.Hindsight.json` (keep `"run-tests": true`, which runs `ninja test`), and the `== metadata` step with its icon loop in `tools/build-bundle.sh`; update the header comments of both files to say that Meson tests run the checks (depends on T040)
- [X] T042 Run `tools/build-bundle.sh x86_64 0.1.0` and confirm the log shows the three tests passing under `Running all tests` and the file lists and `third-party.tsv` still equal those of T034 (depends on T041)
- [X] T043 Move the runtime to GNOME 51 ([research.md](research.md) R1): `runtime-version` `51` in `packaging/flatpak/io.github.ykgmfq.Hindsight.json`, the SDK extension `llvm21` replaced by `llvm23` (`LIBCLANG_PATH` and the clang include path with it, and the extension branch 26.08 is the one the SDK declares), the SDK install step of `.github/workflows/bundle.yml`, and the runtime and extension names in the `README.md` build section
- [X] T044 Build with `tools/build-bundle.sh x86_64 0.1.0` on GNOME 51 (needs `org.gnome.Sdk//51`, `rust-stable//26.08` and `llvm23//26.08` installed) and confirm the three Meson tests pass: done, `metadata-desktop`, `metadata-appstream` and `decode` OK, and the runtime's `libavcodec` is 62 (FFmpeg 8)
- [X] T045 Try Meson's own Rust support (`rust.workspace()`, Meson 1.12.1 in the GNOME 51 SDK) in a scratch copy and record the result: 108 of 114 targets compiled unchanged, six need overlays or patches inside third-party crates, so it is not adopted. Recorded in [research.md](research.md) R12 and in ADR 0025
- [ ] T046 Install the GNOME 51 bundle of T044 into an empty `FLATPAK_USER_DIR` from the file only, run `tools/check-bundle.sh io.github.ykgmfq.Hindsight`, and compare the installed file list, the modes and `third-party.tsv` with those of T034 (17 files). If the install does not pull in `org.freedesktop.Platform.codecs-extra//26.08-extra`, record that in [research.md](research.md) R1 and add the extension install to the install instructions of the release notes (`tools/release-notes.sh`). Re-run the manual walkthrough `crates/hindsight-app/tests/manual/flatpak-bundle.md` once on the 51 bundle and add its row (depends on T044)
- [ ] T036 Seed one failure per kind on a scratch copy of the manifest or `meson.build`, restoring the files after each, and confirm the run stops at the step that [spec.md](spec.md) names. Build each seed in the normal environment with `tools/build-bundle.sh <arch> 0.0.0` in a copy of the repository on a disk with room, and set `FLATPAK_USER_DIR` to an empty directory only for the install of the bundle and for `tools/check-bundle.sh`, because the SDK extensions are installed per user and an empty user directory hides them from the build. Stop at the step that [spec.md](spec.md) names: the desktop file missing from `install_data` (`build`, at Meson configuration), an invalid metainfo (`metadata-appstream`), a failing fixture decode (`decode`), the executable not installed (`start`), and `--share=network` added (`permissions`). If a missing `install_data` entry for a file that exists is not caught, add an assertion to `tools/check-bundle.sh` that the desktop entry, both icons and the metainfo are exported (depends on T042 and T046)
- [ ] T037 [P] Document it: `README.md` says that the Flatpak bundle builds with Meson and development still uses `cargo` (done); ADR 0025 records the Meson tests as the place for the metadata and decode checks and why (the ADR's build-system bullet and the CMake, Autotools and Meson-native-Rust alternatives are done); check the workflow comments in `.github/workflows/bundle.yml` and the README's `tools/build-bundle.sh` line for words that still say the script validates
- [ ] T038 Run `cargo fmt --all --check`, `cargo clippy --workspace -- -D warnings` and `cargo test --workspace` in the devcontainer image built from `.devcontainer/Dockerfile` (the host lacks GTK 4 headers), with the target directory on a disk with room (`/tmp` is too small), and confirm the workspace is unchanged by `meson.build`
- [ ] T039 Wrap up again with the `speckit-wrapup-finish` skill: fold the 2026-12-18 clarifications, FR-016, the GNOME 51 runtime and the Meson-drives-Cargo decision into the living spec (the `## Clarifications` section goes), keep ADR 0025 and ADR 0026 consistent with the result, and run the docs-curator agent over the changed prose

---

## Dependencies and order

- Setup (T001, T002) first. Foundational (T003 to T005) blocks everything: T005 needs T003 and T004.
- US1 needs the foundation. T010 needs T003 and T006 to T009. T012 needs T010. T013 needs T011 and T012.
- US2 needs US1's installed bundle for T017. T014 and T015 only need T003 and the T005 build, so they can start earlier.
- US3 needs T011, T012 and T015. US3 can start once US1 and US2's scripts exist.
- US4's T024 and T025 need T009. T026 needs a bundle with them.
- Polish after the stories it documents. T028 needs T022, since the old manifest is the fallback until CI is proven.
- Phase 8 follows Polish. T031 to T035 and T040 to T045 are done. T046 needs T044, T036 needs T042 and T046. T037 can start once T041 exists. T038 needs T033 and runs on GNOME 51, and T039 comes last.

## Parallel examples

- After T005: T006, T007, T008 and T009 touch four different files.
- T037 (documents) beside T035 and T036, and T038 beside T034 once T033 is done.
- T014 and T016 can run beside T012, and T019 beside T018.
- T023 (screenshots) can run any time after T005.

## Implementation strategy

- **MVP**: Setup, Foundational, User Story 1 and User Story 2 give a bundle that installs, starts and is verified by hand and by `tools/check-bundle.sh`. That already lets a person publish the first release by hand, but it fails FR-012 and FR-013 until US3.
- **Then**: US3 (automation), which is the delivery promise. US4 can be done in parallel with US3 and must finish before the first public release for a clean store entry.
- **Before the first tag**: T026, T017's walkthrough, and T022's tag run on a scratch repository.
- **Build system**: Phase 8 changes how the module builds, not what it ships. Do it on this branch before the pre-release, so the first tag is built the way the spec now requires.

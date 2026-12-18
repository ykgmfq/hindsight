# Research: Delivery

All findings marked "checked" were observed on this machine on 2026-12-15 with the installed GNOME 50 runtime and the test-only `Devel` build of the app. R1 and R12 were re-checked on GNOME 51 on 2026-12-18.

## R1. Which runtime and which FFmpeg

- **Decision**: build and run on `org.gnome.Platform//51` and `org.gnome.Sdk//51` (moved from 50 on 2026-12-18, as the newest). Take FFmpeg from the runtime, not from the bundle. The SDK extensions are `rust-stable` and `llvm23` on branch 26.08.
- **Checked**: the installed app resolves `libavformat.so.61`, `libavcodec.so.61`, `libavutil.so.59` and `libswresample.so.5` from `/usr/lib/x86_64-linux-gnu/codecs-extra/lib/`, which is the `org.freedesktop.Platform.codecs-extra` extension (branch `25.08-extra`) that the runtime mounts.
  The runtime also holds the base `libavcodec.so.61`, but the extension wins on the loader path, and ADR 0023 says the AAC and H.264 fixtures need it.
- **Checked**: the extension is declared in the runtime metadata without `no-autodownload`, so installing an app that uses the runtime pulls it in.
- **Rationale**: the bundle then ships no FFmpeg, so there is nothing to relicense or patch-audit (ADR 0003 deferred "bundling a static FFmpeg" to packaging; this settles it by not bundling). The app decodes audio only.
- **Alternatives**: a bundled LGPL FFmpeg module with demuxers and decoders only (ADR 0023's fallback) costs a long extra build per machine type and a version to track. Choose it only if a later runtime drops the decoders the fixtures use.
- **Confirmed in implementation**: installing the single-file bundle into an empty user and system installation (`FLATPAK_USER_DIR` and `FLATPAK_SYSTEM_DIR` pointing at empty directories) fetched the runtime, `org.freedesktop.Platform.codecs-extra//25.08-extra` and the GL and VAAPI extensions from Flathub without a manual step, so the install instructions need no extra command.
- **Checked on GNOME 51 (2026-12-18)**: the runtime and the `codecs-extra` extension (branch `26.08-extra`) hold `libavcodec.so.62`, which is FFmpeg 8, inside the 6 to 8 range of ADR 0003. The bundle built on the 51 SDK with `llvm23` ran its three Meson tests, `metadata-desktop`, `metadata-appstream` and `decode`, all OK (decode 62 s).
- **Confirmed on GNOME 51 (2026-12-18)**: installing the GNOME 51 bundle from the file into an empty user and system installation fetched the runtime, `org.freedesktop.Platform.codecs-extra//26.08-extra` and the GL and VAAPI extensions from Flathub without a manual step, so the install instructions and `tools/release-notes.sh` need no extension step. The installed file list is the 17 files of the command-list build with the same modes, and `third-party.tsv` is byte-identical to the output of `tools/third-party.sh` (254 lines). `tools/check-bundle.sh` passed `permissions`, `sandbox` and `start`.
  The library names and the extension branch in the paragraphs above are those of GNOME 50 and stay as the record of the first run; the decode check is re-run on every runtime change.

## R2. How a single-file bundle gets its runtime

- **Decision**: build the bundle with `--runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo`.
- **Rationale**: a bundle holds only the app. Without the runtime repository hint, `flatpak install --bundle` fails on a machine without Flathub configured, which would break the "nothing else by hand" promise (FR-002). With it, Flatpak offers to add the remote and fetch the runtime.
- **Consequence**: installation needs network once, for the runtime. The release page says so. The installed app still has none.

## R3. Build offline or with network

- **Decision**: build with `cargo build --release --locked` and `--share=network` in the module's build arguments, as the test-only manifest does today.
- **Rationale**: `--locked` makes `Cargo.lock` the source of what is built. The app has 254 locked packages in the workspace, and a generated vendoring list would have to be regenerated and reviewed on each lock change (renovate does lockfile maintenance weekly).
- **Alternatives**: `flatpak-cargo-generator` for a hermetic build. It is the route to Flathub and can be added then without changing the permission list.

## R4. One manifest, not two

- **Decision**: the release manifest also serves the sandbox check. It uses the real application id, so the `--own-name` workaround and the `.Devel` id of ADR 0023 disappear. The source is the checked-out tree (`dir` source), so the same file builds a tag, a proposed change and a local working copy.
- **Rationale**: one permission list cannot drift from itself. ADR 0023 says packaging "starts from this manifest's permission list and must not widen it": the list is copied unchanged (Wayland, fallback X11, IPC, DRI) and written to `permissions.expected`.
- **Consequence**: a new ADR supersedes 0023, and the README's sandbox section points at the new manifest.

## R5. Native build per machine type

- **Decision**: a matrix of two jobs, each on a runner of that machine type, with `flatpak-builder --arch`.
- **Checked**: the repository is public, so GitHub-hosted arm64 runners are available to it. The CI uses `ubuntu-26.04`, and the arm runner of the same image is the expected counterpart (confirm the label when writing the workflow).
- **Alternatives**: QEMU emulation on one runner, which is several times slower for a Rust and bindgen build. Keep it only as a fallback.

## R6. What the automated check can prove, and what stays manual

- **Automated (in CI, against the installed bundle)**:
  - install into an empty `FLATPAK_USER_DIR` from the file, with no other remote set up by hand;
  - `flatpak info --show-permissions` equals `permissions.expected`;
  - inside the sandbox, only the loopback interface exists, and a marker file in the host home is invisible;
  - the app starts under a private session bus and headless `mutter` ([ADR 0024](../../docs/adr/0024-ui-tests-run-in-a-private-headless-compositor.md)), owns its bus name, and exits with status 0 on the `app.quit` action;
  - the version the app reports, the file name, the metainfo and the tag agree.
- **Automated (in the SDK build, as Meson tests that `flatpak-builder` runs with the module's `"run-tests": true`, see R12; flatpak-builder 1.4 has no `--run-tests` option)**: a `decode` test that runs `cargo test --release --locked -p hindsight-io`, which decodes the committed audio and video fixtures with the runtime's FFmpeg. This is the decode check in the real library set without adding a command to the app.
  - **Found**: the runtime's libavcodec 61.19 reports an MP3 container duration of 2.0376 s where the golden, recorded with libavcodec 63.24, has 2.0 s. `golden_split.rs` already compared without decoder numerics for another decoder version, and now leaves out `media.duration_seconds` there too. Nothing else differed.
- **Manual, per release candidate**: the portal file-chooser walkthrough (open a fixture score, add a fixture take, read the report). ADR 0023 already records that this step needs a person at the window.
- **Rejected**: an "open this file" command-line path, or a hidden self-test switch, in the app. Either is product code that exists only for the check.

## R7. Metadata, icon, licences

- **Decision**: one `.desktop` file (categories `AudioVideo;Audio;Music;`, keywords for practice and intonation), one AppStream metainfo file with `OARS 1.1` content rating, `project_license` `GPL-3.0-or-later`, `metadata_license` `CC0-1.0`, release entries by hand-written notes, a full-colour icon and a symbolic icon. The About dialog already asks for the icon by the application id, so installing it in the icon theme under that name is all it needs.
- **Decision**: the project is licensed `GPL-3.0-or-later`, set once in the workspace `Cargo.toml` and inherited by every crate, with the GNU GPL v3 text in `LICENSE`.
  The repository had no licence file before, and the crates declared `MIT OR Apache-2.0`.
  The Bravura glyph data in `hindsight-notation` stays under its own SIL OFL 1.1 text.
- **Third-party list (FR-004)**: `tools/third-party.sh` writes crate, version and licence from `cargo metadata --locked` with `jq`, and the manifest installs it with the licence texts under `/app/share/licenses/io.github.ykgmfq.Hindsight/`. The runtime and the codecs extension are not shipped, so they are named on the release page, not listed as contents.
- **Screenshots**: metainfo needs image URLs. They point at the files in the repository at the tagged version, and the validation runs offline (`appstreamcli validate --no-net`) so a missing remote file does not fail the build.

## R8. Version agreement

- **Decision**: the workspace version in `Cargo.toml` is the single source. The About dialog already shows it. `tools/release-version.sh` fails the release run unless the tag is `v<workspace version>` and the newest `<release>` entry of the metainfo has the same version. The bundle file names are built from the checked version.
- **Rationale**: FR-011 with the fewest places to edit by hand (the metainfo entry and the version bump).

## R9. Release trigger and attachment

- **Decision**: the workflow starts on a pushed tag `v*`, builds and checks both machine types, and only then a separate job with write permission creates the release (or adds to an existing one) and uploads the bundles and checksums.
- **Rationale**: the job that holds `contents: write` does no building, and a failed check leaves no partial release (FR-013, scenario 4). Existing workflows set `permissions: contents: read` at the top, and the new ones follow it.
- **Alternatives**: attaching from the build job (simpler, but then write permission is present while building untrusted-by-comparison code).

## R10. Pull-request check cost

- **Decision**: the proposed-change job builds both machine types when `changes` reports code, and runs the same checks as a release except the attachment.
- **Rationale**: a break specific to aarch64 would otherwise surface only at release (SC-005). Cost is bounded by caching the SDK build directory with `flatpak-builder`'s state keyed on `Cargo.lock` and the manifest.
- **Alternative**: x86_64 only on proposed changes. Rejected because of SC-005.

## R11. Translations

- **Checked**: `po/LINGUAS` is empty, so no `.mo` file exists and the bundle ships English only (spec 002). `i18n::init` reads `HINDSIGHT_LOCALEDIR` when set.
- **Decision**: ship nothing for translations now. When the first language arrives, install the `.mo` files under `/app/share/locale` and set that variable in the manifest's `finish-args`. Not done now because it is unused.

## R12. A Flatpak-supported build system instead of a command list (FR-016)

- **Decision**: the module uses `"buildsystem": "meson"`. A `meson.build` at the repository root holds one build target that runs `cargo build --release --locked -p hindsight-app`, and the install rules for the executable, the desktop entry, both icons, the metainfo, the licence texts and the generated third-party list. The manifest keeps the network build argument and the SDK environment (`CARGO_HOME`, `LIBCLANG_PATH`, the clang include path) and loses every `install -Dm…` line.
- **Checked**: the GNOME 51 SDK ships Meson 1.12.1 and Ninja 1.13.2 (the GNOME 50 SDK had 1.9.2), with `msgfmt`, `appstreamcli` and `desktop-file-validate`, so nothing is fetched to use it.
- **Rationale**: Meson is the build system that GNOME Rust apps use, and Flatpak builds it natively (configure, compile, install into `/app`). Install locations stay declarative and move out of the manifest, so the manifest, a local `meson install` and the bundle agree on what is installed. Cargo stays the compiler driver and `Cargo.lock` stays the source of what is built, so `cargo build` and `cargo test` keep working unchanged outside Flatpak.
- **Alternatives**: CMake with Ninja (same shape, less used for GNOME apps and for Rust); Autotools (a `configure` and `make` step for a Cargo project, more files for no gain);
  **Meson's own Rust support, rejected after a spike (2026-12-18)**. `rust.workspace()` needs Meson 1.11 (`extra_members` 1.12) and the GNOME 51 SDK has 1.12.1, so it can be tried. On a scratch copy, with the five members declared in dependency order, `meson setup` fetched every crate of `Cargo.lock` itself and `ninja -k 0` compiled 108 of 114 targets unchanged (gtk4, libadwaita, glib and the other `-sys` crates included). Six failed because Meson does not run `build.rs`:
  `serde_core` and `ffmpeg-sys-next` (generated `OUT_DIR` files, the latter bindgen output), `rustix` (`cfg` flags that choose the Linux backend), and `zip`, `serde_derive` and `thiserror-impl` (`CARGO_PKG_VERSION*` read with `env!`; Meson sets those variables for converted build scripts only). Meson documents that a `build.rs` "needs to be converted manually", and its Cargo support is marked experimental.
  Fixing the six means an overlay or a source patch for each third-party crate, which the project does not do: third-party crates are built exactly as published. The `[profile]` settings are also ignored by Meson (the DSP tests' `opt-level = 2`). So Cargo stays the compiler; Meson drives it. Revisit when Meson runs build scripts or the crates in question need none.
- **Design**:
  - The Cargo target is a `custom_target` with `build_by_default: true`, `console: true` and the build directory as `CARGO_TARGET_DIR`, installed to `bindir`. It needs one copy of the produced executable into the target's output; the GNOME Rust templates do it in the same command. `cargo build --artifact-dir` is nightly-only in the SDK's Rust 1.98.1 (checked: "the `--artifact-dir` flag is unstable"), so the target runs `cargo build --target-dir <private dir>` and copies the executable into its output.
  - The third-party list is a second `custom_target` that runs `tools/third-party.sh`, installed under the licence directory, so the script stays and the manifest line goes.
  - Checks are Meson `test()` entries (clarified 2026-12-18), which `flatpak-builder` runs as `ninja test` after the install when the module sets `run-tests` (checked: the build log shows `Running all tests` and, with none defined, `No tests defined`). `decode` runs `cargo test --release --locked -p hindsight-io`; `metadata-appstream` runs `appstreamcli validate --no-net --pedantic` on the metainfo; `metadata-desktop` runs `desktop-file-validate` on the desktop entry. Both validators are in the SDK (checked). The module then has no `test-commands`, and `tools/build-bundle.sh` no longer validates.
  - A missing icon, desktop entry or metainfo needs no test: `install_data` fails when Meson configures, so the build stops at `build`, before the compile. The old script check for icons goes.
  - Cost: a metadata error now surfaces after the compile (about 4 minutes) instead of before it. Accepted.
  - The project version is not duplicated into `meson.build` (the `version` argument is left out), so `Cargo.toml` stays the only place to bump (R8).
- **Consequences**: the `build` step name in the check table now means a Meson build; `tools/release-version.sh` does not change and `tools/build-bundle.sh` loses its validation; the README's build instructions keep `cargo` for development and mention Meson only for the bundle.
- **Measured (2026-12-18)**: a cold bundle build takes 4:08 and a build after a one-line source change 3:56, and both compile all 280 crates, so nothing is reused between runs. `flatpak-builder` caches a module only while its sources are unchanged, and the command-list build behaved the same. No fix: it is far inside the 30-minute budget of the plan, and a target directory outside the build directory would need a host mount that the sandbox does not give.

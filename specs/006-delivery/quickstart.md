# Quickstart: Delivery

Runnable checks that show the feature works.
Commands that are only named here are written in the tasks; this file says what each must show.

## Prerequisites

`flatpak`, `flatpak-builder`, `appstreamcli`, `desktop-file-validate`, `jq`, `mutter` and a D-Bus session tool on the machine; the GNOME 50 platform and SDK, and the `rust-stable` and `llvm21` SDK extensions (branch 25.08), as in the README's sandbox section.

## 1. Build and install from the file (User Stories 1 and 3)

```sh
flatpak-builder --force-clean --arch=<arch> --repo=repo build-dir packaging/flatpak/io.github.ykgmfq.Hindsight.json
flatpak build-bundle --arch=<arch> --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
  repo hindsight-<version>-<arch>.flatpak io.github.ykgmfq.Hindsight
FLATPAK_USER_DIR=$(mktemp -d) flatpak install --user -y hindsight-<version>-<arch>.flatpak
```

Expected: the module builds and installs through Meson (the manifest has no `install` command list); the build's Meson tests pass (the manifest sets `run-tests`): the metadata validators and the decode test; the install completes with no manual step beyond the command; the app is listed with the name Hindsight and its icon.

## 2. Checks against the installed app (User Story 2)

`tools/check-bundle.sh` runs against that user installation. Expected:

- the permissions equal `packaging/flatpak/permissions.expected`;
- inside the sandbox only the loopback interface exists, and a marker file in the host's home is not visible;
- under a private session bus and headless `mutter`, the app owns `io.github.ykgmfq.Hindsight` within 20 seconds, and exits with status 0 when asked to quit.

## 3. Metadata and version (User Story 4)

The metadata checks are the Meson tests `metadata-appstream` and `metadata-desktop` of step 1. To run them on their own, inside the SDK build directory: `flatpak-builder --run build-dir packaging/flatpak/io.github.ykgmfq.Hindsight.json appstreamcli validate --no-net --pedantic /app/share/metainfo/io.github.ykgmfq.Hindsight.metainfo.xml`.

```sh
tools/release-version.sh v<version>
```

Expected: no errors; the version script exits 0, and exits non-zero when the tag, `Cargo.toml` or the newest release entry differ.

## 4. A broken bundle is caught (SC-005)

Seed each failure on a scratch branch and expect the proposed-change check to fail at the named step:

| Seeded change | Expected failing step |
|---|---|
| Remove the executable from the `meson.build` install rules | `start` |
| Add `--share=network` to the finish arguments | `permissions` |
| Add `--filesystem=home` | `permissions` |
| Bump the workspace version without a metainfo entry | `version` |
| Drop the icon file | `build` (Meson fails to configure) |
| Make the metainfo invalid (for example an unknown tag) | `metadata` |

## 5. Manual, per release candidate

On a machine with a real desktop session, install the candidate's bundle, then through the file chooser open a fixture score and add the audio, video and multi-track fixture takes from `crates/hindsight-io/tests/fixtures/media/`.
Expected: each take is analysed and reported as in the app built from source, and `flatpak info --show-permissions` lists no filesystem access.
Record the result in `crates/hindsight-app/tests/manual/`.

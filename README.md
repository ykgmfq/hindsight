# Hindsight

A cello practice companion that only speaks **after** you play.

No live cursor, tuner or colored notes while you play: real-time feedback undermines play-by-ear skill.
Record a take, then get a report.

## Status

Early development.
The headless backend ([spec](specs/001-headless-backend/spec.md)) is a Rust engine library (`hindsight-core`) and a CLI (`hindsight-cli`).
The engine reads audio through the source trait of `hindsight-audio`, and `hindsight-io` provides the FFmpeg file source and the capture interface ([spec](specs/005-io-module/spec.md), [ADR 0015](docs/adr/0015-audio-source-seam-and-io-crate.md)).
The notation renderer ([spec](specs/004-notation-renderer/spec.md), [ADR 0013](docs/adr/0013-native-notation-renderer.md)) is a GTK-free library (`hindsight-notation`) that lays out the written score and the deviation marks for the GUI to paint.
The desktop app ([spec](specs/002-desktop-app/spec.md), [ADR 0020](docs/adr/0020-gtk4-libadwaita-gui.md)) is a GNOME app (`hindsight-app`, GTK 4 and libadwaita) that embeds the same libraries in one process.
Everything stays on your machine.

## Install

Each release page has one Flatpak bundle per machine type (`x86_64` and `aarch64`) and a checksum file.
Download the one for your machine, then:

```sh
sha256sum -c hindsight-<version>-<arch>.flatpak.sha256
flatpak install --user hindsight-<version>-<arch>.flatpak
flatpak run io.github.ykgmfq.Hindsight
```

The first install fetches the GNOME runtime from Flathub.
The installed app has no network access and reads only the files you choose.

## Build and test

The devcontainer in `.devcontainer` provides all prerequisites.
Otherwise, on Fedora Atomic, install them inside a toolbox or with Homebrew:

| Need | Why | Install |
|---|---|---|
| Rust stable, the version pinned in `rust-toolchain.toml` | Build | `brew install rustup && rustup-init`, or the installer from rustup.rs (`rustup` installs the pinned version on first use) |
| FFmpeg 6 to 8 shared libraries and headers (libavformat, libavcodec, libavutil, libswresample) | Decoding take media in `hindsight-io` and the CLI only ([ADR 0003](docs/adr/0003-ffmpeg-for-media-decoding.md), [ADR 0015](docs/adr/0015-audio-source-seam-and-io-crate.md)) | `brew install ffmpeg`, or in a toolbox: `sudo dnf install ffmpeg-free-devel` |
| GTK 4.16 or newer and libadwaita 1.6 or newer (development packages), gettext, `mutter` | The desktop app (`hindsight-app`) and its UI tests ([ADR 0020](docs/adr/0020-gtk4-libadwaita-gui.md), [ADR 0024](docs/adr/0024-ui-tests-run-in-a-private-headless-compositor.md)) | in a toolbox: `sudo dnf install gtk4-devel libadwaita-devel gettext mutter` |
| clang / libclang and pkg-config | `ffmpeg-next` generates its bindings at build time (`hindsight-io` and the CLI only) | `brew install llvm pkg-config`, or `sudo dnf install clang pkgconf-pkg-config` |

The engine (`hindsight-core`), `hindsight-audio` and `hindsight-notation` build and test without FFmpeg, libclang and pkg-config:
`cargo test -p hindsight-audio -p hindsight-core -p hindsight-notation`.

```sh
pkg-config --modversion libavformat libavcodec libswresample
cargo build --workspace --release
cargo test --workspace                                         # unit, integration, contract, CLI
cargo test -p hindsight-core --release -- --ignored perf       # timing checks of import and analysis
cargo test -p hindsight-io --release --test perf -- --ignored  # attach and analysis of a five-minute take through FFmpeg
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

### Desktop app

```sh
cargo run --release -p hindsight-app                 # start the app
cargo test -p hindsight-app                          # present logic, marks, gate, dependency audit
cargo test -p hindsight-app --test ui                # widget tests; starts its own headless mutter
cargo test -p hindsight-app --test ui -- pseudo      # every visible label goes through translation
tools/update-pot.sh                                  # regenerate po/hindsight-app.pot
```

The manual checks (GNOME HIG review, Orca on the Notes table, note-deviation usability test) are in `crates/hindsight-app/tests/manual/hig-review.md`.
### Flatpak bundle

`packaging/flatpak/io.github.ykgmfq.Hindsight.json` builds the shipped bundle and is also the sandbox check: the installed app gets display, GPU and IPC access, no network and no filesystem access, and reads files only through the file chooser portal ([ADR 0025](docs/adr/0025-one-flatpak-manifest-for-release-and-sandbox-check.md), [spec](specs/006-delivery/spec.md)).

```sh
tools/build-bundle.sh x86_64 0.1.0                 # validate metadata, build, run the decode tests, write the bundle and its checksum
FLATPAK_USER_DIR=$(mktemp -d) flatpak install --user -y hindsight-0.1.0-x86_64.flatpak
FLATPAK_USER_DIR=<the same directory> tools/check-bundle.sh io.github.ykgmfq.Hindsight   # permissions, sandbox, start and quit
tools/release-version.sh v0.1.0                    # tag, Cargo.toml and metainfo agree
```

The bundle builds with Meson (`meson.build`), which runs Cargo and installs every file; development still uses `cargo` directly.
It needs `flatpak`, `flatpak-builder` 1.4 or newer, `appstreamcli`, `desktop-file-validate`, `jq`, `mutter` and `gdbus`, the Flatpak runtimes `org.gnome.Sdk//50` and `org.gnome.Platform//50`, and the `rust-stable` and `llvm21` SDK extensions (branch 25.08).
The check runs in its own session bus and compositor and leaves the desktop session alone.
The file chooser walkthrough is manual: `crates/hindsight-app/tests/manual/flatpak-bundle.md`.

### Notation renderer

```sh
cargo test -p hindsight-notation                                  # goldens, property tests over every fixture
cargo test -p hindsight-notation --release -- --ignored perf      # layout and mark timing
HINDSIGHT_BLESS=1 cargo test -p hindsight-notation                # rewrite goldens after an intended drawing change
git diff --stat crates/hindsight-notation/tests/golden            # review: only the intended goldens differ
```

Open changed `.svg` goldens in a browser before committing.
Re-blessing needs a cellist review: see `crates/hindsight-notation/tests/manual/cellist-review.md`.
Fixtures and the glyph table are regenerated only when they change; see `crates/hindsight-notation/tests/fixtures/scores/README.md` and the header of `crates/hindsight-notation/tools/extract_glyphs.py`.

## CLI usage

The `hindsight` binary is a thin layer over the engine.
Each invocation runs one whole workflow and prints one JSON document to stdout.

```sh
B=target/release/hindsight
F=crates/hindsight-core/tests/fixtures
M=crates/hindsight-io/tests/fixtures/media

$B info --pretty                                      # versions and reference
$B score $F/scores/scale_g_major.musicxml --pretty    # import only: structure, status, consistency
$B score $F/scores/scale_g_major.musicxml --notation --pretty   # also the written notation, as {score, notation}
$B run --score $F/scores/scale_g_major.musicxml --provenance hand_authored \
       --take $M/scale_g_major.m4a --take $M/scale_g_major_restart.webm \
       --pretty > run.json                            # one report per take, plus an aggregate
```

Flags, exit codes and OMR sidecars are described in the engine API and CLI contract (see below).

The committed media fixtures are described in `crates/hindsight-io/tests/fixtures/media/README.md`.

Further reading: [living spec of the engine](specs/001-headless-backend/spec.md), [living spec of the desktop app](specs/002-desktop-app/spec.md), [engine API and CLI contract](specs/001-headless-backend/contracts/engine-api.md), [architecture decisions](docs/adr/), [constitution](.specify/memory/constitution.md).

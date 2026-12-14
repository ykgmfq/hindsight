# Hindsight

A cello practice companion that only speaks **after** you play.

No live cursor, tuner or colored notes while you play: real-time feedback undermines play-by-ear skill.
Record a take, then get a report.

## Status

Early development.
The headless backend ([spec](specs/001-headless-backend/spec.md)) is a Rust engine library (`hindsight-core`) and a CLI (`hindsight-cli`).
The engine reads audio through the source trait of `hindsight-audio`, and `hindsight-io` provides the FFmpeg file source and the capture interface ([spec](specs/005-io-module/spec.md), [ADR 0015](docs/adr/0015-audio-source-seam-and-io-crate.md)).
The notation renderer ([spec](specs/004-notation-renderer/spec.md), [ADR 0013](docs/adr/0013-native-notation-renderer.md)) is a GTK-free library (`hindsight-notation`) that lays out the written score and the deviation marks for the GUI to paint.
The GUI comes later and will embed the same library in the same process.
Everything stays on your machine.

## Build and test

The devcontainer in `.devcontainer` provides all prerequisites.
Otherwise, on Fedora Atomic, install them inside a toolbox or with Homebrew:

| Need | Why | Install |
|---|---|---|
| Rust stable, the version pinned in `rust-toolchain.toml` | Build | `brew install rustup && rustup-init`, or the installer from rustup.rs (`rustup` installs the pinned version on first use) |
| FFmpeg 6 to 8 shared libraries and headers (libavformat, libavcodec, libavutil, libswresample) | Decoding take media in `hindsight-io` and the CLI only ([ADR 0003](docs/adr/0003-ffmpeg-for-media-decoding.md), [ADR 0015](docs/adr/0015-audio-source-seam-and-io-crate.md)) | `brew install ffmpeg`, or in a toolbox: `sudo dnf install ffmpeg-free-devel` |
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

Further reading: [living spec](specs/001-headless-backend/spec.md), [engine API and CLI contract](specs/001-headless-backend/contracts/engine-api.md), [architecture decisions](docs/adr/), [constitution](.specify/memory/constitution.md).

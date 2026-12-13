# Hindsight

A cello practice companion that only speaks **after** you play.

No live cursor, tuner or colored notes while you play: real-time feedback
undermines play-by-ear skill. Record a take, then get a report.

## Status

Early development. The headless backend ([spec](specs/001-headless-backend/spec.md)) is delivered:
a Rust engine library (`hindsight-core`) and a CLI (`hindsight-cli`). The GUI comes later and will
embed the same library in the same process. Everything stays on your machine.

## Build and test

Prerequisites (on Fedora Atomic, install inside a toolbox or with Homebrew):

| Need | Why | Install |
|---|---|---|
| Rust stable, the version pinned in `rust-toolchain.toml` | Build | `brew install rustup && rustup-init`, or the installer from rustup.rs (`rustup` installs the pinned version on first use) |
| FFmpeg 6 to 8 shared libraries and headers | Decoding take media ([ADR 0003](docs/adr/0003-ffmpeg-for-media-decoding.md)) | `brew install ffmpeg`, or in a toolbox: `sudo dnf install ffmpeg-free-devel` |
| clang / libclang and pkg-config | `ffmpeg-next` generates its bindings at build time | `brew install llvm pkg-config`, or `sudo dnf install clang pkgconf-pkg-config` |

```sh
pkg-config --modversion libavformat libavcodec libswresample   # should print three versions
cargo build --workspace --release
cargo test --workspace                                         # unit, integration, contract, CLI
cargo test -p hindsight-core --release -- --ignored perf       # timing checks (SC-002, SC-003)
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

The same checks run in CI (`.github/workflows/ci.yml`).

## CLI usage

The `hindsight` binary is a thin layer over the engine. State lives only in memory, so each
invocation imports a score, runs one workflow, prints one JSON document to stdout and exits.
Progress goes to stderr.

```sh
B=target/release/hindsight
F=crates/hindsight-core/tests/fixtures

$B info --pretty                                      # versions and reference
$B score $F/scores/scale_g_major.musicxml --pretty    # import only: structure, status, consistency
$B run --score $F/scores/scale_g_major.musicxml --provenance hand_authored \
       --take $F/media/scale_g_major.m4a --take $F/media/scale_g_major_restart.webm \
       --pretty > run.json                            # one report per take, plus an aggregate
```

Exit codes: `0` the workflow ran (per-take problems are in the output), `1` a score-level
failure (the output has `error`), `2` a usage error. Scores must be MusicXML (`.musicxml`,
`.xml` or `.mxl`); for an OMR-converted `.mxl`, put a `<name>.omr.json` sidecar next to it.

The small committed media fixtures, and the `ffmpeg` commands that made them, are described in
`crates/hindsight-core/tests/fixtures/media/README.md`. Synthetic takes are generated during tests.

Further reading: [living spec](specs/001-headless-backend/spec.md),
[engine API and CLI contract](specs/001-headless-backend/contracts/engine-api.md),
[architecture decisions](docs/adr/), [constitution](.specify/memory/constitution.md).

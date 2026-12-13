# Hindsight

A cello practice companion that only speaks **after** you play.

No live cursor, tuner or colored notes while you play: real-time feedback
undermines play-by-ear skill. Record a take, then get a report.

## Status

Early development. The headless backend (`specs/001-headless-backend`) is under construction: a
Rust engine library (`hindsight-core`) and a CLI (`hindsight-cli`). The GUI comes later and will
embed the same library in the same process. Everything stays on your machine.

## Build and test

Prerequisites (details and install commands in
[quickstart.md](specs/001-headless-backend/quickstart.md#prerequisites)):

- Rust stable, the version pinned in `rust-toolchain.toml` (`rustup` installs it on first use).
- FFmpeg 6 to 8 shared libraries and headers (decoding take media).
- clang / libclang and pkg-config (`ffmpeg-next` generates its bindings at build time).
- `strace` and util-linux `unshare`, only for the network check.

```sh
pkg-config --modversion libavformat libavcodec libswresample   # should print three versions
cargo build --workspace --release
cargo test --workspace                                         # unit, integration, contract, CLI
cargo test -p hindsight-core --release -- --ignored perf       # timing checks (SC-002, SC-003)
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
scripts/check-banned-deps.sh                                   # no networking or telemetry crates
scripts/check-no-network.sh                                    # no network sockets (needs strace)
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

Further reading: [quickstart and validation scenarios](specs/001-headless-backend/quickstart.md),
[engine API and CLI contract](specs/001-headless-backend/contracts/engine-api.md),
[plan](specs/001-headless-backend/plan.md), [constitution](.specify/memory/constitution.md).

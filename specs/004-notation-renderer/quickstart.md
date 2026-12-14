# Quickstart: validating the notation renderer

**Feature**: [spec.md](./spec.md) | **Plan**: [plan.md](./plan.md)

How to check that `hindsight-notation` does what the spec says.
The API is in [contracts/hindsight-notation-api.md](./contracts/hindsight-notation-api.md), the rules in [data-model.md](./data-model.md), and the test design in [research R15](./research.md#r15-testing).

## Prerequisites

- The `003-engine-notation-api` run is merged, so `hindsight-core` has `Engine::notation` (API 1.1.0).
- The pinned toolchain (`rust-toolchain.toml`) and the FFmpeg development libraries, as for the engine.
  On a Homebrew-based host, export `LIBRARY_PATH` to the Homebrew lib directory before running `cargo`.
- `uv`, only to regenerate fixtures or glyphs.

## 1. Build and run all tests

```sh
cargo test -p hindsight-notation
```

Expected: all tests pass.
They cover every user story:

| Story | What the tests check |
|---|---|
| US1 | Every fixture lays out without failing (SC-001), and its output equals its golden SVG. |
| US2 | Note entries, reading order and hit areas on every fixture at 360 and 1000 px (SC-002). |
| US3 | Every mark kind at every tier on the dense fixtures: zero overlaps (SC-006), notation unchanged (SC-007), unknown notes and measures skipped and counted, zero overflow. |
| US4 | Wrapping, clef and key at every system start, over-wide measures, eight eighths in one system at 360 px (SC-005). |
| US5 | Two exports of each fixture are byte-identical and equal their goldens (SC-008). |

## 2. Run the performance tests

```sh
cargo test -p hindsight-notation --release -- --ignored perf
```

Expected: layout of the generated 3,000-note score under 50 ms (SC-003), and 3,000 marks under 5 ms (SC-004), each the median of 20 runs.

## 3. Update goldens after an intended change

```sh
HINDSIGHT_BLESS=1 cargo test -p hindsight-notation
git diff --stat crates/hindsight-notation/tests/golden
```

Expected: only the goldens the change should affect differ.
Open the changed `.svg` files in a browser to review them before committing (US5 scenario 3).

## 4. Cellist review (SC-009, SC-010)

Follow `crates/hindsight-notation/tests/manual/cellist-review.md`:

1. For each fixture, open its 1000 px golden next to the source score (MusicXML opened in MuseScore or similar) and check every element of FR-004 (pitch, rhythm, clef, key, time, barlines, repeats, endings, string and fingering marks).
2. Open the 360 px goldens and check they still read correctly.
3. Open the greyscale mark goldens and name the direction of every mark (up or down, left or right, back or forward) without looking at the legend.
4. Record the result in the sign-off table.

Expected: no misreading in any fixture, and every mark's direction named correctly.

## 5. Regenerate fixtures and glyphs (only when they change)

```sh
cd crates/hindsight-notation/tests/fixtures/scores && uv run --no-project python gen_scores.py
uv run crates/hindsight-notation/tools/extract_glyphs.py --font PATH/Bravura.otf --metadata PATH/bravura_metadata.json
git status --short crates/hindsight-notation
```

The glyph script names the Bravura release to download and checks both files' SHA-256.
Expected: running either script on unchanged inputs changes no file.

## 6. Check the crate's boundaries

```sh
cargo tree -p hindsight-notation -e normal --depth 1
```

Expected: `hindsight-core` is the only direct runtime dependency (research R1).
`grep -rn "std::fs\|std::net\|std::thread" crates/hindsight-notation/src` finds nothing (FR-003, Principle V).

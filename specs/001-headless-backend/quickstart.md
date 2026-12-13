# Quickstart and Validation: Headless Backend

**Feature**: [spec.md](./spec.md) | **Plan**: [plan.md](./plan.md) | **Contract**: [contracts/engine-api.md](./contracts/engine-api.md)

This guide shows that the feature works end to end. It lists the prerequisites, then the build and test commands,
then one validation scenario per user story and success criterion, each with its expected outcome. Paths are
relative to the repository root.

## Prerequisites

| Need | Why | Install (Fedora Atomic: in a toolbox, or with Homebrew) |
|---|---|---|
| Rust stable (the version in `rust-toolchain.toml`) | Build | `brew install rustup && rustup-init`, or the installer from rustup.rs |
| FFmpeg 6–8 shared libraries and headers | Decoding take media (research R3) | `brew install ffmpeg`, or in a toolbox: `sudo dnf install ffmpeg-free-devel` |
| clang / libclang and pkg-config | `ffmpeg-next` generates its bindings at build time | `brew install llvm pkg-config`, or `sudo dnf install clang pkgconf-pkg-config` |
| `strace`, util-linux `unshare` | Network check, SC-009 only | Usually already installed. Otherwise `sudo dnf install strace` |

Check the setup with `pkg-config --modversion libavformat libavcodec libswresample`. It should print three version
numbers.

## Build and test

```sh
cargo build --workspace --release
cargo test --workspace                       # unit, integration, contract and CLI tests
cargo test --workspace --release -- --ignored perf   # timing checks (SC-002, SC-003)
```

Expected: every test passes. The contract test checks every public result and error type against
[contracts/hindsight-types.schema.json](./contracts/hindsight-types.schema.json). The API snapshot test fails if the
public surface has drifted from [contracts/engine-api.md](./contracts/engine-api.md).

The synthetic takes are generated into a temp dir during tests, so nothing needs downloading. The small committed
media fixtures, and the `ffmpeg` commands that made them, are in `crates/hindsight-core/tests/fixtures/media/README.md`.

## Script walkthrough (SC-001)

The CLI is built in the same workspace. Run it with fixture inputs:

```sh
B=target/release/hindsight
F=crates/hindsight-core/tests/fixtures

$B info --pretty
$B score $F/scores/scale_g_major.musicxml --pretty
$B run --score $F/scores/scale_g_major.musicxml --provenance hand_authored \
       --take $F/media/scale_g_major.m4a --take $F/media/scale_g_major_restart.webm --pretty > /tmp/run.json
```

Expected:

- `info` prints `api_version`, `analysis_version`, the reference `melodic-pythagorean-a`, and the FFmpeg library
  versions.
- `score` prints the structure, `provenance.kind = hand_authored`, a `review_status`, and
  `consistency.consistent = true`.
- `run` exits 0. `/tmp/run.json` holds one take report per `--take` and an aggregate. Every report names the
  reference, gives `n` for every figure, and shows `score_review_status` (with `unreviewed_notice` set, because the
  default status is `unreviewed`).

## Validation scenarios

Each row names the integration test in `crates/hindsight-core/tests/` that automates it. The CLI column says how
to check it by hand, where that is practical.

### User Story 1: Import a score and see its status

| # | Scenario | Expected outcome | Test / by hand |
|---|---|---|---|
| 1.1 | Import a valid hand-authored MusicXML file with `provenance = hand_authored` | Stored with provenance `hand_authored` and a review status. Listed by `scores()` and retrieved by `score()` | `score_import.rs` / `hindsight score …` |
| 1.2 | Import `bad_measure.musicxml` (measure 5 is overfull) | Imported with `consistency.consistent = false`, and an issue naming measure 5 with its expected and actual lengths. `start_analysis` on any of its takes fails with `score_inconsistent` | `score_import.rs` |
| 1.3 | Import `omr_piece.mxl` with `omr_piece.omr.json` beside it | Sidecar detected. `provenance.kind = omr`, tool and version recorded, `review_status = unreviewed` | `score_import.rs` |
| 1.4 | Import `repeats_endings.musicxml` (repeat with 1st and 2nd endings, then D.C. al Fine) | `unfolded.measure_order` matches the playing order written in the fixture's ground truth. Written measures are unchanged | `score_unfold.rs` |
| 1.5 | Import the same file twice, then a changed file with the same title | First case: `duplicate_score` naming the existing id. Second case: a new score with a `name_conflict` warning. Nothing overwritten | `score_import.rs` |
| 1.6 | Import a file with no bold section titles, rehearsal marks or double barlines | Exactly one section, "Whole piece" | `score_sections.rs` |

### User Story 2: Store a take without any live feedback

| # | Scenario | Expected outcome | Test |
|---|---|---|---|
| 2.1 | `create_take`, then `attach_media` with a FLAC, an MP3, an M4A and a WebM/Opus file | Each take is `complete`. `media.sha256` equals the source file's SHA-256, and `stored_path` holds byte-identical content | `take_media.rs` |
| 2.2 | Attach an MP4 with video and audio | `has_video = true`. Only the audio track is decoded. `audio_track` names the stream | `take_media.rs` |
| 2.3 | Attach an MKV with two audio tracks (the second flagged default) | The default-flagged track is used, with `selection_reason = default_disposition` | `take_media.rs` |
| 2.4 | Attach an MP4 with no audio, then a corrupt file | `no_audio_track`, then `undecodable_media`. The take stays `receiving` with `last_media_error` set | `take_media.rs` |
| 2.5 | During a slow `attach_media` (test hook: a throttled reader), call `start_analysis`, `take_report` and `take` from another thread | `take_not_complete` from the first two. `take` shows `receiving` with `media = None` | `silence_rule.rs` (SC-007) |
| 2.6 | Append to the source file while it is being copied | `source_changed`, and the take stays `receiving` | `take_media.rs` |
| 2.7 | Search the public API for any streaming input, callback or observer | None exists (the API snapshot test) | `api_snapshot.rs` |

### User Story 3: Analyse a completed take against the score

| # | Scenario | Expected outcome | Test |
|---|---|---|---|
| 3.1 | Clean synthetic take | ≥ 95 % of the notes matched to the right score note (SC-004). Pitch within 5 cents and onsets within 20 ms of ground truth (SC-005) | `analysis_accuracy.rs` |
| 3.2 | Take with a restart at bar 9, and one with bars 13–16 skipped | One `restart` or `skip_forward` jump at the right time each. The take is kept, and ≥ 95 % of the notes are matched | `analysis_accuracy.rs` |
| 3.3 | Take with 5 wrong notes | Exactly those notes `wrong_pitch` or `extra`. The neighbouring notes stay aligned | `analysis_accuracy.rs` |
| 3.4 | Take with a uniform offset of −35 cents, and one of +140 cents | `tuning_offset_cents` within 3 cents of the truth. Per-note deviations still within 5 cents (SC-005) | `analysis_tuning.rs` |
| 3.5 | Score with double stops | Double-stop notes not measured, `excluded_counts.simultaneous` equals the fixture count, and the neighbours are aligned | `analysis_accuracy.rs` |
| 3.6 | Run `start_analysis` twice on the same take | Two analyses with identical `result_digest` (SC-006) | `analysis_determinism.rs` |
| 3.7 | Take of a different piece | `outcome = low_confidence`, no per-note deviations, left out of the aggregate (SC-011) | `analysis_confidence.rs` |
| 3.8 | Silent take, and a 0.4 s take | `not_analysable` with reason `silent`, and `too_short`. Take kept | `analysis_edge.rs` |
| 3.9 | Take on an unreviewed score | `score_review_status = unreviewed` on the analysis and its report | `analysis_accuracy.rs` |
| 3.10 | While a 5-minute analysis runs, call `scores()` and `take()` 100 times from another thread | Each call returns in < 50 ms. The job carries on after the starting thread ends (FR-022) | `concurrency.rs` |

### User Story 4: Intonation and rhythm reports

| # | Scenario | Expected outcome | Test |
|---|---|---|---|
| 4.1 | Take report for a clean take with known deviations | Tuning offset, per-note cents, per-note onset ms, and the named reference all match the truth within tolerance | `report_take.rs` |
| 4.2 | Aggregate over 4 takes with C#4 played −18 cents, mostly on the A string after shifts | `by_pitch`, `by_string`, `by_position`, `by_section` and `by_subdivision` are present with `n`. A finding reads like "C#4 averages −18 cents, n=…, mostly on the A string after a shift." | `report_aggregate.rs` |
| 4.3 | Report from an unreviewed score | `unreviewed_notice` is non-null. After `set_review_status(checked)` a new report has no notice, and the old one (fetched by id) still has it | `report_take.rs` |
| 4.4 | Take that speeds up 10 % across a section | `drift_percent` ≈ +10 for that pass, and the per-note onset deviations stay within 20 ms of truth (the drift is not counted as error) | `report_rhythm.rs` |
| 4.5 | Aggregate over one take | `low_sample = true`, no findings, and `n` still shown | `report_aggregate.rs` |
| 4.6 | Notes without string or fingering markings | Present in the pitch, section and subdivision groups, left out of the string and position groups, and counted in `grouping_exclusions` | `report_aggregate.rs` |
| 4.7 | Every report produced by the test suite | Each has `reference`, `n` on every GroupStat, and `score_review_status` (SC-008) | `contract_types.rs` |

### User Story 5: Self-rating before the report

| # | Scenario | Expected outcome | Test |
|---|---|---|---|
| 5.1 | Ear training on, no rating, `take_report` | `rating_required`, and the message names poor, average and above average | `ear_training.rs` |
| 5.2 | `set_rating("average")`, then `take_report` | The report includes the rating, and the rating is now locked | `ear_training.rs` |
| 5.3 | `set_rating("great")` | `invalid_rating`, naming the allowed values | `ear_training.rs` |
| 5.4 | Ear training off | Report returned without a rating | `ear_training.rs` |
| 5.5 | `set_rating` after the report was returned | `rating_locked` | `ear_training.rs` |

## Performance (SC-002, SC-003)

```sh
cargo test -p hindsight-core --release -- --ignored perf
```

Expected:

- Importing `fixtures/scores/suite_prelude.musicxml` (about 40 measures, dense sixteenths) takes < 5 s.
- Analysing a synthetic 5-minute take takes no longer than 5 minutes on the reference laptop (no GPU). The design
  target is under 30 s.

The test prints the actual times.

## No network traffic (SC-009)

```sh
cargo build -p hindsight-cli --release
strace -f -qq -e trace=socket -o /tmp/hs.strace target/release/hindsight run --score … --take … > /dev/null
grep -E 'AF_INET6?' /tmp/hs.strace && echo "FAIL: network socket created" || echo "OK: no network sockets"
unshare -rn target/release/hindsight run --score … --take … > /dev/null && echo "OK: runs with no network"
```

Expected: `OK` twice. The CI job `no-network` runs the same steps. CI also checks `cargo tree -e normal` for banned
networking and telemetry crates (research R19).

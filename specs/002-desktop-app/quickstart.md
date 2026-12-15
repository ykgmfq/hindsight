# Quickstart: validating the Desktop App

**Feature**: [spec.md](./spec.md) | **Plan**: [plan.md](./plan.md) | **Contracts**: [ui.md](./contracts/ui.md), [engine API 2.0.0](../001-headless-backend/contracts/engine-api.md)

This guide proves that the feature works end to end.
Commands run from the repository root.
The fixture media are in `crates/hindsight-io/tests/fixtures/media/` and the scores in `crates/hindsight-core/tests/fixtures/scores/`.
The scenario table names them as `media/…` and `scores/…`.

## Prerequisites

- The engine API is 2.0.0 (`hindsight info` prints `"api_version": "2.0.0"`), and the renderer's own goldens pass (`cargo test -p hindsight-notation`).
- A development toolbox with the native libraries (the host is image-based):

  ```sh
  toolbox create hindsight && toolbox enter hindsight
  sudo dnf install gtk4-devel libadwaita-devel ffmpeg-free-devel gettext strace mutter
  ```

  GTK ≥ 4.16 and libadwaita ≥ 1.6 are required (research R18).
- For the sandbox check only: the Flatpak runtimes `org.gnome.Sdk//50` and `org.gnome.Platform//50`, the `org.freedesktop.Sdk.Extension.rust-stable` extension, and `flatpak-builder`.

## 1. Build and automated tests

```sh
cargo build --release -p hindsight-app
cargo test -p hindsight-app                 # present logic, marks, gate, dependency audit (R16)
cargo test -p hindsight-app --test ui       # GTK UI tests; runs its own headless mutter (R17)
cargo test --workspace                      # engine and CLI still pass
cargo clippy --workspace --all-targets -- -D warnings
```

Expected: all pass.

## 2. Run the app

```sh
cargo run --release -p hindsight-app
```

## 3. Scenario walkthroughs (manual, keyboard only where marked ⌨)

| # | Do | Expect | Covers |
|---|---|---|---|
| 1 | ⌨ Ctrl+O, choose `scores/scale_g_major.musicxml` | Score Origin dialog with “Written by hand” and “Unreviewed” preselected; Import → notation shown, list row shows provenance and **Unreviewed** | US1 #1, FR-005/006 |
| 2 | Open `scores/omr_piece.mxl` (sidecar beside it) | no dialog; tool, version, **Unreviewed** shown | US1 #2 |
| 3 | Open `scores/bad_measure.musicxml` | “inconsistent” banner listing measure, voice, expected and actual length; **Add Takes…** disabled with its reason | US1 #3, FR-007, SC-009 |
| 4 | Open `scores/repeats_endings.musicxml` | repeat barlines and volta brackets drawn; “Playing order” lists the unfolded measures | US1 #4, FR-008 |
| 5 | Open `scale_g_major.musicxml` again; then `scale_g_major_edited.musicxml` | toast naming the existing score; then a new score with a name-clash banner | US1 #5, FR-009 |
| 6 | Change the review status of score 1 to **Checked** | badge changes in list, page and later reports; earlier reports keep **Unreviewed** | US1 #6 |
| 7 | Copy `media/not_audio.flac` to `broken.musicxml` and open it; open `scores/omr_piece.mxl` and give `scores/omr_bad.omr.json` through **Add OMR sidecar…** | plain-word error each time, nothing added | US1 #7 |
| 8 | Open `scores/ambiguous_parts.musicxml` | Choose Part dialog | US1 #8 |
| 9 | ⌨ On score 1, Ctrl+Shift+O, choose `media/scale_g_major.m4a` and `media/video_audio.mp4` together | two takes labelled by file name; the second shows **Queued** while the first is analysing; the video take says only its audio is used | US2 #1, #2, #4 |
| 10 | Add `media/two_audio_tracks.mkv` | the take names the track used and why | US2 #3, FR-011 |
| 11 | Add `media/corrupt.m4a`, `media/video_only.mp4` | **Recording not usable** with the specific sentence; **Choose Another File…** works | US2 #5, FR-013, SC-010 |
| 12 | Make a 0.5 s silent file (`ffmpeg -f lavfi -i anullsrc=r=44100:cl=mono -t 0.5 short.wav`) and add it | take kept, **Not analysable** with reason | US2 #10, US3 #6 |
| 13 | While analysing, scroll the score, switch scores, open a take | each responds at once; take shows stage and fraction only | US3 #1, FR-015, SC-004 |
| 14 | Open the analysed take of `scale_g_major.m4a` | tuning offset, reference name and version, section tempo, marks on notes, unreviewed banner | US3 #2, #7, FR-016/017, SC-005 |
| 15 | ⌨ In the Notation view, ← → to a note | details panel shows cents and ms; Orca announces them; the Notes view lists the same | FR-016, FR-030 |
| 16 | Add `media/scale_g_major_restart.webm` | restart arrow; attempt switcher; the rest aligned | US3 #3, R7 |
| 17 | Open `scores/other_piece.musicxml` and add `media/scale_g_major.m4a` to it | **Low confidence**, reason, tuning offset, no marks, “left out of the overview” | US3 #5, FR-018, edge case “different piece” |
| 18 | ⌨ Ctrl+R on a take | new analysis; both reports name analysis, reference and decoder versions; “Same result as before”; previous report reachable | US3 #9, FR-020 |
| 18a | Automated (the `ui` test, with `EngineConfig.work_dir` set so the test can alter the stored copy): change the stored copy, then Ctrl+R | the take shows the stored-copy sentence and keeps the earlier report in view | US3 #9, FR-020 |
| 19 | With ≥ 3 analysed takes, open **Overview** | groups with mean, sd and n; findings with n; left-out takes by reason | US4, FR-019 |
| 20 | Preferences → ear training on; add a take | rating prompt only; no figure anywhere (row, Overview, tooltip); rate → report with rating, rating locked | US5 #1–#3, SC-006 |
| 21 | Toggle ear training off | reports already shown unchanged; new takes show reports directly | US5 #4, #5 |
| 22 | ⌨ Ctrl+Q with takes present (and one analysing) | Quit? dialog with counts and “analysis will stop”; Cancel keeps everything | FR-027, edge cases |
| 23 | Resize to 360 px; switch to dark style, then high contrast | layout collapses, no function hidden, only the score scrolls sideways; the score and marks follow the style at once; a larger system text scale enlarges the notation, and there is no zoom control | FR-004, FR-028/029, SC-012 |

After each scenario that adds a file, check that the original file is unchanged (`sha256sum` before and after, and the same mtime) (FR-014).

## 4. Silence and network check (SC-001, SC-007)

```sh
tools/check-silence-and-network.sh target/release/hindsight-app
```

The script runs a scripted session (scenarios 1, 9 and 14) under `strace -f`.
It passes when there is no `AF_INET`, `AF_INET6` or `AF_PACKET` socket, no open of `/dev/snd/*` or `/dev/video*`, and no connect to a PipeWire or PulseAudio socket.

## 5. Sandbox check (FR-031)

```sh
flatpak-builder --user --force-clean --install build-sandbox \
  crates/hindsight-app/tests/sandbox/io.github.ykgmfq.Hindsight.Devel.json
flatpak run io.github.ykgmfq.Hindsight.Devel
```

The manifest links the SDK's own FFmpeg (its headers are present in `org.gnome.Sdk//50`) and takes libclang for the bindings from the `llvm21` SDK extension.
If scenario 9 fails to decode the AAC or H.264 fixtures there, the manifest needs its own LGPL FFmpeg module (research R15).

Repeat scenarios 1, 2, 9 and 14 with files from your home folder.
Expect them to work through the portal file chooser, and expect no other file access (`flatpak info --show-permissions` lists no filesystem).
For scenario 2 inside the sandbox, the sidecar is added through **Add OMR sidecar…** if the portal did not expose it (see the sidecar note in [data-model.md](./data-model.md#pendingimport)).

## 6. Translation readiness (FR-032)

```sh
tools/update-pot.sh                                # regenerates po/hindsight-app.pot
cargo test -p hindsight-app --test ui -- pseudo    # every visible label carries the pseudo-locale markers
```

## 7. Reviews (SC-008, SC-011)

- A HIG review against the checklist in `crates/hindsight-app/tests/manual/hig-review.md`, ending with no open findings.
- A usability test of 10 players: find a given note's deviation, and say whether it was sharp or flat and early or late.
  The target is ≥ 9 of 10, and the tier constants are tuned here if needed.

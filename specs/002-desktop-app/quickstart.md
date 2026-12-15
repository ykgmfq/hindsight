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

Result of the first run (flatpak-builder 1.4.12, Flatpak 1.18.4, 2026-12-15):

- The build needs `org.freedesktop.Sdk.Extension.rust-stable` and `…llvm21` at 25.08, the branch the GNOME 50 SDK declares for its extensions.
- bindgen needs `BINDGEN_EXTRA_CLANG_ARGS` for clang's resource headers, and the app needs `--own-name=io.github.ykgmfq.Hindsight`, because its GApplication id differs from the sandbox id `…Hindsight.Devel`. Without it, startup fails with `Failed to register: ServiceUnknown`. Both are in the manifest.
- No FFmpeg module is needed for linking: the build links the runtime's `codecs-extra` libavformat 61, libavcodec 61 and libswresample 5.
- `flatpak info --show-permissions` lists only `ipc`, `wayland`, `fallback-x11` and `dri`, and the window opens.
- Not run: the portal file-chooser scenarios and AAC or H.264 decoding inside the sandbox, which need a person at the window.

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

## Walkthrough record (automated)

No human walked §3; every row below is exercised by `cargo test -p hindsight-app --test ui` (GTK 4.18, libadwaita 1.7, headless mutter), 105 tests (9 of them `walkthrough::`), all passing.
Tests named `walkthrough::` were added for this record.
Rows marked **new** had no or weak coverage before.

| # | Tests |
|---|---|
| 1 | `import::origin_dialog_defaults_then_the_score_appears`, `import::cancelling_the_origin_dialog_adds_nothing`, `session::origin_dialog_defaults_and_answers`, `keyboard::every_shortcut_is_bound_to_its_action` |
| 2 | `import::sidecar_skips_the_origin_dialog` |
| 3 | `import::inconsistent_score_lists_issues_and_refuses_takes`, `takes::an_inconsistent_score_adds_nothing`, `session::inconsistent_score_refuses_takes` |
| 4 | `import::playing_order_is_shown_beside_the_written_structure`, **new** `walkthrough::repeat_barlines_and_ending_brackets_are_drawn` |
| 5 | `import::duplicate_toasts_and_name_clash_banners`, `session::import_then_duplicate_then_name_clash` |
| 6 | `import::review_status_changes_everywhere_but_earlier_reports`, `session::part_and_review_dialogs`, `session::reads_are_cached_and_review_changes_notify` |
| 7 | `import::invalid_files_give_sentences_and_add_nothing`, `session::import_failure_has_a_sentence`, **new** `walkthrough::an_explicit_sidecar_that_is_invalid_adds_nothing` (the chooser behind **Add OMR sidecar…** is not drivable) |
| 8 | `import::choose_part_lists_the_engine_parts`, `session::import_asks_for_a_part` |
| 9 | `takes::two_files_become_two_takes_and_the_second_is_queued`, `keyboard::the_actions_behind_the_shortcuts_do_their_job` |
| 10 | `takes::the_track_used_and_its_reason_are_shown` |
| 11 | `takes::rejected_files_say_why_and_can_be_replaced`, `takes::an_incomplete_take_shows_only_its_state`, `session::rejected_media_can_be_retried`, **new** (no analysis, no report) `walkthrough::recordings_are_only_read_in_every_take_scenario` |
| 12 | `takes::a_short_silent_recording_is_kept_as_not_analysable`, `report::not_analysable_shows_banner_and_no_marks` |
| 13 | `report::analysing_take_shows_only_its_state`, **new** `walkthrough::the_app_answers_at_once_while_analysing` (switch score, scroll, open take, each < 100 ms under load) |
| 14 | `report::summary_shows_the_report_figures`, `canvas::marks_appear_and_follow_layout`, `silence::open_score_add_take_read_report` |
| 15 | `report::selecting_a_note_fills_details_and_announces`, `report::notes_table_selection_follows_the_canvas`, `keyboard::controls_and_states_have_names_and_roles`, `canvas::arrow_keys_move_along_order` |
| 16 | `report::occurrence_switcher_only_with_several_occurrences`, **new** `walkthrough::a_restart_is_drawn_and_listed_and_the_rest_is_aligned` |
| 17 | `report::low_confidence_shows_banner_and_no_marks` |
| 18 | `report::analyse_again_shows_both_reports`, `report::ctrl_r_is_bound_to_analyse_again`, `report::comparison_line_words`, `session::analyse_again_adds_a_report_record` |
| 18a | `report::stored_copy_changed_keeps_the_earlier_report`, `session::stored_copy_changed_keeps_earlier_report` |
| 19 | `overview::groups_findings_marks_and_reference`, `widgets::overview_shows_the_aggregate` |
| 20 | `gate::unrated_take_shows_only_the_prompt`, `gate::score_page_row_and_overview_hold_back_an_unrated_take`, `gate::rating_returns_the_report_and_locks`, `keyboard::the_rating_prompt_is_named_and_reachable`, `session::gate_withholds_the_report_until_rated` |
| 21 | `gate::toggling_affects_only_unreturned_reports`, `gate::preferences_switch_reaches_open_pages`, `widgets::preferences_switch_sets_ear_training` |
| 22 | `takes::quit_asks_when_takes_exist`, `loss::the_full_sentence_with_a_running_analysis` (`tests/present`), **new** `walkthrough::quit_names_a_running_analysis_and_cancel_keeps_it` |
| 23 | `adaptive::*` (360 px), `smoke::narrow_window_collapses`, `import::switcher_moves_to_the_bottom_bar_when_narrow`, `canvas::follows_light_dark_and_high_contrast`, `canvas::repaints_on_style_notifications`, `canvas::fixed_staff_size_and_text_scale`, `canvas::no_zoom`, `canvas::scrolls_horizontally_only_for_wide_measures` |
| FR-014 | **new** sha256, mtime, size and directory listing after each file-adding scenario: `walkthrough::scores_are_only_read_in_every_opening_scenario` (1 to 5, 7, 8), `walkthrough::an_explicit_sidecar_that_is_invalid_adds_nothing`, `walkthrough::recordings_are_only_read_in_every_take_scenario` (9 to 12, 16, 17); `import::score_files_are_only_read` and `takes::the_users_file_is_only_read` now use the same check |
| §4 | `silence::open_score_add_take_read_report`, `deps_audit::*`; `tools/check-silence-and-network.sh` needs `strace` and was not run here |

User-story acceptance scenarios not named by a row above:

| Acceptance | Tests |
|---|---|
| US2 #6 (source changed) | **new** `walkthrough::a_file_that_changes_while_copied_is_refused_and_retried` |
| US2 #7 | `takes::an_incomplete_take_page_shows_only_its_state` |
| US2 #8 | `takes::the_users_file_is_only_read` |
| US3 #4 (wrong, extra, missed) | `widgets::notes_table_shows_the_report`, `marks::wrong_pitch_gets_a_ring_and_no_intonation_mark`, `marks::a_missed_event_gets_a_dashed_ring`, `marks::an_extra_note_is_placed_after_the_note_the_report_names` |
| US3 #7, #8 | `report::summary_shows_the_report_figures`, `overview::unreviewed_notice_follows_the_status` |
| US4 #1, #2, #5 | `overview::groups_findings_marks_and_reference` |
| US4 #3 | `overview::one_take_is_low_sample_without_findings` |
| US4 #4 | `overview::left_out_takes_are_counted_by_reason` |
| US4 #6 | `overview::unreviewed_notice_follows_the_status` |
| US5 #1 to #5 | the scenario 20 and 21 tests |
| FR-032 | `pseudo::*` |

Real binary (headless mutter, private bus, `GTK_A11Y=none`, 5 s):

- It maps a 1000 x 700 toplevel (`io.github.ykgmfq.Hindsight`, title “Hindsight”) and attaches a buffer.
- Startup prints nothing: no GLib-CRITICAL, no ERROR, no WARNING.
- The `quit` action ends it with status 0 and removes its work directory.

Defect found and fixed:

- `main` dropped its `Window` handle after `present`, and every handler holds the window weakly, so in the real binary Ctrl+O, Ctrl+Q and every other action did nothing.
  `Window::new` now keeps itself alive until the GTK window is destroyed (`src/ui/window.rs`); regression test `walkthrough::the_window_works_after_the_caller_drops_its_handle`.

Deviations (follow-ups):

- SIGTERM and SIGINT end the app with status 143 without `shutdown`, leaving `/tmp/hindsight-*` with the stored copies of the player's recordings.
  Needs a unix signal source (not bound in glib 0.22) or a signal crate, hence a Cargo change.
- No test drives a `GtkFileDialog`, so **Open Score…**, **Add Takes…**, **Add OMR sidecar…** and **Choose Another File…** are covered from the paths they hand over.
- Not automatable here: Orca speech output (scenario 15; the announced text is asserted), the portal scenarios of the Flatpak sandbox (§5), the HIG review and the usability test (§7), `tools/check-silence-and-network.sh`.
- Every `AdwAlertDialog` shown in the test compositor logs `Gtk-WARNING: Trying to measure GtkLabel for width of 324, but it needs at least 389`; the label is inside libadwaita's dialog and the cause is untraced, so check it on a real compositor.
- The scroll latency in scenario 13 is about 45 ms (one frame under the cairo renderer), against the 100 ms budget of SC-004.

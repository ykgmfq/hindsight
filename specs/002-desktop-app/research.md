# Research: record and save a take

Each item names the question, the decision, why, and what else was considered.
The facts come from the code and ADRs as they stand on `main` (commit 03bba03).

## R1. What does the app call: `CaptureSource` or a new type?

**Decision**: a new public type `hindsight_io::Recording`.

`CaptureSource` is an `AudioSource`, with `prepare` and `open` that return samples after the capture ended.
The app only needs to save the recording to a file, so handing it a type whose whole surface is `start`, `stop`, `state`, `save_to` and `discard` makes "the app cannot read the performance" true by the type, not by discipline.
The existing app audit already forbids `CaptureSource` and `capture::`; it keeps doing so, and `Recording` is the one allowed name.

*Alternatives*: use `CaptureSource` and promise not to call `open` (rejected: Principle I would rest on review); put the recording in `hindsight-core` (rejected: the engine must stay free of devices and encoding, ADR 0015).

## R2. What file does a recording become?

**Decision**: mono Opus in an Ogg container (`.opus`), encoded with FFmpeg: libavcodec's `libopus` encoder and the Ogg Opus muxer, through `ffmpeg-next`'s encoder and output APIs.
The player asked for Opus, then briefly for AAC, then for Opus again.

- **Rate**: 48 kHz, which is also Opus's own rate, so the recording is captured and coded at one rate. A recording is a player's file, so it keeps what the microphone gave, beyond the 11 kHz band that analysis at 22 050 Hz sees. 48 kHz is PipeWire's usual graph rate, so most inputs need no resampling; others are resampled once by the same swresample converter (ADR 0016), generalised to take its target rate, which is 22 050 Hz for the engine's seam and 48 kHz here. The analysis path is unchanged: `FileSource` decodes the saved file and converts it to the seam like any other file.
- **Bitrate**: 96 kbps, variable, mono. It is generous for a single cello, keeps the file near 22 MB for 30 minutes (against 346 MB as float WAV at 48 kHz), and is a constant of the app, not a setting. The test below can raise it.
- **Why it fits**: the `FileSource` already decodes Opus (ADR 0003 chose FFmpeg because browsers record Opus), so the saved file needs no new reader. No new crate and no new Cargo feature.
- **Cost to the analysis**: the take is analysed from the decoded Opus, not from the exact samples. A test records a synthetic performance (the engine's own fixture generator), saves it, and compares the engine's results for the saved file with those for the uncompressed samples (the same recording converted straight to 22 050 Hz): tuning offset within 3 cents and every onset within one analysis frame (about 10 ms). If the test fails at 96 kbps the bitrate rises; the bounds are the spec's own tolerances (FR-039) and are confirmed in tasks.
- **Delay**: the encoder adds a start delay that the Ogg Opus header records and the decoder skips. The same test checks that the first onset does not move.
- **Reproducibility**: the muxer and encoder run with FFmpeg's bit-exact flags, so the same recording gives the same bytes with the same FFmpeg, which makes the writer testable by comparison.
- **Licence**: Opus is royalty-free, so encoding it adds no patent question to the bundle, and the project still ships no FFmpeg of its own.

*Alternatives*:
- **WAV (float or 16-bit)**: exact and about 40 lines, no encoder needed, but 346 MB (or 173 MB) per 30 minutes at 48 kHz. The first plan.
- **AAC in `.m4a`**: the FFmpeg-built-in `aac` encoder needs no external library, so it is the safer choice for availability, but it is patent-encumbered, plainer per bit, and some FFmpeg builds meant to avoid such codecs leave it out. Chosen for a short while and dropped at the player's request.
- **FLAC**: lossless and smaller than WAV, but not what the player asked for, and also needs an encoder.
- **A pure-Rust Opus encoder**: another dependency, and the project already depends on FFmpeg for the same job.

**Consequences**: the file is lossy and mono, a practice recording and not a master.

## R3. Where does the recording wait between Stop and Save?

**Decision**: in memory, inside `Recording`, until saved or discarded; no temporary file.

The spec's answer to "cancel the save chooser" is a confirmation with Keep returning to the chooser (clarification 3), so the recording must survive a cancelled chooser for the length of the dialog only.
Encoding happens at save, from the held samples, on a worker thread, so the window stays responsive and shows "Saving"; Quit and Discard wait for it. Session-only storage (FR-027) agrees: a temporary file would outlive a crash in `/tmp`, which is already the known gap about SIGTERM.

*Alternatives*: a temporary file written at Stop (rejected: leaves audio behind on a crash, and the app would then hold a file path to the performance before the player chose to keep it).

## R4. Stopping at the limit, and keeping what was captured when the device fails

**Decision**: both inside the capture recorder of `hindsight-io`.

- Limit: the recorder thread counts converted samples and stops the session at `max_seconds` (the engine's `max_media_seconds`, default 1800, which the app reads from the same `EngineConfig` it passes to the engine). The state becomes `Stopped` with outcome `LimitReached`.
- Partial capture: today `pull` returns `Err` and drops the buffer. It will return the samples with the error, and the state becomes `Failed` with `has_audio` true when there are samples. The audio can leave only through `save_to`. The `AudioSource` side is unchanged: a failed capture still never opens as an analysable source, so [005's rule](../005-io-module/spec.md) holds for the source.
- The size limit cannot bind first (R2), so only the duration is applied; the file size is also checked against the limit before writing, as a safeguard.

*Alternative*: let the app count time and press Stop (rejected: the limit would depend on UI timers and on the window being responsive).

## R5. Elapsed time without audio feedback

**Decision**: the app shows the wall-clock time since `start` returned, updated by one glib timer once a second. The same timer polls `Recording::state()` to notice that the recording stopped by itself (limit or lost input).

Wall-clock time is not derived from the audio, so FR-003 holds. Drift from the real sample count is irrelevant to a label.

*Alternative*: ask the recording for its length (rejected: a length derived from samples is exactly the kind of accessor R1 removes).

## R6. Flatpak permission for the audio server

**Decision**: add `--filesystem=xdg-run/pipewire-0` to the manifest and to `permissions.expected`. Not `--socket=pulseaudio`.

Checked on this machine with the GNOME 51 runtime the manifest names, which ships `pw-cli` built against libpipewire 1.6.11:

| Run | What the sandbox sees | `pw-cli ls Node` |
|---|---|---|
| no audio permission | no PipeWire socket | "failed to connect" (the app would report "PipeWire is not running") |
| `--socket=pulseaudio` | a `pulse` socket only, no `pipewire-0` | not tried: a native client has nothing to connect to |
| `--filesystem=xdg-run/pipewire-0` | `pipewire-0` | connects, lists the host's `Audio/Source` and other nodes |

So a native PipeWire client, which `hindsight-io` is, needs the filesystem grant; the pulse socket would serve only a Pulse client.
The grant is one socket and no player files, but it shows as a `filesystem=xdg-run/pipewire-0;` line in `flatpak info --show-permissions`, so `permissions.expected` and 006-delivery's wording ("devices the app does not use", "the file chooser and nothing else") change with it, and the check's seeded-failure list should gain "a broader filesystem entry fails".
The sandbox check of [ADR 0025](../../docs/adr/0025-one-flatpak-manifest-for-release-and-sandbox-check.md) still has to prove a recording end to end (quickstart, manual step 2), since `pw-cli` only proves the connection.

*Alternatives*: `--socket=pulseaudio` (rejected: does not expose the PipeWire socket); `--device=all` (rejected: far broader than audio); the desktop's camera portal (rejected: video only).

## R7. Layout of the recording controls (HIG)

**Decision**: a bottom bar of the Score view (`AdwToolbarView` bottom bar), and in a narrow window a recording page that replaces the score. This follows clarification 2 and the HIG discussion: a sidebar is for navigation or related content, and mode controls belong in a bar.
The narrow switch uses the same width condition as the view switcher bar (`score_page.rs`), so the app has one narrow breakpoint, not two.

## R8. Keyboard shortcuts

**Decision**: shortcuts to be chosen in tasks, not Ctrl+R (taken by Analyse Again). Record, Stop and Discard are reachable by Tab and by an accelerator each, and every accelerator is added to the Keyboard Shortcuts window and the spec's Keyboard table.

## R9. Testing without a microphone

**Decision**: `Recording::with_backend` takes a `CaptureBackend`. `hindsight-io` tests use its stand-in and the private PipeWire server. The app's UI tests hand the window a backend that plays a known tone, through a factory held by the window, so no device is opened (SC-001).
The app source audit does not see tests, so `CaptureBackend` may be used there; it is not allowed in `src`.

## R10. Is an Opus encoder there?

**Decision**: check for it at start anyway, and say so before recording starts; and keep a build check.

`Recording::native` and `with_backend` look for the `libopus` encoder and the Ogg Opus muxer in the FFmpeg that is linked, and `start` refuses with a plain reason ("this system's FFmpeg cannot write Opus") if either is missing. The player never plays into a recording that cannot be saved (FR-040). The same check is public, so the app can word the refusal.

What I checked:

- **The Flatpak runtime** (GNOME 51, FFmpeg 8.1.4 with the codecs-extra libraries mounted, libavcodec 62): `libopus` is in the encoder list, and the `opus` and `ogg` muxers are present. A mono 48 kHz Opus file written there at 96 kbps, with a 3-second 440 Hz tone, decodes back to 22 050 Hz as exactly 3.000 s (the start delay is skipped), so the delay is handled as R2 expects. The tone produced about 125 kbps rather than 96, so the 22 MB per 30 minutes is an estimate to measure on real cello audio, not a given.
- **The host's FFmpeg** (libavcodec 63) lists `libopus`.
- **The development container** (Debian 13, libavcodec 61.19.101) has a libavcodec linked to libopus, so its libopus encoder is expected. I did not list its encoders (the image has no `ffmpeg` binary).

A new `encode` step in the build, next to `decode` of 006-delivery, still writes and reads back a short Opus file with the runtime's FFmpeg, so a later runtime that drops libopus fails the build and not a player's recording.

*Alternatives*: FFmpeg's built-in experimental `opus` encoder as a fallback (rejected: experimental, needs a flag and is poorer at this bitrate); falling back to WAV or AAC when libopus is missing (rejected: two file formats and two code paths for a case the build check removes).

# 0035. A recording is saved as mono Opus through FFmpeg at 48 kHz

- Status: Accepted
- Date: 2026-12-19
- Feature: 002-desktop-app

## Context
A recording must become a file, because a take keeps a verified copy of its media and stores no samples (spec 005, FR-023).
[0003](0003-ffmpeg-for-media-decoding.md) chose FFmpeg to decode, and `hindsight-io` already links it.
The player asked for Opus.

## Decision
`save_to` writes an Ogg Opus file (`.opus`) with FFmpeg's `libopus` encoder and the Ogg Opus muxer, through `ffmpeg-next`: mono, 48 kHz, 96 kbps variable bitrate, with FFmpeg's bit-exact flags so the same samples give the same bytes.

- **48 kHz** is Opus's own rate and PipeWire's usual graph rate, so most inputs need no resampling.
  The file keeps what the microphone gave beyond the 11 kHz band that analysis sees.
  Other input rates are resampled once, by the one converter with a target rate of 48 kHz.
- **The analysis path is unchanged.**
  The saved file is a file take: `FileSource` decodes it and converts it to the seam at 22 050 Hz.
  A test saves a synthetic performance and checks that the engine's tuning and onsets for the file match those for the same samples converted directly, within 3 cents and one analysis frame, with the first onset not moved.
- **Opus is royalty-free**, so encoding adds no patent question to the bundle, which still ships no FFmpeg of its own.
- **The encoder is checked before recording starts**, so a player never plays into a recording that cannot be saved.
  The Flatpak build has an `encode` test that writes and reads back a short Opus file with the runtime's FFmpeg ([0025](0025-one-flatpak-manifest-for-release-and-sandbox-check.md)), so a later runtime without `libopus` fails the build.
- **No new crate and no new Cargo feature.**

## Alternatives considered
- **WAV**: exact and needs no encoder, but 346 MB for 30 minutes.
- **AAC in `.m4a`**: FFmpeg's own encoder is always there, but it is patent-encumbered, plainer per bit, and left out of some builds.
- **FLAC**: lossless but not what the player asked for, and it needs an encoder too.
- **A pure-Rust Opus encoder**: another dependency for a job FFmpeg already does here.
- **FFmpeg's built-in `opus` encoder as a fallback**: experimental and poorer at this bitrate.
- **Falling back to another format when `libopus` is missing**: two formats and two code paths for a case the build check removes.

## Consequences
- The saved file is lossy and mono: a practice recording, not a master.
- The linked FFmpeg must include `libopus`; the GNOME 51 runtime does.
- The take is analysed from decoded Opus, so the analysis differs slightly from one on the raw samples, within the bounds above.

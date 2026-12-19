# 0003. FFmpeg (via `ffmpeg-next`) decodes take media

- Status: Accepted
- Date: 2026-12-13
- Feature: 001-headless-backend
- Note: decoding lives in `hindsight-io`, behind the source trait of [ADR 0015](0015-audio-source-seam-and-io-crate.md), so the engine does not link FFmpeg.
  The decision below holds, except that FFmpeg is built with only the codec, format and software-resampling features.
  `hindsight-io` now also encodes with it: a recording is saved as Opus ([0035](0035-recordings-are-saved-as-opus-at-48-khz.md)), through the same features.

## Context
Takes may be any common audio or video file, from which only the audio track is analysed.
The future front end will most likely record with a browser `MediaRecorder`, which produces WebM/Opus.

## Decision
Decode with FFmpeg's libavformat, libavcodec and libswresample through the `ffmpeg-next` crate (supporting FFmpeg 6 to 8), linked dynamically to the system FFmpeg.
Only the audio stream is demuxed and decoded.
Video packets are dropped unread, so FFmpeg builds without patented video decoders (such as Fedora's `ffmpeg-free`) suffice.
Files are opened with only the `file` protocol allowed, so FFmpeg never sees a URL.
Decoder output is mono f32 at 22 050 Hz via swresample.
The libavcodec version is recorded in every analysis because decoder output is inside the determinism boundary (ADR 0007).

## Alternatives considered
- **symphonia (pure Rust)**: no system dependency, but it has no Opus decoder, so browser recordings would fail.
- **rsmpeg**: thinner bindings, tied to one FFmpeg major version.
- **libmpv**: a playback layer on top of FFmpeg.
  It reads no format FFmpeg cannot, has no direct API for decoded sample buffers, and its playback-oriented filters and resampler defaults would be extra state to pin for determinism.
  Its one advantage, default-track selection, takes a few lines on FFmpeg.
  It remains a candidate for take *playback* in a later front end.
- **Bundling a static FFmpeg**: larger binary and licensing questions.
  Deferred to packaging.

## Consequences
- Builds and CI need FFmpeg shared libraries and headers, plus clang/libclang and pkg-config for binding generation.
- Results can differ across machines with different FFmpeg builds.
  The recorded decoder version explains this.
- Lossy formats are accepted even though they may slightly reduce timing and pitch accuracy.

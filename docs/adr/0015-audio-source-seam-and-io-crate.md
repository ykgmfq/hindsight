# 0015. The engine reads audio through a source trait in `hindsight-audio`, and `hindsight-io` provides the sources

- Status: Accepted
- Date: 2026-12-14
- Feature: 005-io-module

## Context
Decoding lived inside the engine, so the engine could only analyse files and always linked FFmpeg.
Recording will add a source that is not a file, and the engine must not learn anything about capture (constitution, Principle I).
The engine still has to treat every source the same way: one audio format, one set of limits, one set of errors.

## Decision
A new crate, `hindsight-audio`, holds only what the engine must name: the seam format (mono `f32`, 22 050 Hz), the `AudioSource` and `AudioStream` traits, the source description, the error type, a conformance check and an in-memory source.
`hindsight-io` holds the FFmpeg `FileSource`, the capture interface and `decoder_versions()`, and re-exports `hindsight-audio`.
The engine depends on `hindsight-audio` only, so it builds and tests without FFmpeg.

A source has two steps.
`prepare` runs once, may copy and inspect, and reads no audio.
`open` returns a fresh stream for every analysis.
`Engine::attach_source` calls `prepare` and keeps the source for the take's lifetime, so `start_analysis` keeps its signature and re-analysis re-opens the same source.
The source owns its stored copy, at a path the engine names.

FFmpeg is built with only the codec, format and software-resampling features.
Capture is an interface and a lifecycle with no read access while live, and ships no backend in this decision (the Linux one is [0033](0033-pipewire-backend-runs-its-own-loop-thread.md)).

The engine API goes to 2.0.0 because `attach_media` is replaced and `SystemInfo.decoder` is removed.

## Alternatives considered
- **One `hindsight-io` crate with an `ffmpeg` feature, which the engine depends on with default features off**: Cargo unifies features across the workspace, so building the CLI and the engine in one invocation would switch FFmpeg on for the engine too.
  "The engine has no multimedia library" would depend on how it is built.
- **The traits inside `hindsight-core`, with `hindsight-io` depending on the engine**: one crate fewer, and no error mapping.
  Every future recorder or tool that only needs a source would have to link the whole analysis engine, and the IO module would no longer be the provider of the API.
- **Modules inside the engine behind a feature**: the engine would contain the multimedia code by construction.
- **The client passes a source to every `start_analysis`**: changes a second method and makes every client rebuild a file source for re-analysis.
  State is in memory (ADR 0008), so the stored copy lives exactly as long as the engine and the engine can hold the source.
  This stays possible later as an additive method if state becomes persistent.

## Consequences
- `cargo tree -p hindsight-core` shows no multimedia crate, and a test over `cargo metadata` keeps it that way.
- Only `hindsight-io` and the CLI need FFmpeg, libclang and pkg-config; the engine, the audio crate and the renderer build without them.
- Not linking libavdevice makes "no audio input is ever opened" structural for the FFmpeg path.
- The decoder version travels on the stream and is recorded per analysis, so the engine no longer reports it in `info`; the CLI adds it from `hindsight-io`.
- A live source cannot be re-opened: capture ends by writing a stored copy, and the take is then attached through a `FileSource` over it.
- Every source error is mapped to an engine error at the seam, so the media error messages stay identical.
- Clients import audio types from one place, but a client that implements its own source needs only `hindsight-audio`.

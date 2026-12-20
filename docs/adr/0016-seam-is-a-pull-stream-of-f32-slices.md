# 0016. The seam is a pull stream of borrowed `f32` slices in one fixed format

- Status: Accepted
- Date: 2026-12-14
- Feature: 005-io-module
- Note: the one converter takes a target rate, and the seam rate stays its default for every source the engine reads.
  A recording that is to be saved converts to 48 kHz instead ([0035](0035-recordings-are-saved-as-opus-at-48-khz.md)); that audio never reaches the engine except as a file.

## Context
The engine and the IO module share one process (ADR 0002).
The request that started the split asked for a "generic audio bytestream" at the seam.
The engine analyses one format, and its analysis code must not change, and it must never convert audio.

## Decision
The seam format is mono, IEEE-754 `f32` samples at 22 050 Hz, one constant (`SEAM`) in `hindsight-audio`.
A stream is pulled with `read() -> Result<Option<&[f32]>, SourceError>`: the next non-empty chunk, borrowed from the stream's own buffer, or `None` at a clean end.
Chunk sizes are arbitrary and carry no meaning, because the engine concatenates the chunks into the single `Vec<f32>` that analysis needs before the first stage.
The samples are native-endian values in process memory.
If anything ever serialises them, the format is little-endian IEEE-754.
Every source converts to this format itself, including mid-source format changes, or fails with a specific error.
The engine checks the stream's reported format once and every chunk for non-empty and finite values.

## Alternatives considered
- **A byte stream (`Read`)**: needs framing and an agreed byte order for no benefit between two parts of one process.
- **A native-format stream with a converter in the engine**: the engine would then know about sample rates, channel layouts and sample types, which is what the split removes.
- **A push interface (callbacks)**: ADR 0002 rules out callbacks, and a pull-only analysis does not need one.

## Consequences
- Analysis code and its tests are unchanged, and any test can feed it a tone from memory.
- The engine copies each chunk exactly once, so a long recording needs no second full copy beyond the analysis buffer.
- A source author needs only the format table and a conformance check (`verify_stream`) to know whether a stream is acceptable.
- If audio ever has to cross a process boundary, a byte framing is a new decision, not something this seam provides.

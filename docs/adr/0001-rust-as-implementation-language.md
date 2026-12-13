# 0001. Rust as the implementation language

- Status: Accepted
- Date: 2026-12-13
- Feature: 001-headless-backend

## Context
The constitution requires a compiled codebase. The engine parses untrusted XML and media, does numerically
sensitive DSP that must be deterministic, and runs analysis beside request handling. A later GUI is expected to
embed the engine in its own process.

## Decision
The engine and CLI are written in Rust (stable, edition 2024, toolchain pinned in `rust-toolchain.toml`) and ship as
native code: the library crate `hindsight-core` and the binary crate `hindsight-cli`. The pYIN algorithm named in the
constitution is kept and implemented natively (see ADR 0004), so only the language differs from the original Python
proposal.

## Alternatives considered
- **Go**: simpler, but a weak DSP ecosystem (FFT, resampling) and FFmpeg only through cgo.
- **C++**: native FFmpeg and full control, but no memory safety when parsing untrusted XML and media, and heavier
  build tooling.
- **Swift, Kotlin/Native**: less mature on Linux for this domain.
- **Python + librosa**: excluded by the compiled-language requirement.

## Consequences
- Real threads with no GIL, so analysis runs beside request handling without a process pool.
- Deterministic numerics are achievable as long as analysis stays single-threaded (ADR 0007).
- Memory-safe bindings to FFmpeg, a C library that parses untrusted media.
- Build-time tooling (fixture generation scripts, CI scripts) may use other languages. Shipped code may not.

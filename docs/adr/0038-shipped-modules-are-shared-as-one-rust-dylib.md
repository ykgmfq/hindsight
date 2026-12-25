# 0038. Modules both executables ship are one Rust dylib

- Status: Accepted
- Date: 2026-12-25
- Feature: 006-delivery

## Context
The bundle ships the app and the command-line tool, and each linked its own copy of the engine and the audio IO.

## Decision
`libhindsight.so` is built by `hindsight-shared`, a `dylib` crate over `hindsight-core` and `hindsight-io`.
Each executable links it under its `shared` feature, which only the bundle build turns on, together with `-C prefer-dynamic`, so the Rust standard library is shared and shipped too.

## Alternatives considered
- **One multi-call executable**: no library, but the command-line tool would load GTK.
- **A C interface in a `cdylib`**: a stable ABI nobody needs, since all parts are built together, and `unsafe` code.

## Consequences
- The library and the executables must come from one build.
- Development builds stay static.

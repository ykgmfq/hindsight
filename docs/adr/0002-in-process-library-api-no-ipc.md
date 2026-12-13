# 0002. The contract is an in-process library API, with no IPC

- Status: Accepted
- Date: 2026-12-13
- Feature: 001-headless-backend

## Context
The backend needs a documented, versioned contract for a front end or a script. The GUI is expected to live in the
same process as the engine. The constitution requires a single full-stack process and in-process communication,
and prefers the simplest design.

## Decision
The backend is the library crate `hindsight-core`. Its public API is the contract. The main type is `Engine`, a
cheap-to-clone, thread-safe (`Send + Sync`) handle over in-memory state.

- All public data types are plain and serialisable (serde). Their JSON form is defined by
  `specs/001-headless-backend/contracts/hindsight-types.schema.json`, so a webview GUI can consume them directly
  and the CLI prints them unchanged.
- Errors are one `Error` type with a stable, `#[non_exhaustive]` `ErrorKind`. Each kind has a stable snake_case
  `reason` in JSON.
- The crate follows semver. Within 1.x changes are additive only. `API_VERSION` appears in every serialised
  top-level document. Results are versioned separately (ADR 0007).
- Files are passed by absolute path, because caller and engine share a process.
- Long-running work belongs to the engine, not the caller: `start_analysis` queues a job on the engine's worker
  thread and returns an id at once. `analysis(id)` reports state and progress from any thread without blocking.
  Dropping handles or ending the calling thread does not cancel a job.
- `import_score` and `attach_media` block (file reads and copies) but take no engine-wide lock.
- Scripts use `hindsight-cli`, a thin layer over the same API. Because state is in memory (ADR 0008), one
  invocation runs one whole workflow (`hindsight run`) and prints one JSON document.
- There is no streaming input, callback, event or observer anywhere in the API. This is the structural guarantee
  behind the silence rule.

## Alternatives considered
- **HTTP/JSON on 127.0.0.1**: needs an HTTP stack, Host and Origin defences and an upload protocol, all for a client
  in the same process.
- **JSON-RPC over a Unix socket (daemon)**: simpler than HTTP but still IPC. Worth it only if a client ever runs in
  a different process, in which case a thin adapter can expose this same API unchanged.
- **A C ABI (`cdylib`)**: only needed for a non-Rust host. Can be added later as an adapter.
- **Event callbacks or channels for progress**: polling `analysis(id)` at about 10 Hz is enough for a GUI. A
  lifecycle-event channel carrying no performance data can be added later as an additive change.

## Consequences
- No listener exists, so nothing on or off the machine can reach the engine, and there is nothing to secure
  against other processes, web pages or users.
- No serialisation round-trip and no async runtime.
- A client in another process needs an adapter written later.
- Any change to the public API must update the contract in `spec.md` and the API snapshot test.

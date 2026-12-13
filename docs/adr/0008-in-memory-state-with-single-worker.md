# 0008. In-memory state, private media directory, one analysis worker

- Status: Accepted
- Date: 2026-12-13
- Feature: 001-headless-backend

## Context
Durable storage across restarts and deletion were removed from the first feature's scope. The constitution's
original stack proposed SQLite, but adding it now would mean designing storage semantics (migrations, a lifecycle,
deletion) nobody has specified. Take media can be hundreds of megabytes.

## Decision
- All state lives in an in-memory registry (hash maps behind one `RwLock`) for the life of the `Engine`. It sits
  behind a `Store` interface so a later persistence feature can add a database.
- Take files are copied from the client's path into a per-engine private temporary directory (mode 0700, files
  0400), removed on shutdown. A take reports the copy's path so clients can read the stored file byte for byte.
- Analysis jobs go through a FIFO channel to one dedicated worker thread. Progress (stage and fraction) is shared
  through the registry.
- Engine methods hold only short-lived locks on the registry. Long operations (file copy, score parse) run without
  holding a lock, so concurrent calls are never blocked.
- On shutdown, queued jobs are cancelled, the running job stops at its next stage boundary, the worker is joined and
  the temp directory is removed.

## Alternatives considered
- **SQLite now**: storage semantics nobody asked for.
- **Media held in RAM**: large videos would bloat memory.
- **A worker pool**: more complex, and a single local user rarely runs more than one job at a time.

## Consequences
- Nothing survives the process. The CLI therefore runs a whole workflow per invocation.
- A persistence feature must decide, among other things, whether a sidecar's recorded review status carries over on
  import. For now it is informational only.
- Jobs run one at a time, in submission order.

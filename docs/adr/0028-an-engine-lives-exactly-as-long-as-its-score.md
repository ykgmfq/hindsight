# 0028. An engine lives exactly as long as its score

- Status: Accepted
- Date: 2026-12-18
- Feature: 002-desktop-app

## Context
The app works on one loaded score at a time, and opening another replaces it (FR-033).
The engine has no delete operation, and its state is in memory by design ([0008](0008-in-memory-state-private-media-directory-one-analysis-worker.md)).
Hiding the old score in the app is not enough: reopening its file would return a duplicate and bring the old takes back.

## Decision
- Every open creates a new `Engine` and imports the file into it as a **staged** score.
- If its `source.sha256` equals the loaded score's, the staged engine is shut down and the app says the score is already loaded.
- Otherwise, when the loaded score has takes, the player confirms in *Replace Score?*.
  `Session::commit_staged` then makes the staged engine the loaded one, shuts the old one down and clears the session's caches.
  Cancelling, a failed import or a cancelled part choice shuts the staged engine down and leaves the loaded score untouched.
- With no score loaded the session holds no engine.
- A **generation** counter, incremented on every swap, is captured by attach and analysis tasks, which drop their results when it has changed.
- The ear-training setting belongs to the player, so the **session** owns it: it writes the value to the loaded engine and gives it to every new engine.
  Preferences and the gate read it from the session, so it works with no score loaded and survives a replacement.

## Alternatives considered
- **`Engine::remove_score`**: correct, but an engine API change (version, schema, CLI parity, snapshot) for a GUI convenience, and it must also cancel a running analysis.
- **Hiding the old score in the app**: leaks through duplicate import and the overall report.

## Consequences
- Shutting an engine down removes its work directory and cancels its analysis, so a replaced score's recordings and results are gone for good.
- `Session::engine()` returns an error while no score is loaded; pages exist only with a score.
- The engine, its API and the CLI do not change.

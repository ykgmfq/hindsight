# 0021. The app reads reports only, and polls the engine for progress

- Status: Accepted
- Date: 2026-12-15
- Feature: 002-desktop-app

## Context
The ear-training gate holds back everything derived from a take until the player has rated it (FR-023).
The engine enforces the gate in `take_report`, but `Engine::analysis` returns the full result to any caller.
The engine offers no events by design, because of the silence rule.
Importing a score and attaching media block while the engine reads and copies, and the window must stay responsive during that (SC-004).

## Decision
Every figure and mark in the app comes from `TakeReport` and `AggregateReport`, and the app never reads `Analysis.result`.
From an `Analysis` it reads only the id, state, progress, versions, `result_digest`, and the outcome and its reason where the rating gate allows.
A test guards this with a search of the app's sources.

The blocking calls (`import_score`, `attach_source`) run through `gio::spawn_blocking`, and the GLib main context awaits the result.
All other engine calls run on the UI thread, which the engine contract allows because they return within milliseconds.
Progress is polled with `glib::timeout_add_local` every 200 ms, and only while an analysis is queued or running.

Several chosen files become takes at once, labelled with their file names.
One sequential task attaches them in order, and the engine's single worker then analyses them in turn, so waiting takes show as queued.

## Alternatives considered
- **Read `Analysis.result` and gate it in the app**: a second implementation of the gate, which a later page can forget.
- **Gate `Engine::analysis` in the engine**: it changes 1.0 behaviour that the CLI relies on.
- **Events or callbacks from the engine**: the silence rule rules out any push of derived data, and polling needs no new engine surface.
- **A thread pool in the app**: more concurrency than the single engine worker can use, and competing reads of large files.

## Consequences
- The gate holds by construction: a page that shows a report cannot show more than the engine released.
- The app has no thread pool of its own, and each take's media is copied one file at a time.
- Progress can lag by up to 200 ms, and nothing is polled while the engine is idle.
- The engine's analysis result stays unused by the app, so any figure the app needs must first be added to a report.

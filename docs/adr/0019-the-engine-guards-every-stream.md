# 0019. The engine guards every stream, and a failing stream leaves no partial analysis

- Status: Accepted
- Date: 2026-12-14
- Feature: 005-io-module

## Context
The engine now reads audio from sources it did not write: a file source, an in-memory test source, a future capture source, a client's own source.
The size and duration limits and the stream's consistency cannot depend on a source being well-behaved.
Container durations of real files are only estimates, and before the split a decode that came out a little short or long was accepted.

## Decision
Sources enforce the limits at `prepare`, and the engine repeats the duration check for every kind of source (`too_long`).
While reading, the engine stops at `max_media_seconds × 22 050` samples plus one chunk, with a `too_long` verdict, so an unbounded source cannot exhaust memory.
It checks the stream's format once and every chunk for non-empty and finite values.

A source may promise an exact length (`exact_samples`).
Memory sources do, and a later capture source will.
The engine then requires exactly that many samples.
The file source never promises one, so a short or long decode of a real file stays accepted.

Any stream failure, early end, length mismatch or format violation ends the analysis `not_analysable` with reason code `source_failed`, with no result stored and the take kept.
`attach_source` reads no audio, so such failures show up in the analysis, not at attach.
`decode_error` is unchanged for undecodable media, and `too_long` keeps its own code.

## Alternatives considered
- **Trust the source's own limits**: a client-supplied source could exhaust memory or feed mixed content.
- **Enforce the container's announced duration for files**: container durations are estimates, so previously accepted recordings would be rejected and results would change.
- **Fail the take at attach when a stream will not deliver**: attach reads no audio (the silence rule for live sources), so it cannot know.
- **Keep a partial analysis of a truncated stream**: partial results would read as findings about the performance.

## Consequences
- Any source, including a foreign one, is held to the same rules, and `verify_stream` lets its author check them in a test.
- A recording the player can see as unusable has the same status as other unusable recordings (`not_analysable`), and nothing partial is stored.
- Analysis progress is samples read over the expected total, capped at the decode stage's share.

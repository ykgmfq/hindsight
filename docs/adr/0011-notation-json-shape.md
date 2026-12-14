# 0011. Notation JSON is flat, reuses the structure's types, and leaves out what has no score note

- Status: Accepted
- Date: 2026-12-14
- Feature: 001-headless-backend

## Context
The notation is a public type and the API is additive-only within 1.x (ADR 0002), so a field that is optional or loosely typed cannot be tightened later.
Clients are a webview and scripts, so the shape should be easy to read without tagged unions.
The notation must agree with the score's structure (barlines, time signatures, fingerings).

## Decision
- A notation element has `kind: "rest" | "chord"` plus `whole_measure: bool`, not an enum carrying data.
- A mid-measure change is `{offset, attributes}`, not a tuple.
- `Barline`, the exact-time `Rational`, the fingering form and `TimeSignature` are the same types the structure uses, so both agree by construction.
  `TimeSignature` has its own schema definition for that reason.
- `NoteHead.note_id` is a required string, not optional.
- Elements are sorted by offset, then by voice in order of first appearance, then by document order.
  A grace note takes the offset of the note it precedes and has duration 0.
  A chord is one element with several heads in document order.
- `NoteHead.written` is the pitch as written, so `ScoreNote.pitch` keeps its meaning of pitch after `<transpose>`.
- Unpitched notes are skipped and stay out of `notes`.
- `hindsight score` prints a bare `Score`.
  With `--notation` it prints `{"score": Score, "notation": Notation}`, a separate wrapper type.

## Alternatives considered
- **Serde-tagged enums for element kinds**: harder to consume in JavaScript.
- **One flat head list per measure**: loses chord grouping and beams.
- **Document order, with clients sorting**: every client repeats the work, and a second voice would come after the whole first voice, which is useless for drawing across voices.
- **An optional `note_id` for unpitched heads**: an additive-only API could never make it required again, and unpitched notes are left out anyway.
- **Drawing unpitched notes as rests**: misleading.
- **A `notation` key on `Score`**: `Engine::score` does not return it, it would change the existing schema's meaning, and `Score` forbids unknown properties.

## Consequences
- Clients need no union handling, and notation and structure cannot drift on barlines, time or markings.
- A skipped unpitched note leaves a gap in offsets, which a client draws as nothing.
  Cello scores have no unpitched notes in practice.
- The default output of `hindsight score` stays valid for 1.x, and both documents validate against their own schema.
- Anything added to the notation later must be additive and optional.

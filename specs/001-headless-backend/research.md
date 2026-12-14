# Research: API 1.1.0 (written notation, report itemisation)

All decisions below concern the delta only. The original stack and algorithm decisions are in ADRs 0001 to 0009 and are not revisited.
The detailed needs come from the desktop app's requirements document `specs/002-desktop-app/contracts/engine-api-1.1.md` (on the desktop-app branches), which this plan merges into the 001 contract.

## R1. Where the notation is built

- **Decision**: build it inside the existing MusicXML pass (`PartParser`), which already walks `<attributes>`, `<note>`, `<barline>`, in document order and tracks offsets, ties and voices. `Parsed` gains `notation: Vec<NotationMeasure>`. Import stores it with the score.
- **Rationale**: FR-027 says the file is not read again and the notation comes from the same reading as the structure. Linking needs the ids the parser assigns to notes (`m12-v1-n3`) and its open-tie table, which only exist during this pass. A second pass would have to reproduce them.
- **Alternatives**: a second walk over the retained XML tree (duplicates id and tie logic, and the tree is dropped after import); deriving notation from `ScoreNote` alone (loses rests, beams, stems, clefs and written accidentals).

## R2. Types and JSON shape

- **Decision**: new module `score::notation`, re-exported at the crate root like `score::model`. JSON is flat and snake_case:
  - `ElementKind` becomes `kind: "rest" | "chord"` plus `whole_measure: bool`, instead of an enum carrying data, so clients need no tagged union.
  - A mid-measure change is `{offset, attributes}`, not a tuple.
  - `Barline`, `Rational`, the fingering form and `TimeSignature` are reused, so the notation and the structure agree by construction. `TimeSignature` gets its own `$defs` entry, since `Measure` had it inline.
  - `NoteHead.note_id` is a plain string. The handoff made it optional for unpitched heads, but unpitched notes are left out (R4), and an additive-only API cannot tighten an optional field later.
- **Rationale**: the handoff said names may be refined and content may not. The shape above carries all of its content.
- **Alternatives**: serde-tagged enums (harder to read in JS); one flat head list per measure (loses chord grouping and beams).

## R3. Element order and offsets

- **Decision**: elements are sorted by offset, then by voice (in order of first appearance), then by document order. A grace note takes the offset of the note it precedes and duration 0. A chord is one element with several heads, in document order.
- **Rationale**: a renderer lays out left to right and needs a stable order. Document order alone would put a second voice after the first, which is useless for drawing across voices.
- **Alternatives**: keep document order and let the client sort (every client would repeat the work).

## R4. What is left out

- **Decision**: elements outside FR-027 are skipped without error: slurs, dynamics, articulations, ornaments, lyrics, directions, text, cue notes (also left out of `notes`), and unpitched notes (also left out of `notes`).
- **Rationale**: the linking rule says every head links a score note, and none exists for these. Cello scores have no unpitched notes in practice. A skipped unpitched note leaves a gap in offsets, which a client draws as nothing.
- **Alternatives**: draw unpitched notes as rests (misleading).

## R5. Linking heads to notes

- **Decision**: when the parser creates a `ScoreNote`, it records its id on the head being built. For a note with `<tie type="stop">`, the parser's existing open-tie table gives the note it continues; the head gets that note's id and `continuation = true`. A head with `tie_start` and `tie_stop` (a tie in the middle of a chain) is a continuation too.
- **Rationale**: the score model already merges tied notes into one `ScoreNote` with the summed duration, so a continuation has no note of its own. The property to test is the one in the spec: each note has exactly one head with `continuation = false`.
- **Alternatives**: give every head its own note (breaks alignment and every existing count).

## R6. Written pitch versus transposed pitch

- **Decision**: `NoteHead.written` is the `<pitch>` element as in the file. `ScoreNote.pitch` keeps its existing meaning (the score's analysis pitch, after `<transpose>`).
- **Rationale**: a renderer draws what is written. The existing `special_notes` fixture carries a transpose, so the difference is testable.

## R7. Report itemisation is derived at report time

- **Decision**: `missed`, `extra`, `jumps` and `attempt` are computed in `report::take` from the stored `AnalysisResult` and the score structure. `AnalysisResult` and `analysis_version` do not change.
- **Rationale**: every input is already in the result: `missed_event_indices`, `extra_notes` (with measured pitch), `matches` (with event index and onset) and `alignment.jumps` (with event indices). Changing the result would change digests and force a version bump (ADR 0007) for no new measurement.
- **Rules**:
  - *missed*: one entry per index in `missed_event_indices`. Note id is the first of the event's `note_ids`. Measure, beat, section and pass come from the event, as in `report_notes`.
  - *extra pitch*: nearest semitone to `measured_cents - tuning_offset_cents`, spelled with sharps (`F#3`). Sharps only, because a played note has no written spelling.
  - *extra after_note_id*: the matched note with the latest onset before the extra note's onset, or `None`.
  - *jumps*: kind and time as in the analysis. `from_note_id` and `to_note_id` are the first note ids of `from_event` and `to_event`, and the measure numbers come from those events' measure occurrences.
  - *attempt*: matches taken in onset order. A match's attempt is 1 plus the number of earlier matches with the same `event_index`.
- **Alternatives**: store the lists in the analysis result (version bump); compute attempts from jump positions (breaks for several restarts).

## R8. Ear training and low confidence

- **Decision**: no new code path. The lists are fields of `TakeReport`, so the existing gate returns `RatingRequired` before they exist. The existing low-confidence and not-analysable branches build the report with empty vectors, as they do for `notes`.
- **Rationale**: FR-028 says the lists "fall under the ear-training rule of FR-018" and are empty in those outcomes. Reusing the one report builder keeps a single place to get this right.

## R9. CLI shape for `--notation`

- **Decision**: without the flag, `hindsight score` prints a bare `Score`, as before. With `--notation` it prints `{"score": Score, "notation": Notation}` (`$defs/ScoreWithNotation`).
- **Rationale**: the default output must not change in 1.x. A wrapper keeps both documents valid against their own schema (`Score` forbids unknown properties).
- **Alternatives**: add a `notation` key to `Score` (not what `Engine::score` returns, and it would change the existing schema's meaning).

## R10. Test fixtures

- **Decision**: add `notation_elements.musicxml` through `gen_scores.py`. Existing fixtures already cover ties, chords, grace notes, tuplets, dots, transpose, endings and repeats. They lack beams, stems, written accidentals, whole-measure rests, a clef change inside a measure, key and time changes, and slurs and dynamics that must be ignored. The new file has one of each, with the expected notation written out by hand in the test, not produced by the code under test.
- **Performance fixture**: the 3,000-note case is generated inside `perf.rs` by repeating measures, so no large file is committed.

## R11. Version

- **Decision**: `API_VERSION` and the schema `$id` become 1.1.0. `analysis_version` stays. The reference version stays.
- **Rationale**: spec stability rules: new method and new fields are a minor change, and results are versioned separately.

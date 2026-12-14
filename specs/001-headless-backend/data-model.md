# Data model: API 1.1.0 additions

Only what is new in 1.1.0 is described.
The existing entities (Score, Take, Analysis, Report, Self-rating, Settings) are in the spec's [Key entities](./spec.md#key-entities).
The JSON form of every type is normative in [contracts/hindsight-types.schema.json](./contracts/hindsight-types.schema.json), and the Rust signatures in [contracts/engine-api.md](./contracts/engine-api.md).

## Notation (read-only view of a Score)

```text
Score ──1:1── Notation ──1:n── NotationMeasure ──1:n── NotationElement ──0:n── NoteHead ──n:1── ScoreNote
                                  │                         ├── 0:n Beam
                                  │                         ├── 0:1 Tuplet
                                  │                         └── 0:1 Grace
                                  ├── 0:1 Attributes (Clef, KeySignature, TimeSignature)
                                  ├── 0:n MidAttributes (offset + Attributes)
                                  └── 0:2 Barline (reused from Measure)
```

| Entity | Fields | Rules |
|---|---|---|
| **Notation** | `api_version`, `score_id`, `part_id`, `measures` | Created at import with the score, never changes. `measures` has the length, order, `index` and `number` of `Score.measures`. |
| **NotationMeasure** | `index`, `number`, `attributes?`, `mid_attributes`, `barline_left?`, `barline_right?`, `elements` | `attributes` holds changes taking effect at the measure start and is never null for index 0. `barline_*` equal those of the same `Measure`. |
| **Attributes** | `clef?`, `key?`, `time?` | A field is null when it does not change. |
| **Clef** | `sign` (G, F, C), `line`, `octave_change` | Bass = F/4, tenor = C/4, treble = G/2, treble 8vb = G/2 with -1. |
| **KeySignature** | `fifths`, `mode?` | Sharps positive. |
| **NotationElement** | `voice`, `offset`, `duration`, `kind` (rest, chord), `whole_measure`, `note_type?`, `dots`, `tuplet?`, `grace?`, `stem?`, `beams`, `heads` | Time in exact quarter notes. Grace: duration 0, offset of the note it precedes. `heads` empty exactly when `kind = rest`. `whole_measure` only for rests. Order: offset, then voice, then document order. |
| **NoteHead** | `written`, `accidental?`, `tie_start`, `tie_stop`, `note_id`, `continuation`, `string?`, `fingering?` | See linking below. `string` and `fingering` equal the markings read for the linked `ScoreNote`. |
| **WrittenPitch** | `step`, `alter`, `octave` | As in the file, before `<transpose>`. |
| **Tuplet** | `actual`, `normal`, `bracket_start`, `bracket_stop` | |
| **Beam** | `level` (1 and up), `kind` (begin, continue, end, forward_hook, backward_hook) | |

### Linking invariant

For every `ScoreNote` n of the score:

1. exactly one head h has `h.note_id = n.id` and `h.continuation = false`;
2. every other head with `note_id = n.id` has `continuation = true`, and lies in a later element, joined to n by a chain of ties;
3. no head has a `note_id` outside `Score.notes`.

Cue notes, unpitched notes and rests have no score note, so cue and unpitched notes produce no element, and rests produce elements with no heads.

### Lifecycle

Built once during `import_score`, from the same parse as the structure, and stored in the score record.
No state transitions.
`set_review_status` does not touch it.

## Report additions

```text
TakeReport ──0:n── ReportMissed
           ──0:n── ReportExtra
           ──0:n── ReportJump
           ──0:n── ReportNote (+ attempt)
```

| Entity | Fields | Derived from | Rules |
|---|---|---|---|
| **ReportMissed** | `note_id`, `measure_number`, `beat`, `section_id`, `pass` | `AnalysisResult.missed_event_indices` and the unfolded event | One per missed event. `note_id` is the first note of the event. `len = counts.missed`. |
| **ReportExtra** | `onset_seconds`, `pitch`, `after_note_id?` | `AnalysisResult.extra_notes`, the tuning offset, `matches` | `pitch`: nearest semitone after removing the tuning offset, sharps only. `after_note_id`: matched note with the latest onset before this one, else null. `len = counts.extra`. |
| **ReportJump** | `kind`, `at_seconds`, `from_note_id?`, `to_note_id?`, `from_measure_number`, `to_measure_number` | `AlignmentInfo.jumps` and the unfolded events | Order of the analysis. |
| **ReportNote.attempt** | integer from 1 | `matches` in onset order | 1 + the number of earlier matches with the same `event_index`. |

### Validation rules

- All four are empty (and `attempt` absent with the notes) when the outcome is `low_confidence` or `not_analysable`.
- With ear training on and no rating, none of them is returned: `take_report` fails with `rating_required`.
- Building the report twice from the same analysis and score gives equal lists (only the report id and timestamp differ).
- Analysis results, digests, `analysis_version` and the reference version are unchanged.

## CLI output

| Command | Output |
|---|---|
| `hindsight score PATH` | `$defs/Score`, unchanged |
| `hindsight score PATH --notation` | `$defs/ScoreWithNotation`: `{score, notation}` |
| `hindsight run ...` | `$defs/RunOutput`, whose `TakeReport`s now include the new fields |

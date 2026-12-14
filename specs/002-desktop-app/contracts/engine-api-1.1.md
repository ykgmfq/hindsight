# Contract: engine additions the desktop app needs (API 1.1.0)

**Status**: Requirements handed to a separate engine run, which must merge before the app's notation and report tasks start.
**Base**: [001 engine API 1.0.0](../../001-headless-backend/contracts/engine-api.md).
That run merges these additions into the 001 contract and `hindsight-types.schema.json`, bumps `API_VERSION` to `1.1.0`, and updates the public-API snapshot.
This file then becomes history, and the 001 contract stays the single source.

All additions are additive under the 001 stability rules: a new method, new response types, and new fields on response types.
No existing signature, field or behaviour changes.

## A. `Engine::notation`: the score as written, for drawing

```rust
impl Engine {
    /// The written notation of the score's cello part, from the same parse as `score()`.
    /// Non-blocking. Errors: `NotFound`.
    pub fn notation(&self, id: &ScoreId) -> Result<Notation, Error>;
}
```

### Types (normative shape; names may be refined by the engine run, not the content)

```rust
pub struct Notation {
    pub api_version: String,
    pub score_id: ScoreId,
    pub part_id: String,
    pub measures: Vec<NotationMeasure>,        // same order and indices as ScoreStructure.measures
}

pub struct NotationMeasure {
    pub index: usize,                          // = Measure.index
    pub number: String,                        // = Measure.number
    pub attributes: Option<Attributes>,        // changes taking effect at the start of this measure; always Some for index 0
    pub mid_attributes: Vec<(Rational, Attributes)>, // changes inside the measure (offset in quarters), rare (clef changes)
    pub barline_left: Option<Barline>,         // = Measure.barline_left (types reused)
    pub barline_right: Option<Barline>,        // = Measure.barline_right
    pub elements: Vec<NotationElement>,        // document order within each voice; voices interleaved by offset
}

pub struct Attributes {
    pub clef: Option<Clef>,
    pub key: Option<KeySignature>,
    pub time: Option<TimeSignature>,           // existing type
}

pub enum ClefSign { G, F, C }
pub struct Clef { pub sign: ClefSign, pub line: u8, pub octave_change: i8 }  // bass = F/4, tenor = C/4, treble = G/2, treble-8vb = G/2/-1
pub struct KeySignature { pub fifths: i8, pub mode: Option<String> }

pub struct NotationElement {
    pub voice: String,
    pub offset: Rational,                      // quarters from measure start; grace notes take the offset of the note they precede
    pub duration: Rational,                    // quarters; 0 for grace notes
    pub kind: ElementKind,                     // Rest { whole_measure: bool } | Chord (one or more heads)
    pub note_type: Option<NoteType>,           // MusicXML <type>: whole, half, quarter, eighth, 16th, 32nd, 64th; None → derive from duration
    pub dots: u8,
    pub tuplet: Option<Tuplet>,                // { actual: u32, normal: u32, bracket_start: bool, bracket_stop: bool }
    pub grace: Option<Grace>,                  // { slash: bool }
    pub stem: Option<StemDirection>,           // MusicXML <stem>: up | down | none
    pub beams: Vec<Beam>,                      // { level: u8, kind: Begin | Continue | End | ForwardHook | BackwardHook }
    pub heads: Vec<NoteHead>,                  // empty for rests
}

pub struct NoteHead {
    pub written: WrittenPitch,                 // { step: Step, alter: i32, octave: i32 } as written, before <transpose>
    pub accidental: Option<Accidental>,        // only when MusicXML <accidental> is present: sharp, flat, natural, double-sharp, flat-flat, …
    pub tie_start: bool,
    pub tie_stop: bool,
    pub note_id: Option<String>,               // the ScoreNote.id this head belongs to; None only for unpitched heads the engine does not keep
    pub continuation: bool,                    // true for a tied head after the first: it belongs to note_id, which starts earlier
    pub string: Option<u8>,                    // 1–4, = the marking read for ScoreNote.string
    pub fingering: Option<Fingering>,          // existing type
}
```

### Behaviour

- **Single source**: it is built in the same pass as `ScoreStructure`, from the bytes read at import.
  There is no second read of the file.
- **Scope**: the elements listed in FR-004 only.
  Dynamics, slurs, articulations, ornaments, lyrics, directions and text are not included, and their presence never fails the call.
  Cue notes are left out, as in the existing parse.
- **Linking** (the property the app relies on):
  - Every `ScoreNote` in `score(id).notes` is linked by exactly one `NoteHead` with `note_id = Some(id)` and `continuation = false`.
  - Every tied continuation of that note links the same id with `continuation = true`.
  - No head links an id that is not in `notes`.
- **Inconsistent scores**: `notation` works for scores with `consistency.consistent = false`, so the app can show the score with its issues (FR-007).
- **Determinism**: identical score bytes and part give an identical `Notation`.

### Required engine tests

- Notation is returned for every fixture in `tests/fixtures/scores`, and validates against the new schema.
- The linking property holds on every fixture, including tied notes, chords (`double_stops`), grace notes, and repeats with endings.
- Clef, key and time changes; whole-measure rests; beams, tuplets and dots; explicit accidentals; and repeat barlines with volta numbers are each covered by at least one assertion.
  New fixtures are added where the existing ones lack an element.
- Non-blocking: `notation` on a 3,000-note score returns in under 10 ms in release, so it can be called on the UI thread.

## B. `TakeReport`: everything FR-016 shows, so the app never reads `Analysis.result`

New fields on `TakeReport`.
Each is empty for `low_confidence` and `not_analysable`, like `notes`.

```rust
pub struct TakeReport {
    // … existing fields …
    pub missed: Vec<ReportMissed>,
    pub extra: Vec<ReportExtra>,
    pub jumps: Vec<ReportJump>,
}

pub struct ReportMissed {
    pub note_id: String,
    pub measure_number: String,
    pub beat: Rational,          // unfolded beat, as ReportNote.beat
    pub section_id: String,
    pub pass: usize,
}

pub struct ReportExtra {
    pub onset_seconds: f64,
    pub pitch: String,                         // nearest written pitch name to the measured f0, e.g. "F#3"
    pub after_note_id: Option<String>,         // the latest matched note before it; None if before the first
}

pub struct ReportJump {
    pub kind: JumpKind,                        // existing: restart | skip_forward
    pub at_seconds: f64,
    pub from_note_id: Option<String>,
    pub to_note_id: Option<String>,
    pub from_measure_number: String,
    pub to_measure_number: String,
}
```

And one field on `ReportNote`:

```rust
pub struct ReportNote {
    // … existing fields …
    pub attempt: usize,                        // 1-based: which play-through of this note's unfolded event this is (>1 after a restart)
}
```

### Behaviour

- The new data comes from the same analysis as the rest of the report, under the same rules.
  It is not returned before a rating when ear training is on (`RatingRequired`).
- The counts are consistent: `counts.missed == missed.len()` and `counts.extra == extra.len()`.
- A report record built before the upgrade does not exist, since state is in memory only, so no migration is needed.

### Required engine tests

- The count-consistency rules hold on all report fixtures.
- On `scale_g_major_restart`, `jumps` contains the restart, with its measures and the attempt numbers on the notes replayed after it.
- The ear-training gate covers the new fields (the existing `ear_training_engine` tests extended).

## What the app does not need

- **Events or callbacks for progress**: the app polls (research R9).
- **Persistence**: none in this feature.
- **A gate on `Engine::analysis`**: the app never reads `Analysis.result` (research R4).

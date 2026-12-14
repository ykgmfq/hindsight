# Cellist review of the notation goldens

Checks SC-009 (every element of FR-004 drawn as written) and SC-010 (every mark's direction readable without colour) from the [spec](../../../../specs/004-notation-renderer/spec.md).
Run it before a release and whenever a golden changes.
A reviewer needs to read cello music, not to know the code.

## What to open

Open the SVGs in `../golden/` in a browser, next to the source score opened in MuseScore or similar.
Names follow `<fixture>[-<width>][-<variant>].svg`.

| Part | Goldens | Source scores |
|---|---|---|
| 1. Layout at 1000 px | `<fixture>-1000.svg` for every fixture | `../fixtures/scores/*.musicxml` (see its README for what each covers), and the engine fixtures in `crates/hindsight-core/tests/fixtures/scores` |
| 2. Layout at 360 px | `<fixture>-360.svg` for every fixture | the same |
| 3. Mark directions | the greyscale goldens `dense_marks-1000-grey-tier1.svg` to `-tier4.svg` (one per size tier) and `endings-1000-marks-jumps-grey.svg` (jumps) | none: do not open the colour versions |

Skip `-room` goldens: they differ from the plain ones only by spacing for marks.

## Part 1 and 2: check against the source score

For every fixture, compare each element below with the score.
Fixtures whose README row names an element are where to look hardest, but check every fixture.
Report anything that a cellist would play differently from the score.

| Element | Check |
|---|---|
| Pitch | Each head is on the right line or space for its clef, with the right ledger lines; accidentals match the score and the key (none repeated within a measure, none on a tied continuation). |
| Rhythm | Head type, dots, flags, beam groups and levels, and tuplet numbers (with bracket where written) give the written durations. Stems point as the score says, or by the middle-line rule. |
| Clef | The right clef (bass, tenor, treble, treble 8vb) at the start of every system and at each change, including mid-measure ones; pitches read correctly after a change. |
| Key | The right accidentals in the right order at each system start; a change cancels with naturals where accidentals are removed. |
| Time | The right numbers at the start and at each change, and not repeated at system starts. |
| Barlines | Regular, double and final barlines where written, none missing at system ends. |
| Repeats | Start and end repeat signs with dots on the right side; back-to-back pairs read as written, including where a system breaks. |
| Endings | Brackets with the right numbers, over the right measures, closed or open as written; one that crosses a system break is continued. |
| String numerals | I to IV above the right note, between the note and the room for marks, not touching anything. |
| Fingerings | 0 to 4 and the thumb sign on the right note, in the right order on chords. |
| Ties | Each tie joins the right two heads; across a barline or system break it is two halves; an unfinished tie is not joined to the wrong note. |
| Tuplets | Number and bracket cover exactly the notes in the group, including rests. |
| Grace notes | Smaller, before the right note, slashed only where the score slashes; several in a row beam as written. |
| Rests | Right type and position; whole-measure rests centred in the measure, whatever the time signature; an empty measure shows nothing odd. |
| Measure numbers | The score's own number at the start of every system but the first (for example `0` for a pickup, `12a`). |
| Left out | In `ignored`, dynamics, slurs, articulations, ornaments, lyrics and text are absent, and it looks identical to `ignored_plain`. |

Also look for what no list names: colliding symbols, a symbol cut off at the edge, and a measure squeezed so tight that it is hard to read.
At 360 px a system holds fewer measures; check that nothing is lost, only moved to the next system.
`inconsistent` and `wide_measure` are expected to look odd (drawn as written); they must still be complete.

## Part 3: name the direction of every mark

Open each greyscale golden and, for every mark, say its direction from its shape and position only, before looking at the answer in the test that made the golden.
A direction is correct only if named without hesitation; "probably" counts as a miss.

| Mark | Where it sits | Direction to name | How to tell |
|---|---|---|---|
| Triangle | above the note | up or down | The point is at the top (up) or at the bottom (down). |
| Chevron | below the note | left or right | The point faces left or right. |
| Solid ring | around the head | none (say "ring") | Unbroken line. |
| Dashed ring | around the head | none (say "dashed ring") | Broken line. |
| "+" | after the note, at the top staff line | none (say "plus") | Cross, between two notes, or before the first one. |
| Jump arrow | above the measure it starts from | back or forward | The arrowhead is at the left end (back) or the right end (forward). |

Also check:
- no mark is mistaken for another kind;
- the four size tiers can be told apart by size alone in each mark kind;
- a mark stays clear of every fingering, string numeral, ledger line, beam and tie.

SC-010 needs 100%: one wrong direction is a failure.
Fix the drawing and re-bless the goldens, then repeat Part 3 on the new images.

## Sign-off

One row per fixture or golden group.
Result is `pass`, or `fail` with what was misread in the notes.
A fixture is signed off only on its current golden; a changed golden voids its row.

| Reviewer | Date | Fixture or golden | Result | Notes |
|---|---|---|---|---|
| Dennis M. Pöpperl | 2026-12-14 | all goldens (Parts 1 to 3) | pass | No misreadings. |

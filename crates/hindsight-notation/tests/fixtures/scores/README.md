# Notation fixtures

Focused MusicXML scores for the notation renderer's tests: one per element of FR-004 and per spec edge case.
Every file is a single cello part with no OMR sidecar, so tests import it with provenance `hand_authored`.
All are written by `gen_scores.py` (run with `uv run --no-project python gen_scores.py` in this directory).
The generator only saves typing XML and checks that every measure adds up to its time signature (except where listed below); the expected drawing of each score is reviewed in its golden under `../../golden/`, never produced by the code under test.
The engine's own fixtures in `crates/hindsight-core/tests/fixtures/scores` are laid out too.

| File | Covers |
|---|---|
| `clefs.musicxml` | bass, tenor, treble, treble 8vb (`clef-octave-change` -1); changes at a measure start, on a beat and between eighths |
| `keys_times.musicxml` | keys from 7 flats to 7 sharps incl. one minor; changes to fewer accidentals (cancelling naturals), sharps to flats; time changes (3/8 to 12/8, 2/2, 5/4), alone and with a key change |
| `durations.musicxml` | breve to 128th notes and rests; single and double dots; whole-measure-length notes (breve, dotted breve, dotted and double-dotted whole); unusual time signatures (1/4 to 12/4) |
| `beams.musicxml` | eighth to 32nd beams, several levels, forward and backward hooks, steep groups (slope clamp), explicit stems, flags on unbeamed notes, beamed chords |
| `tuplets.musicxml` | beamed and unbeamed triplets with and without brackets, sextuplets, quintuplets, a half-note triplet, triplets with rests |
| `ledger_lines.musicxml` | thumb-position notes high in treble (up to E7), low C and below in bass (down to F1), above the bass staff, tenor and treble 8vb, chords across the staff edge |
| `accidentals.musicxml` | derived and printed accidentals (sharp, flat, natural, double), `other`, memory per step and octave, ties across a barline and over three measures (no accidental on the continuation), key signatures |
| `double_stops.musicxml` | dyads, seconds, a cluster, three- and four-note chords, accidentals side by side, beamed and tied double stops, explicit stems |
| `grace.musicxml` | grace notes with and without slash, several before one note (beamed and not), before a chord, with accidentals |
| `two_voices.musicxml` | two voices with default and explicit stems, shared offsets, unison and second, rests at the same offset, whole-measure rests in one voice, dotted rhythms, chords |
| `ties.musicxml` | ties within a measure, across a barline, an unfinished tie followed by another note, a chain tied over 12 consecutive barlines (so a system break at 360 px always falls in a tie), an unfinished tie at the end |
| `barlines_repeats.musicxml` | regular, double and final barlines; start and end repeats, six back-to-back end/start pairs (so one falls at every system break), a repeat with `times` |
| `endings.musicxml` | first and second endings, closed (`stop`) and open (`discontinue`), a first ending over six measures (a bracket over a system break), single-measure endings, a third ending |
| `markings.musicxml` | string numerals I-IV and fingerings 0-4 and thumb, alone and together, on chords |
| `ignored.musicxml` | dynamics, wedges, slurs, articulations, ornaments, lyrics and text, which must not be drawn |
| `ignored_plain.musicxml` | `ignored` without those elements; both must give the same layout (FR-005) |
| `rests_empty.musicxml` | whole-measure rests in 3/4, 4/4, 2/2 and 6/8, an empty measure (measure 5, no content), rest-only passages |
| `inconsistent.musicxml` | under- and overfull measures (measures 2, 3 and 5 to 10), a short second voice, a short whole-measure rest; the only fixture with inconsistent measures besides the empty one in `rests_empty` |
| `wide_measure.musicxml` | a measure of 32 thirty-second notes and one of 16 sixteenth chords, all with accidentals, each wider than 360 px |
| `narrow_eighths.musicxml` | measures of eight eighths with naturals and double sharps in a seven-sharp key (SC-005) |
| `dense_marks.musicxml` | dense passages with ledger lines, beams, fingerings, string marks and thumb, on notes and chord heads, for the mark goldens |

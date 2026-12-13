# Score fixtures

Small MusicXML scores for the engine's tests. Most are written by `gen_scores.py` (run with
`uv run --no-project python gen_scores.py` in this directory). The generator only saves typing
XML; the expected structure of each score is written out by hand in the tests and in
`../truth/*.json`, never produced by the code under test.

| File | Used for |
|---|---|
| `scale_g_major.musicxml` | 16 bars of 4/4 G major scale, some notes with string and fingering markings |
| `bad_measure.musicxml` | the same piece with measure 5 overfull |
| `scale_g_major_edited.musicxml` | same title, changed content (name conflict) |
| `omr_piece.mxl`, `omr_piece.omr.json` | OMR sidecar detection |
| `omr_bad.omr.json` | a sidecar missing `tool_version` |
| `repeats_endings.musicxml`, `repeats_jumps.musicxml` | unfolding (expected order in `../truth/`) |
| `unfold_broken.musicxml` | a D.S. with no segno: written-order fallback |
| `special_notes.musicxml` | ties, chord, grace, ornament, harmonic, tuplet, transpose, divisions change |
| `multipart.musicxml`, `ambiguous_parts.musicxml` | part selection |
| `sections_marked.musicxml` | section derivation |
| `double_stops.musicxml` | analysis (scenario 3.5): D major, 12 bars of 4/4, 10 double-stop events (20 simultaneous notes) among 30 single notes |
| `other_piece.musicxml` | analysis (scenario 3.7): "Wandering Song", E minor 3/4, 12 bars, 34 notes with leaps and dotted rhythms, played against another score to test low confidence |
| `etude_marked.musicxml` | reports (US4): "Etude in D", 12 bars of 4/4 in three sections (rehearsal marks A, B, C), 82 notes. 51 carry a string marking and 49 a fingering; ten are C#4 (eight on the A string right after a shift, two unmarked); every subdivision occurs (beat, 1/2, 1/4, 3/4, 1/3, 2/3) |
| `suite_prelude.musicxml` | analysis (SC-002): G major 4/4, 40 bars of 16 sixteenths, 640 notes, one broken-chord figure per bar |

## Building `omr_piece.mxl`

The sources are in `src/omr_piece/`. The `.mxl` is a plain zip with the container file first:

```sh
cd src/omr_piece
zip -X ../../omr_piece.mxl META-INF/container.xml score.xml
```

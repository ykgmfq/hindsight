# Score fixtures

Small MusicXML scores for the engine's tests.
Most are written by `gen_scores.py` (run with `uv run --no-project python gen_scores.py` in this directory).
The generator only saves typing XML; the expected structure of each score is written out by hand in the tests and in `../truth/*.json`, never produced by the code under test.

| File | Used for |
|---|---|
| `scale_g_major.musicxml` | G major scale, some notes with string and fingering markings |
| `bad_measure.musicxml` | the same piece with measure 5 overfull |
| `scale_g_major_edited.musicxml` | same title, changed content (name conflict) |
| `omr_piece.mxl`, `omr_piece.omr.json` | OMR sidecar detection |
| `omr_bad.omr.json` | a sidecar missing `tool_version` |
| `repeats_endings.musicxml`, `repeats_jumps.musicxml` | unfolding (expected order in `../truth/`) |
| `unfold_broken.musicxml` | a D.S. with no segno: written-order fallback |
| `special_notes.musicxml` | ties, chord, grace, ornament, harmonic, tuplet, transpose, divisions change |
| `multipart.musicxml`, `ambiguous_parts.musicxml` | part selection |
| `sections_marked.musicxml` | section derivation |
| `double_stops.musicxml` | analysis (scenario 3.5): double-stop events among single notes |
| `other_piece.musicxml` | analysis (scenario 3.7): "Wandering Song", leaps and dotted rhythms, played against another score to test low confidence |
| `etude_marked.musicxml` | reports (US4): "Etude in D" in three sections (rehearsal marks A, B, C); ten notes are C#4 (eight on the A string right after a shift, two unmarked); every subdivision occurs |
| `suite_prelude.musicxml` | analysis (SC-002): 40 bars of sixteenths, one broken-chord figure per bar |
| `notation_elements.musicxml` | written notation (FR-027): one of each written element, plus slurs, dynamics, articulations, text directions and a lyric that the notation ignores |

## Building `omr_piece.mxl`

The sources are in `src/omr_piece/`.
The `.mxl` is a plain zip with the container file first:

```sh
cd src/omr_piece
zip -X ../../omr_piece.mxl META-INF/container.xml score.xml
```

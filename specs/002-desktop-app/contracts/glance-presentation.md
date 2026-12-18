# Contract: `present::glance`

The only interface this feature adds. It is internal to `hindsight-app` but is the unit-tested contract between the report and the panel, so the wording rules live here once.

```text
glance(report: &TakeReport, visibility: Visibility) -> Glance
```

`visibility` is `present::gate::gate(...)`. If it is `Hidden`, the result is `Glance::default()` (all `None`): no tile, no header line, no pitch (FR-023). The header's compact line reads `glance().pitch` only.

## Concert pitch (FR-035)

| Input | Output |
|---|---|
| `tuning_offset_cents = None` | no pitch tile (not analysable, undecodable, silent) |
| `Some(c)` | `hz = round(440 · 2^(c/1200))`, `headline = "A4 ≈ {hz} Hz"` |

- Examples: `c = 0` → "A4 ≈ 440 Hz"; `c = −14` → 436; `c = +20` → 445.
- Rounding is to nearest, ties away from zero. No cents and no "440" appear in the text.
- Present for `analysed` and `low_confidence` reports (FR-018); `n = counts.matched`, shown in secondary text when above zero.
- `note` is the fixed sentence "Your concert pitch. The marks are measured against it."

## Tempo tile

Input: `tempo.section_passes` (each with `drift_percent = (end/start − 1)·100`, `n`).

| Condition | `word` | `phrase` |
|---|---|---|
| `outcome != analysed` or no passes | none | none |
| matched notes `< MIN_NOTES_FOR_TILE` (8) | "Not enough notes" | "Too few notes to judge the tempo." |
| max `|drift|` `< STEADY_DRIFT_PERCENT` (3.0) | "Steady" | "No section sped up or slowed down much." |
| largest `|drift|` is positive | "Rushing" | "Speeding up in {section}." |
| largest `|drift|` is negative | "Dragging" | "Slowing down in {section}." |

`{section}` is the pass's section name in words (for example "the second section"; a repeated section names the pass). A single-section piece says "through the piece". `n` is the matched notes in the take.

## Accuracy tile

`written = correct + wrong_pitch + missed`.

| Condition | `figure` | `phrase` |
|---|---|---|
| not analysed or `written == 0` | none | none |
| `written < MIN_NOTES_FOR_TILE` | "Not enough notes" | "Too few notes to judge accuracy." |
| otherwise | "{correct} of {written}" | "notes played as written." plus, for each non-zero count, "{missed} missed", "{wrong_pitch} wrong pitch", "plus {extra} extra", joined with commas, largest first |

## Left-out line

`excluded = counts.excluded`. If `simultaneous + grace + ornament + harmonic + rhythm_unfitted == 0`, the line is absent. Otherwise "{total} notes left out: {reasons}", reasons being the non-zero ones in the engine's order ("double stops", "grace notes", "ornaments", "harmonics", "rhythm not fitted"), singular "note" for one.

## What it does not do

- It never reads anything but the report: no recomputation of deviations, no new analysis.
- It never shows a table or a list of sections, passes, notes or categories (FR-034).
- It adds no comparison to a standard pitch.

## Tests (`tests/present/glance.rs`)

One case per row above, plus: a hidden gate gives nothing; a low-confidence report gives only the pitch tile and the status; the three thresholds are named constants and the tests refer to them, so tuning them from usability testing changes one line.

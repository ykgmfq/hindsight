# Contract: `present::onset`

Turns the engine's onset deviation in quarter-note beats into the wording, tiers and bylines of FR-036. Pure and widget-free, like `present::glance`; the marks, the note details, the screen-reader text and the Overview all call it, so the wording and the cut-offs live here once.

```text
note_fraction(beats: f64) -> OnsetFigure      // one note
spread_fraction(beats: f64) -> SpreadFigure    // a group's standard deviation
```

Input is the engine's `ReportNote.onset_deviation_beats` or a `Stat` from `GroupStat.rhythm_beats` (quarter notes, early negative, late positive). Where the engine gives `None`, the caller shows no onset figure and calls nothing here (FR-036, last line).

## Units and constants

`f = beats / 4` is the deviation in whole notes. The cut-offs are named constants in whole notes, in one place, adjustable from the usability test (SC-008):

| Constant | Value | Meaning |
|---|---|---|
| `ON_THE_BEAT` | 1/64 | below it, no direction and no fraction |
| `GRID` | 1/32, 1/16, 1/8, 1/4 | the fractions a deviation is rounded to |
| `OVER` | 1/4 | above it, the wording names no fraction |

"Nearest" is by the arithmetic midpoints of the grid, 3/64, 3/32 and 3/16. A deviation of exactly the midpoint rounds up.

## One note (`note_fraction`)

| `abs(f)` | `tier` | `words` |
|---|---|---|
| `< 1/64` | 1 | "on the beat" (no direction) |
| `[1/64, 3/64)` | 1 | "1/32 note {early or late}" |
| `[3/64, 3/32)` | 2 | "1/16 note {early or late}" |
| `[3/32, 3/16)` | 3 | "1/8 note {early or late}" |
| `[3/16, 1/4]` | 4 | "1/4 note {early or late}" |
| `> 1/4` | 4 | "over 1/4 note {early or late}" |

- The wording never says "about" (FR-036): every figure is an approximation.
- Direction is the sign of `beats`: negative early, positive late. The chevron on the notation keeps the sign even for "on the beat" (it is the smallest chevron, as the tier-1 mark is today).
- `OnsetFigure { tier, words, direction, note }`, where `note` is the grid fraction as a `NoteValue` (1/4 `Quarter`, 1/8 `Eighth`, 1/16 `Sixteenth`, 1/32 `ThirtySecond`; none for "on the beat" and "over"), which the details use only to place the scale's marker on its tick ([detail symbols](detail-symbols.md)); no note symbol is drawn. The written fraction in `words` stays for the tooltip, the announced text and the Overview. `marks.rs` takes `tier` and `direction` from it, so a mark and its details text always agree (Deviation marks, FR-036). `MS_TIER_CUTS` is removed.
- The engine rounds a note's figure to 0.001 beats (0.00025 whole note), far below the finest cut-off (1/64 = 0.0156 whole note).

## A group (Overview)

- **Mean** (`Stat.mean`): `note_fraction(mean)` unchanged, so "1/16 note late", "on the beat".
- **Spread** (`Stat.sd`, never negative): `SpreadFigure.words` is "±1/32 note", "±1/16 note", "±1/8 note", "±1/4 note" by the same grid and midpoints, "±1/64 note" below `ON_THE_BEAT` and "over ±1/4 note" above `OVER`. It has no direction.
- A missing mean or spread shows as the dash the other figures use. `n` is the engine's `rhythm_beats.n`, shown as today.
- The engine's group statistic is rounded to 0.01 beats (0.0025 whole note), still below the finest cut-off.

## Millisecond byline

`byline(ms: f64) -> String` returns `format::ms_text` ("20 ms": the nearest 10 ms, FR-039). The caller adds it only while the session's `show_milliseconds` setting is on (default off): under the fraction in the Overview, and as ", {ms}" after the words in the details' tooltip and the announced text (there is no byline in the details); the setting applies at once to the notation's selected note, the details, the announced text and the Overview. For a group the byline is the engine's `rhythm_ms` mean and spread.

## What it does not do

- It never converts milliseconds into beats: the figure is the engine's own (FR-029 of 001), so the app and the engine cannot disagree about the tempo.
- It never reads anything but the figure it is given, and it is bypassed by the ear-training gate like every other figure: with ear training on and no rating, neither the fraction nor the byline shows (FR-023).
- It does not touch the engine's findings, which keep the engine's wording.

## Tests (`tests/present/onset.rs`)

One case per row above, with both signs and the three midpoints exactly on the boundary; "on the beat" has no direction and the mark keeps its sign; a spread of 0 reads "±1/64 note"; `beats = ±0.25` (1/16 whole note) reads "1/16 note"; the byline appears only with the setting on; the cut-offs are named constants and the tests refer to them. `tests/marks.rs` is updated so tiers follow `note_fraction` (the old millisecond tier cases go).

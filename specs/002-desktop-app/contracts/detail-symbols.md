# Contract: `present::symbols` and the details cells

Turns each figure of the selected note's details into what is drawn (a scale with its marker, a status symbol, a note symbol, a short text) and what is said (plain words for the tooltip and the screen reader), for FR-038 and FR-039. Pure and widget-free, like `present::onset`; `ui/scale_gauge.rs` and `ui/symbol_icon.rs` only draw what they are given.

```text
cents_cell(cents: Option<f64>) -> Cell
onset_cell(beats: Option<f64>) -> Cell
status_cell(status: MatchStatus) -> Cell
missed_cell() -> Cell
```

```text
Cell      { scale: Option<Scale>, symbol: Option<Symbol>, note: Option<NoteValue>, over: bool, text: String, words: String }
Scale     { kind: ScaleKind, position: f64, beyond: bool }
ScaleKind = Cents | Onset
Symbol    = Correct | WrongPitch | Missed
NoteValue = Quarter | Eighth | Sixteenth | ThirtySecond
```

The visible cell is, in order: the scale, the status symbol, `over` as a ">", the note symbol, `text`. `words` is the tooltip and the accessible description. `Cell` has no widgets and no colours. `Scale::role()` gives the palette role of the value marker (below) and `Symbol::role()` that of a status symbol.

| Symbol | Shape | Role | Used for |
|---|---|---|---|
| `Correct` | check mark | `Ink` | status |
| `WrongPitch` | solid ring | `Attention` | status |
| `Missed` | dashed ring | `Attention` | status |

The direction shapes of the earlier contract (`Sharp`, `Flat`, `Early`, `Late`, `Neutral`) are gone: the scale carries the direction (spec FR-038).

## The scale

A horizontal line of ticks with the target marker fixed in the middle and the value marker placed on it. `position` runs from -1 (left end: flat, early) to +1 (right end: sharp, late); 0 is the target. `beyond` is true when the true value lies past an end, and `position` is then exactly ±1.

| Kind | Span | Ticks (as positions) |
|---|---|---|
| `Cents` | ±50 cents | every 10 cents: ±0.2, ±0.4, ±0.6, ±0.8, ±1 |
| `Onset` | ±1/4 note | 1/32, 1/16, 1/8, 1/4 on each side: ±0.125, ±0.25, ±0.5, ±1 |

`Scale::ticks(kind)` gives the table's positions, and the span and ticks are named constants beside it (tuning, adjustable from the usability test, SC-008). The scales carry no labels.

The marker follows the **shown** figure, as the symbols did: cents at the whole-cent value (`format::cents_step`) over the span; onset at the rounded grid value of `onset::note_fraction`, so it sits on a tick and always agrees with the written fraction and the mark's tier. A figure that rounds to zero puts the marker on the target. The marks on the notation keep using the unrounded values.

The value marker's role is the direction's: `Sharp`, `Flat` (cents), `Early`, `Late` (onset), and `Ink` on the target. Colour is a second signal only: the direction is the marker's side of the target (FR-030).

## Cents

Round with `format::cents_step` (FR-039); `r` is the whole-cent value.

| Case | scale (`position`, `beyond`) | text | words |
|---|---|---|---|
| `None` | none | "–" | "" |
| `r > 0` | `min(r, 50) / 50`, `r > 50` | "+r" | "{r} cents sharp" |
| `r < 0` | `max(r, -50) / 50`, `r < -50` | "-|r|" | "{|r|} cents flat" |
| `r = 0` | 0, no | "0" | "0 cents" |

The sign is kept in the text beside the scale (spec: "the cents keep their sign"). The marker side and the sign follow the rounded value.

## Onset

Uses `onset::note_fraction(beats)`; the position is the grid value over the span; "on the beat" puts the marker on the target.

| Case | scale (`position`, `beyond`) | note | over | text | words |
|---|---|---|---|---|---|
| `None` | none | none | no | "–" | "" |
| on the beat (`abs < 1/64` note) | 0, no | none | no | "" | "on the beat" |
| grid 1/32, 1/16, 1/8, 1/4 | ±0.125, ±0.25, ±0.5, ±1; no | `ThirtySecond`, `Sixteenth`, `Eighth`, `Quarter` | no | "" | "{fraction} note early", "{fraction} note late" |
| over 1/4 | ±1, yes | `Quarter` | yes | "" | "over 1/4 note early", "over 1/4 note late" |

`words` is `OnsetFigure.words` unchanged ([onset contract](onset-presentation.md)), so the details, the tooltip and the announced text read alike. With the milliseconds preference on, the row's byline (`format::ms_text`, nearest 10 ms) sits under the cell as before.

## Status

| Status | symbol | text | words |
|---|---|---|---|
| `Correct` | `Correct` | "Correct" | "Correct" |
| `WrongPitch` | `WrongPitch` | "Wrong pitch" | "Wrong pitch" |
| missed note | `Missed` | "Missed" | "Missed" |

The status word stays visible (clarification of 2026-12-19, spec FR-038) and is also the tooltip. A status cell has no scale.

## Rows and the announced text

`DetailRow` carries a `Cell` in place of `value: String`; labels and the occurrence headings are unchanged. `details_text(rows)` builds the announced text and the accessible label from `label` and `words` only (and the byline), for example "Deviation (cents): 17 cents flat. Onset: 1/16 note early. Status: Wrong pitch", never from the scales or symbols. A cell with no figure reads "–". Where a note was played more than once, each playing has its own rows and so its own pair of scales.

## The widgets

`ui/scale_gauge.rs`: `ScaleGauge::new(&Scale, size)` paints one scale in a fixed width in `em`, so it follows the text scale. `size` is `Regular` (the side panel) or `Small` (the one-line version), named constants for the two widths. It draws, in this order: the line; the ticks; an end-stop at each end (a taller tick, drawn heavier on the end a `beyond` value sits on); the target marker, a hollow ring on the line at the middle; and the value marker, a filled disc at `position`. The disc sits inside the ring on the target, so "on target" reads as a filled ring and any other value as a disc away from it; the two differ in shape, not only in hue. The line, ticks and target use `Ink`, the disc its role. The gauge is `accessible-role: presentation`: the words are carried by the cell. It follows `StyleManager` changes at once, like the notation.

`ui/symbol_icon.rs`: `SymbolIcon::new(symbol_or_note)` paints one status symbol or note symbol in the palette hue, in a square of `1.1em` (a note symbol is as tall as two).

`figure_cell(&Cell, size) -> gtk::Widget` builds the row: the gauge and icons and the text in one `gtk::Box`, the tooltip and the accessible description set to `words`, `focusable` on. The details host uses `Regular` and the one-line version under the notation uses `Small`, with the cells side by side with their labels; the line wraps onto a second row where the window is too narrow, so no scale is dropped (FR-038).

## Tests

- `tests/present/symbols.rs`: one case per row above, both signs; a cents figure of ±0.4 (position 0, no sign) and ±0.5 (rounds away from zero); ±50 (position ±1, not beyond) and ±51 (position ±1, beyond); the six onset cases of the onset contract with their positions and ticks; the tick tables; and every `words` string.
- `tests/ui/report.rs`: select a note with a flat, early, wrong-pitch playing and check the cell's gauge position, tooltip and accessible description; the announced text holds the words and no symbol characters; the one-line version shows the same cells in the `Small` size and wraps at 360 px; a note played twice has two pairs of scales; the milliseconds byline appears only with the preference on and reads in 10 ms steps.
- `tests/present/palette.rs`: each hue of the value markers and symbols reaches 3:1 on the card colour of each style ([R14](../research.md)), and so do the line, ticks and target (`Ink`).

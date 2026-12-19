# Contract: `present::symbols` and the details cells

Turns each figure of the selected note's details into what is drawn (a symbol, a note symbol, a short text) and what is said (plain words for the tooltip and the screen reader), for FR-038 and FR-039. Pure and widget-free, like `present::onset`; `ui/symbol_icon.rs` only draws what it is given.

```text
cents_cell(cents: Option<f64>) -> Cell
onset_cell(beats: Option<f64>) -> Cell
status_cell(status: MatchStatus) -> Cell
missed_cell() -> Cell
```

```text
Cell { symbol: Option<Symbol>, note: Option<NoteValue>, over: bool, text: String, words: String }
Symbol    = Sharp | Flat | Early | Late | Neutral | Correct | WrongPitch | Missed
NoteValue = Quarter | Eighth | Sixteenth | ThirtySecond
```

The visible cell is, in order: the symbol, `over` as a ">" , the note symbol, `text`. `words` is the tooltip and the accessible description. `Cell` has no widgets and no colours; `Symbol::role()` gives the palette role.

| Symbol | Shape | Role | Used for |
|---|---|---|---|
| `Sharp`, `Flat` | triangle up, down | `Sharp`, `Flat` | cents |
| `Early`, `Late` | chevron left, right | `Early`, `Late` | onset |
| `Neutral` | dot | `Ink` | a figure that rounds to zero; "on the beat" |
| `Correct` | check mark | `Ink` | status |
| `WrongPitch` | solid ring | `Attention` | status |
| `Missed` | dashed ring | `Attention` | status |

## Cents

Round with `format::cents_step` (FR-039); `r` is the whole-cent value.

| Case | symbol | text | words |
|---|---|---|---|
| `None` | none | "–" | "" |
| `r > 0` | `Sharp` | "+r" | "{r} cents sharp" |
| `r < 0` | `Flat` | "-|r|" | "{|r|} cents flat" |
| `r = 0` | `Neutral` | "0" | "0 cents" |

The sign is kept in the text beside the symbol (spec: "the cents keep their sign"). The symbol follows the rounded value.

## Onset

Uses `onset::note_fraction(beats)`; the symbol follows the figure's direction except for "on the beat".

| Case | symbol | note | over | text | words |
|---|---|---|---|---|---|
| `None` | none | none | no | "–" | "" |
| on the beat (`abs < 1/64` note) | `Neutral` | none | no | "" | "on the beat" |
| grid 1/32, 1/16, 1/8, 1/4 | `Early` or `Late` | `ThirtySecond`, `Sixteenth`, `Eighth`, `Quarter` | no | "" | "{fraction} note early", "{fraction} note late" |
| over 1/4 | `Early` or `Late` | `Quarter` | yes | "" | "over 1/4 note early", "over 1/4 note late" |

`words` is `OnsetFigure.words` unchanged ([onset contract](onset-presentation.md)), so the details, the tooltip and the announced text read alike. With the milliseconds preference on, the row's byline (`format::ms_text`, nearest 10 ms) sits under the cell as before.

## Status

| Status | symbol | text | words |
|---|---|---|---|
| `Correct` | `Correct` | "Correct" | "Correct" |
| `WrongPitch` | `WrongPitch` | "Wrong pitch" | "Wrong pitch" |
| missed note | `Missed` | "Missed" | "Missed" |

The status word stays visible (clarification of 2026-12-19, spec FR-038) and is also the tooltip.

## Rows and the announced text

`DetailRow` carries a `Cell` in place of `value: String`; labels and the occurrence headings are unchanged. `details_text(rows)` builds the announced text and the accessible label from `label` and `words` only (and the byline), for example "Deviation (cents): 17 cents flat. Onset: 1/16 note early. Status: Wrong pitch", never from the symbols. A cell with no figure reads "–".

## The widget (`ui/symbol_icon.rs`)

`SymbolIcon::new(symbol_or_note)` paints one shape in the palette hue of the current style, in a square of `1.1em` (a note symbol is as tall as two). `figure_cell(&Cell) -> gtk::Widget` builds the row: icons and text in one `gtk::Box`, the tooltip and the accessible description set to `words`, `focusable` on. The details host and the one-line version under the notation both use it; the one-line version puts the cells side by side with their labels. The icon follows `StyleManager` changes at once, like the notation.

## Tests

- `tests/present/symbols.rs`: one case per row above, both signs, a cents figure of ±0.4 (neutral dot, no sign) and ±0.5 (rounds away from zero), the six onset cases of the onset contract, and every `words` string.
- `tests/ui/report.rs`: select a note with a flat, early, wrong-pitch playing and check the cell's symbol, tooltip and accessible description; the announced text holds the words and no symbol characters; the one-line version shows the same cells; the milliseconds byline appears only with the preference on and reads in 10 ms steps.
- `tests/present/palette.rs`: each symbol hue reaches 3:1 on the card colour of each style ([R14](../research.md)).

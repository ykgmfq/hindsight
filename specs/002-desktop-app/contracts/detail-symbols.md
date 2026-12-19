# Contract: `present::symbols` and the details cells

Turns each figure of the selected note's details into what is drawn (a scale with its marker, or a status symbol with its word) and what is said (plain words for the tooltip and the screen reader), for FR-038 and FR-039. Pure and widget-free, like `present::onset`; `ui/scale_gauge.rs` and `ui/symbol_icon.rs` only draw what they are given. No text is written beside a scale (clarification of 2026-12-19): the amount is the tooltip.

```text
cents_cell(cents: Option<f64>, range: CentsRange) -> Cell
onset_cell(beats: Option<f64>, range: OnsetRange, milliseconds: Option<f64>) -> Cell   // ms only when the switch is on
status_cell(status: MatchStatus) -> Cell
missed_cell() -> Cell
```

```text
Cell        { scale: Option<Scale>, symbol: Option<Symbol>, text: String, words: String }
Scale       { kind: ScaleKind, position: f64, beyond: bool, steps: u8 }
ScaleKind   = Cents | Onset
CentsRange  = Narrow | Normal | Wide        // span 25 | 50 | 100 cents
OnsetRange  = Narrow | Normal               // outermost 1/8 | 1/4 note; no wide option
Symbol      = Correct | WrongPitch | Missed
```

The visible cell is the scale alone (cents and onset) or the status symbol and its word. `text` is the status word, or "–" for a figure the engine did not give, and is empty for a scale. `words` is the tooltip, the accessible description and the announced text. `Cell` has no widgets and no colours. `Scale::role()` gives the palette role of the value marker and `Symbol::role()` that of a status symbol.

| Symbol | Shape | Role | Used for |
|---|---|---|---|
| `Correct` | check mark | `Ink` | status |
| `WrongPitch` | solid ring | `Attention` | status |
| `Missed` | dashed ring | `Attention` | status |

## The scale

A horizontal line of ticks with the target marker fixed in the middle and the value marker placed on it. `position` runs from -1 (left end: flat, early) to +1 (right end: sharp, late); 0 is the target. `beyond` is true when the true value lies past an end, and `position` is then exactly ±1. `steps` is the number of ticks on each side, so the gauge draws any range with one code path. The **drawn length is the same for every range**; only the outermost value and so the tick spacing change.

| Kind | Range | Outermost | `steps` | Ticks (as positions, per side) |
|---|---|---|---|---|
| `Cents` (linear) | Narrow / Normal / Wide | 25 / 50 / 100 cents | 5 | 0.2, 0.4, 0.6, 0.8, 1 (a tick per fifth of the span: every 5, 10 or 20 cents) |
| `Onset` (logarithmic) | Narrow | 1/8 note | 3 | 1/32, 1/16, 1/8 at 1/3, 2/3, 1 |
| `Onset` (logarithmic) | Normal | 1/4 note | 4 | 1/32, 1/16, 1/8, 1/4 at 0.25, 0.5, 0.75, 1 |

`Scale::ticks(kind, steps)` gives the positions; the spans and `steps` are named constants beside it (tuning, adjustable from the usability test, SC-008). The scales carry no labels and no text.

The onset target stands for 1/64 note or less ("on the beat"), and each tick is one doubling and one equal step further out: the position of the grid step with index `i` (1/32 is 0, 1/16 is 1, 1/8 is 2, 1/4 is 3) is `(i + 1) / steps`.

The marker follows the **shown** figure. Cents at the whole-cent value (`format::cents_step`) over the span of the range; onset on the tick of the rounded grid value of `onset::note_fraction`, so it always agrees with the tooltip, the written fraction and the chevron's tier. A figure that rounds to zero, and "on the beat", put the marker on the target. A value past the outermost of the range in use sits at ±1 with `beyond` set (cents past the span, onset past 1/8 on the narrow range, past 1/4 on the normal one), and its words still give the true amount. The marks on the notation keep using the unrounded values and do not follow the range.

The value marker's role is the direction's: `Sharp`, `Flat` (cents), `Early`, `Late` (onset), and `Ink` on the target. Colour is a second signal only: the direction is the marker's side of the target (FR-030).

## Cents

Round with `format::cents_step` (FR-039); `r` is the whole-cent value, `span` the range's outermost value.

| Case | scale (`position`, `beyond`) | text | words |
|---|---|---|---|
| `None` | none | "–" | "" |
| `r > 0` | `min(r, span) / span`, `r > span` | "" | "{r} cents sharp" |
| `r < 0` | `max(r, -span) / span`, `r < -span` | "" | "{|r|} cents flat" |
| `r = 0` | 0, no | "" | "0 cents" |

The sign lives in the words ("flat", "sharp") and the marker's side; there is no number beside the scale.

## Onset

Uses `onset::note_fraction(beats)`; the position is the logarithmic one above; "on the beat" puts the marker on the target.

| Case | scale (`position`, `beyond`), normal range | text | words |
|---|---|---|---|
| `None` | none | "–" | "" |
| on the beat (`abs < 1/64` note) | 0, no | "" | "on the beat" |
| grid 1/32, 1/16, 1/8, 1/4 | ±0.25, ±0.5, ±0.75, ±1; no | "" | "{fraction} note early", "{fraction} note late" |
| over 1/4 | ±1, yes | "" | "over 1/4 note early", "over 1/4 note late" |

On the narrow range the positions are ±1/3, ±2/3, ±1 for 1/32, 1/16, 1/8, and 1/4 and over are ±1 with `beyond`.

`words` is `OnsetFigure.words` ([onset contract](onset-presentation.md)), so the tooltip and the announced text read alike. With the milliseconds preference on, `words` gains the milliseconds (`format::ms_text`, nearest 10 ms): "1/16 note early, 20 ms"; on the beat reads "on the beat, 10 ms". There is no byline in the details. The Overview keeps its byline.

## Status

| Status | symbol | text | words |
|---|---|---|---|
| `Correct` | `Correct` | "Correct" | "Correct" |
| `WrongPitch` | `WrongPitch` | "Wrong pitch" | "Wrong pitch" |
| missed note | `Missed` | "Missed" | "Missed" |

The status word stays visible (clarification of 2026-12-19, spec FR-038) and is also the tooltip. A status cell has no scale.

## Rows, slots and the announced text

`DetailRow { label, cell }`; a row without a cell heads the rows below it. `details_text(rows)` builds the announced text and the accessible label from `label` and `words` only, for example "Deviation (cents): 17 cents flat. Onset: 1/16 note early. Status: Wrong pitch", never from the scales or symbols. A cell with no figure reads "–". Where a note was played more than once, each playing has its own rows and so its own pair of scales.

**Slots (the stable layout, FR-038, research R19).** `playing_slots(report) -> usize` is the most playings (played plus missed) any one note of the report has, at least 1; the host uses `min(playing_slots, PLAYING_SLOTS_MAX)` slots (named constant, scrolling beyond). Each slot is `[heading, cents, onset, status]` rows of fixed size. A note's rows fill the first slots; the rest are blank (`Cell` with no scale, symbol, text or words). The values of a blank slot are never read or announced. A note with no selection is the host with every slot blank. The slot count is a function of the report, not of the selection, so the host's size is fixed for the take.

## The widgets

`ui/scale_gauge.rs`: `ScaleGauge::new(&Scale, size)` paints one scale in a fixed width in `em`, so it follows the text scale, the same for every range. `size` is `Regular` (the side panel) or `Small` (the one-line version), named constants for the two widths. It draws, in this order: the line; `steps` ticks on each side; an end-stop at each end (a taller tick, drawn heavier on the end a `beyond` value sits on); the target marker, a hollow ring on the line at the middle; and the value marker, a filled disc at `position`. The disc sits inside the ring on the target, so "on target" reads as a filled ring and any other value as a disc away from it; the two differ in shape, not only in hue. The line, ticks and target use `Ink`, the disc its role. The gauge is `accessible-role: presentation`: the words are carried by the cell. It follows `StyleManager` changes at once, like the notation.

`ui/symbol_icon.rs`: `SymbolIcon::new(symbol)` paints one status symbol in the palette hue, in a square of `1.1em`. The note symbols it used to draw are gone.

**Resizing.** The gauge's width is its minimum width (`set_size_request`) and it never shrinks or clips (`hexpand` off, `halign` start). In the panel's rows the label and the cell are in a wrapping layout, so a narrow panel puts the label above the cell and the scale keeps its full length; in the one-line version each item wraps as a whole, and within an item the label moves above its scale before the scale is shortened. The status word wraps below its symbol the same way. Where the break falls depends only on the available width, because every slot and every note is built from the same cells, so the layout is the same for each note.

`figure_cell(&Cell, size) -> gtk::Widget` builds the cell: a gauge (or the status symbol and word) in one `gtk::Box`, the tooltip and the accessible description set to `words`, `focusable` on. A blank cell is built the same size and set to opacity 0, not hidden, with `accessible hidden` and no tooltip. In the one-line version a `gtk::SizeGroup` holds the three status words to one width, so no figure moves when the status changes. The details host uses `Regular` and the one-line version under the notation uses `Small`, with the cells side by side with their labels; the line wraps onto a second row where the window is too narrow, so no scale is dropped (FR-038), and it reserves the slot count's height so the wrap does not change from note to note.

## Tests

- `tests/present/symbols.rs`: one case per row above for each range, both signs; a cents figure of ±0.4 (position 0) and ±0.5 (rounds away from zero); ±span (position ±1, not beyond) and ±(span+1) (position ±1, beyond) on each cents range; the logarithmic onset positions on both ranges (`1/32` at 0.25 and 1/3, `1/4` at 1 and past the end on narrow); the tick tables; and every `words` string, with and without milliseconds; `playing_slots` for notes with one, two and three playings and one missed.
- `tests/ui/report.rs`: click through notes with one, two and three playings, a missing string and nothing selected, and assert that the details host, every slot, the one-line version and the status cell keep their allocated size and position (FR-038); a selected note's gauge position, tooltip and accessible description; the announced text holds the words and no symbol characters; the one-line version shows the same cells in the `Small` size and wraps at 360 px the same way for every note; a note played twice has two pairs of scales; with the milliseconds preference on the tooltip and announced text gain the milliseconds and nothing visible changes size.
- `tests/ui/report.rs` also resizes the window in steps from wide to 360 px with a note selected, and asserts that each gauge's allocated width equals its drawn length at every step, that the label and status word move to the next line before it does, and that the break is at the same width for a note with one playing and for one with three.
- `tests/ui/preferences.rs`: the two range rows, their defaults, and that a change redraws the shown scales at once without changing the gauge's drawn length.
- `tests/present/palette.rs`: each hue of the value markers and symbols reaches 3:1 on the card colour of each style ([R14](../research.md)), and so do the line, ticks and target (`Ink`).

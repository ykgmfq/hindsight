# Contract: the full-screen score

What the full-screen mode of the Score view (FR-037) offers and how its pages are cut. The pure part is `present::pages`; the rest is the window's and the page's behaviour, tested in `tests/ui/fullscreen.rs`.

## Entering and leaving

| Input | Effect |
|---|---|
| `win.fullscreen-score` (F11, or the **Full Screen** header button) | Enters the mode; inside the mode, leaves it |
| Escape (inside the mode) | Leaves the mode |
| The window manager ends fullscreen | Leaves the mode |

The action is **enabled** only when all of these hold: a score is loaded; the Score view is the visible view of the Score page; the Score page is the visible page of the navigation view; no import is running. The header button is shown only while the Score view is visible, and follows the action's enabled state. Inside the mode the action is always enabled.

On entering: the window is made fullscreen (the earlier state is kept), the root stack shows the full-screen page, the paged canvas takes the Score view's notation, the page is the one that holds the Score view's **first visible measure**, the page takes the focus, the idle hold starts, and "Page n of m" is announced. On leaving: the stack shows the Score page, the window returns to its earlier fullscreen state, the Score view's canvas scrolls to the top of the system that holds the **anchor measure**, the idle hold ends.

## Inside the mode

Shown: the page and the status line, nothing else. Not shown: header, view switcher, banners, toasts, selection, deviation marks, any report figure.

| Action | State in the mode |
|---|---|
| `open-score`, `add-takes`, `preferences`, `shortcuts`, `about`, `main-menu`, the view actions | disabled |
| `close`, `app.quit` | enabled (with the Quit? dialog where FR-027 asks for it) |
| `fullscreen-score` | enabled (leaves) |

## Page turns

| Input | Effect |
|---|---|
| → · Page Down · Space | next page |
| ← · Page Up | previous page |
| Home · End | first · last page |
| Click or tap in the left 30 % of the width | previous page |
| Click or tap elsewhere | next page |

Keys with Ctrl, Alt or Super are not handled. On the first page "previous" and on the last page "next" do nothing (no wrap, no sound, no message). Nothing else turns a page: not time, not a recording, not a report (FR-003).

`PREVIOUS_ZONE_FRACTION = 0.3` is a named constant, adjustable from trying it on a touch screen.

## Status line

One line at the bottom edge, in the caption style and dimmed so it stays quiet:

```text
{title}   {review status in words}                          Page {n} of {m}
```

- `title` is the score's title, ellipsised on the middle when the width is short, and never wraps.
- The review status is `unreviewed`, `checked` or `corrected`, as worded by `score_words::review_status_words`. The `unreviewed` wording is not weakened here. Direction of meaning never rests on colour alone (FR-030).
- "Page {n} of {m}" uses `tr`/`ntr`-prepared text and is announced on every turn.
- Nothing else is on the line.

## Pagination (`present::pages`)

```text
paginate(spans: &[SystemSpan], height: f32) -> Pages
page_of_measure(pages: &Pages, spans: &[SystemSpan], measure: usize) -> usize
```

`SystemSpan` is `{ first_measure, top, bottom }` per system, in order, taken from the notation layout (`System.measures.start`, `System.bounds.y`, `System.bounds.y + height`). `height` is the height the paged canvas is given (the screen minus the status line and the page margin).

Rules:

1. Systems are never split. Every system is on exactly one page; the pages are consecutive and in order.
2. A page starts at system `a` and takes the following systems `b` while `bottom(b) − top(a) <= height`.
3. A page holds at least one system, so a system taller than `height` stands alone and its overflow is clipped.
4. With no systems there are no pages; the full-screen mode then shows an empty page, "Page 0 of 0" is not shown, and the status line carries the title and status alone.
5. `page_of_measure` returns the index of the page that holds the system whose first measure is the greatest one not above `measure`; a measure before the first system maps to page 0, one after the last to the last page.
6. The result depends only on the inputs: the same spans and height give the same pages.

## Place across a re-cut

Whenever the paged canvas gets a new layout (window size, screen size, text scale), it computes the pages again and shows `page_of_measure(anchor)`. The anchor changes only when the player turns a page (to the new page's first measure) and when the mode is entered (to the Score view's first visible measure). So a re-cut never changes what the player is reading by more than the pages' new edges.

## Place into and out of the mode

- Into: `ScoreCanvas::first_visible_measure()` returns `first_measure` of the first system whose bottom is below the vertical scroll offset; with no layout it returns 0.
- Out of: `ScoreCanvas::scroll_to_measure(m)` scrolls to the top of the system whose measure range contains `m` (the last system when `m` is beyond the end), clamped to the scroll range.

## Tests that pin this contract

- `tests/present/pages.rs`: rules 1 to 6, a tall single system, an anchor that falls inside, before and after the pages, equal inputs giving equal pages, and a smaller height giving at least as many pages.
- `tests/ui/fullscreen.rs`: the action's enabled states (no score, Takes view, Take page, import running); entering and leaving by F11, the button and Escape; the status line text for the three review states; each page key and each click zone; stopping at both ends; the disabled and enabled actions; the Score view scrolled to the right system after leaving; a resize keeping the anchor's page; that no mark, selection or key of the Score view acts in the mode.

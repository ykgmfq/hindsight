# 0029. The full-screen score is a second, paged canvas on its own window page

- Status: Accepted
- Date: 2026-12-19
- Feature: 002-desktop-app

## Context
A player reads the score from the screen while playing, so the Score view needs a full-screen mode that shows one page at a time and turns only when asked (FR-003, FR-037).
The Score view's notation lives in a scrolled canvas inside a navigation page that also holds the facts sidebar, banner and view stack.
The notation has no zoom: it is drawn at one size that follows the system's text scale.

## Decision
- **A page is a run of whole systems.**
  A pure function cuts the laid-out systems greedily into pages that fit the screen height.
  A system taller than the screen stands alone and is clipped.
  Systems are never split and pages are never balanced.
- **The place is a measure, not a page number.**
  The first measure of the page last shown is the anchor.
  After any re-cut (window, screen or text scale changed) the page holding the anchor is shown, so a resize never jumps to page 1 and never turns a page.
  The same mapping carries the player's place into the mode (the first measure visible in the window) and back out (scroll to the system holding the anchor), because system boundaries differ between the two layouts while measures do not.
- **A second `ScoreCanvas` in a paged mode**, inert (no selection, no keys, no marks), shows the page.
  The Score view's own canvas is never touched, so leaving returns to exactly where it was.
- **The mode is a third page of the window's root stack**, with the notation and a one-line status line only, switched by one action (F11, header button).
  Every other action is disabled while it is on, except closing and quitting, which keep their Quit? dialog, so the mode never traps the player.
- **Turning is by keys and by click zones**: the left 30 % of the width goes back and the rest goes forward, with no swipe and no turn buttons.
- **The screen is kept from blanking** with the toolkit's own idle inhibit for the length of the mode.

## Alternatives considered
- **Hide the Score page's chrome and switch its scroller to paging**: the page holds a sidebar, banner and stack, each needing its own hide path, and the scroller fights a paged canvas.
- **A separate top-level window**: two windows share one session and one set of actions, and quitting and focus get harder.
- **A separate page widget that paints systems itself**: duplicates the painter and its render-node cache for the same pixels.
- **Pages cut at a fixed pixel height, or shrinking the notation to fit a tall system**: the first splits staves, the second needs a zoom the notation does not have.
- **Remembering the page number across a re-cut**: the same number is a different place once the pages change.
- **Halves as click zones, or swipe**: a wrong tap on the forward half goes back as often as forward, and a player's hands are on the instrument, so keys (page turners, pedals) are what must work.

## Consequences
- One painter and one cache serve both views, at the cost of a paged branch in `ScoreCanvas`.
- The Score view's selection and layout survive the mode unchanged.
- Pagination and place mapping are pure and tested without a display.
- Nothing in the mode follows time, a recording or a report, so the silence rule holds by construction.
- The idle inhibit goes through the sandbox's inhibit portal when sandboxed; the real full-screen run and the inhibit are manual checks, because the headless test compositor cannot show them.

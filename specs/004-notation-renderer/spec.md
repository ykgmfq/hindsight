# Notation Renderer

**Status**: Living spec (delivered 2026-12-14)
**Origin**: 004-notation-renderer

## Overview

The notation renderer turns a score's written notation into a drawing the player can read, and draws the report's deviation marks on top of it.
It serves the [desktop app](../002-desktop-app/spec.md) for FR-004 (the score as notation) and FR-016 (per-note marks on the notation).

Its input is the written notation the engine provides ([engine FR-027](../001-headless-backend/spec.md)).
Its output is a description of what to draw: shapes, symbols, lines and text, each with a colour role and a position.
For every note, it also gives where that note is on the page.
The desktop app paints this description on screen, maps colour roles to the current style's colours, and handles selection.

The renderer knows nothing about takes, reports or deviations.
The app decides what each mark means (direction, size tier, colour role), and the renderer decides where the mark goes and how it looks.

It is a library (`hindsight-notation`) in the project's workspace, linked into the app's process.

## User Scenarios & Testing

The direct user of the renderer is the desktop app (and its developers).
The person who benefits is the cellist who reads the score and the marks on it.

### User Story 1 - Show a score as readable cello notation (P1)

The app passes the written notation of a score and the width it has available.
The renderer lays it out as one cello staff in systems that fill that width, with every element the desktop app spec lists: clefs, key and time signatures, notes, rests, ties, accidentals, barlines, repeats, endings, and string and fingering marks.
A cellist reading the result recognises the piece as it is printed.
Every score view and report view in the app needs this.

**Verified by**: laying out each engine score fixture and each focused fixture at a fixed width, exporting the images, and having a cellist compare them with the source scores.
Every element of the notation set appears as written, and nothing outside the set is drawn.

**Acceptance Scenarios**:

1. **Given** the notation of a hand-authored scale in bass clef, **When** it is laid out at a desktop width, **Then** it shows a five-line staff with the clef, key and time signature, every note and rest with the right pitch and rhythm, and the barlines, in systems that fill the width.
2. **Given** a score that changes clef (bass, tenor, treble) at the start of and inside measures, **When** it is laid out, **Then** each change appears where it is written, inside a measure as a smaller clef, and every note after it sits on the staff position for the new clef.
3. **Given** a score with repeats and first and second endings, **When** it is laid out, **Then** repeat barlines carry dots and each ending has a numbered bracket, open or closed as written.
4. **Given** a score with string and fingering marks, **When** it is laid out, **Then** strings appear as Roman numerals I to IV and fingerings as 0 to 4 or the thumb sign, above the notes they belong to.
5. **Given** beamed eighths and sixteenths, dotted notes, triplets and tied notes, **When** they are laid out, **Then** beams, flags, dots, tuplet numbers and tie curves appear as written, and a tie across a system break is drawn as two halves.
6. **Given** double stops and grace notes, **When** they are laid out, **Then** the heads of a double stop share one stem, and grace notes are smaller, with a slash where the score marks one.
7. **Given** a score containing dynamics, slurs, articulations and text, **When** it is laid out, **Then** those elements are not drawn, and the layout succeeds.
8. **Given** a score whose measures do not add up to the time signature, **When** it is laid out, **Then** each measure is drawn as written at its natural width, and the layout does not fail.

---

### User Story 2 - Find every note on the drawn score (P1)

For every note of the score, the renderer reports where its notehead is drawn, a larger area around it that counts as a click on it, which measure it is in, and its place in reading order.
The app uses this to select a note with a click, to move the selection with the keyboard, and to show the note's exact values.
Selecting a note to see its exact cents and milliseconds is how the player reads a report (desktop FR-016), and keyboard access depends on a reading order (desktop FR-030).

**Verified by**: checking on each fixture that every engine note is found exactly once, at a notehead, in strictly increasing reading order, that hit areas contain their noteheads and never overlap, and that nothing is reported for a note the engine does not know.

**Acceptance Scenarios**:

1. **Given** any laid-out score, **When** the app asks for note positions, **Then** every engine note has exactly one entry, and no entry names a note the engine does not have.
2. **Given** a note tied across a barline or a system break, **When** it is laid out, **Then** its entry is at its first notehead only, and the continuation heads have no entry of their own.
3. **Given** a double stop, **When** it is laid out, **Then** each of its notes has its own entry, at its own head, in order from the lowest pitch to the highest.
4. **Given** any two notes, **When** one comes earlier in the written score (by measure, then by position in the measure), **Then** it comes earlier in reading order, with a grace note before the note it precedes.
5. **Given** a point on the drawing, **When** it lies within a note's notehead bounds, **Then** that note can be identified from the entries.
6. **Given** a point in a system near but not on a notehead, **When** it lies within a note's hit area, **Then** that note is identified, and no point lies in the hit areas of two notes.

---

### User Story 3 - Draw deviation marks without moving the notation (P1)

The app passes a list of marks for a laid-out score: for each note, which mark to draw, its size tier and its colour role.
The renderer draws each mark in its own place around the note, clear of the notation and of other marks.
In report views, the layout leaves room for the largest marks above and below every note, so adding, removing or changing marks never moves the notation.
The marks are how the report shows intonation and rhythm on the score (desktop FR-016); if the notation shifted when the player switches passes or attempts, or if marks covered fingerings, the report would be hard to read.

**Verified by**: laying out dense fixture passages (ledger lines, beams, fingerings, string marks) with room reserved, adding every kind of mark at every size tier, and checking that no mark overlaps any notation item or any other mark, and that the notation is identical with and without marks.

**Acceptance Scenarios**:

1. **Given** a note with an intonation mark, **When** it is drawn, **Then** a filled triangle sits above the note, beyond its fingering and string marks, pointing up for the "up" shape and down for the "down" shape.
2. **Given** a note with an onset mark, **When** it is drawn, **Then** a filled chevron sits below the note, beyond its stem and beam, pointing left for the "left" shape and right for the "right" shape.
3. **Given** marks of size tiers 1 to 4, **When** they are drawn, **Then** their sizes are 0.4, 0.6, 0.8 and 1.0 of the tier-4 size, and every tier is told apart from its neighbours by size alone.
4. **Given** a note with a ring or dashed-ring mark, **When** it is drawn, **Then** the ring encloses the notehead and its accidental.
5. **Given** an extra-note mark after a note, **When** it is drawn, **Then** a small "+" sits at the top staff line, halfway between that note and the next.
   **Given** an extra-note mark with no note, **Then** the "+" sits before the first note of the score.
6. **Given** a jump mark from one note or measure to another with a label, **When** it is drawn, **Then** a labelled arrow sits above the measure where the jump starts, pointing back when its target comes earlier in the score (a restart) and forward when it comes later (a skip), and it does not overlap an ending bracket.
   **Given** a jump whose start is a measure rather than a note, **Then** the arrow starts at the beginning of that measure.
7. **Given** a layout made with room reserved, **When** marks are added, changed or removed, **Then** the notation (every item and every note entry) is unchanged.
8. **Given** a mark that names a note or measure the layout does not contain, **When** marks are drawn, **Then** that mark is skipped, the others are drawn, and nothing fails.
9. **Given** any mark, **When** it is drawn in greyscale, **Then** its direction can still be told from its shape and position alone.

---

### User Story 4 - Keep up with window resizing and zoom (P2)

When the player resizes the window or zooms, the app lays the score out again for the new width and staff size.
The renderer is fast enough that this feels immediate, even for long pieces and at a narrow phone-like width.
The desktop app must adapt from 360 px to full screen (desktop FR-029, SC-012) and respond in under 100 ms (desktop SC-004).

**Verified by**: timing a layout of a 3,000-note score and a full set of 3,000 marks, and laying out fixtures at 360 px with the default staff size.

**Acceptance Scenarios**:

1. **Given** a 3,000-note score, **When** it is laid out, **Then** the layout is finished in under 50 ms on a typical laptop.
2. **Given** a layout and 3,000 marks, **When** the marks are drawn, **Then** they are finished in under 5 ms.
3. **Given** a width of 360 px and the default staff size, **When** a measure of up to eight eighth notes is laid out, **Then** it fits in one system without exceeding the width.
4. **Given** a measure wider than the available width, **When** it is laid out, **Then** it gets a system of its own and the layout reports the larger width, which the app scrolls horizontally.
5. **Given** a new width or staff size, **When** the score is laid out again, **Then** systems wrap to the new width, and clef and key are repeated at the start of every system.

---

### User Story 5 - Review a layout as an image (P2)

A developer exports a layout, with or without marks, as a vector image.
The same notation and settings always give a byte-identical image, so images can be stored as reference results and every change in the drawing shows up as a difference.
Notation layout is the hardest part of the app to get right; reference images make it reviewable by a cellist and protect it from regressions, but the player never sees them.

**Verified by**: exporting every fixture twice, with and without marks, and comparing the files byte for byte.

**Acceptance Scenarios**:

1. **Given** the same notation, settings and marks, **When** the image is exported twice, in separate runs, **Then** the two files are byte-identical.
2. **Given** a layout with marks, **When** it is exported, **Then** the image shows the marks as the app would show them, with each colour role told apart.
3. **Given** a change to the layout rules, **When** the reference images are compared, **Then** every affected fixture shows a difference.

---

### Edge Cases

- **Narrow width**: the width cannot hold the clef, key and one measure, so each measure gets a system of its own and the layout reports its real width.
  It never fails.
- **Invalid settings**: a zero, negative or non-numeric width or staff size is treated as the smallest supported value, and the layout never fails.
- **Many ledger lines**: notes high in treble clef (thumb position) or far below the staff get ledger lines, and the room above or below that system grows so that marks still sit clear of them.
- **Clef or key change at a system break**: the new clef or key appears at the start of the new system.
- **Key change to fewer accidentals**: the new key signature is preceded by naturals for the accidentals it cancels.
- **Two voices on one staff**: stems of the upper voice point up and those of the lower voice down, unless the score says otherwise, and their rests are moved apart vertically.
- **Accidentals in a double stop**: accidentals of the two heads are set side by side so they do not overlap.
- **Unfinished tie**: a tie that starts but has no written end is drawn as a short curve from its note.
- **Whole-measure rest**: it is centred in its measure, whatever the time signature.
- **Empty measure or score with only rests**: it is drawn at a minimum width, with no note entries.
- **Ending bracket or repeat at a system break**: a bracket over several systems is drawn in parts, one per system, and an end repeat at the end of a system and a start repeat at the start of the next are each drawn in full.
- **Several extra notes after the same note**: each gets its own "+", spaced evenly between the note and the next.
- **Several marks above or below one double stop**: they are stacked outward from the staff, the mark for the lower note closer to the staff, and none overlap.
- **Several jumps from the same or neighbouring measures**: their arrows and labels are stacked so that none overlap.
- **A long jump label** (for example after translation): it is kept clear of other marks and of ending brackets, even if it extends beyond its measure.
- **Text wider in the painter's font than estimated**: the painter shrinks it to fit its text box, so it never reaches outside the box.
- **Marks on a layout made without reserved room**: they are still drawn clear of the notation in their own system, but may reach into the space of a neighbouring system.
  Only a layout with reserved room guarantees that marks fit.
- **Several above, below or head marks for one note**: the last one given in each place is drawn, and the others are skipped (several "+" marks are all drawn, as above).
- **A mark that does not fit its reserved room**: it is still drawn, at the nearest clear place outward, and counted as overflowing.
  With reserved room this does not happen on any fixture.

## Requirements

### Functional Requirements

**Input and output**

- **FR-001**: The renderer MUST take the written notation of a score's cello part as the engine provides it (engine FR-027) and a layout request with the available width, the staff size (zoom) and whether to reserve room for marks.
  It MUST NOT need anything else: no score file, no report and no take.
- **FR-002**: The renderer MUST return a description of what to draw, as a list of items per system in drawing order: musical symbols, lines, filled shapes, outlined shapes and text, each with a position and a colour role.
  It MUST also return, per system, its bounds and the measures it holds, and the overall width and height of the layout.
- **FR-003**: The renderer MUST NOT draw on screen, read or write files, load fonts, or depend on a windowing system or toolkit.
  Every musical symbol it uses ships with the renderer, so nothing needs to be installed on the player's machine, and the licence of their source ships with it.

**Notation drawn**

- **FR-004**: The renderer MUST draw exactly the notation set of desktop FR-004, as one five-line staff:
  - clefs (bass, tenor, treble, and treble an octave down as written), at the start of measures and inside them;
  - key signatures and their changes, with cancelling naturals where a change removes accidentals;
  - time signatures and their changes, as numerals (common-time and cut-time symbols only if the engine's notation says the score uses them);
  - notes with heads by note type, stems, flags, beams, augmentation dots, tuplet numbers, and ledger lines; double stops on one stem; grace notes smaller, with a slash where marked;
  - rests by type, with whole-measure rests centred;
  - ties, drawn across a barline or system break as two halves;
  - accidentals;
  - barlines (regular, double, final), repeat barlines with dots, and numbered ending brackets, open or closed;
  - string marks as Roman numerals I to IV and fingerings as 0 to 4 or the thumb sign, above their notes, between the staff and the room reserved for marks;
  - the score's own measure number (as written, for example "0" for a pickup or "12a"), at the start of every system except the first.
- **FR-005**: Elements outside that set (dynamics, slurs, articulations, ornaments, lyrics, text and anything else) MUST NOT be drawn, and their presence MUST NOT cause the layout to fail.
  Cautionary clefs, keys and time signatures at the end of a system, and courtesy accidentals, are not drawn.
- **FR-006**: Accidentals MUST be drawn as the score writes them where it writes them explicitly, and otherwise derived from the key signature and the earlier accidentals in the same measure.
- **FR-007**: Stem directions MUST follow the score where it gives them, and otherwise point down for notes on or above the middle line and up for notes below it, with the upper and lower voice pointing up and down when two voices share the staff.
  Beams MUST follow the score's beaming, with a slope of at most one staff space.
- **FR-008**: Notation items MUST NOT overlap one another except where they are joined by design (a stem on its head, a beam on its stems, a ledger line through a head), on every fixture.

**Layout**

- **FR-009**: Measures MUST fill systems in order up to the available width.
  Every system except the last MUST be stretched to the full width, and the clef and key MUST be repeated at the start of every system.
- **FR-010**: Within a measure, a longer note MUST get more horizontal space than a shorter one, growing more slowly than its duration, plus the room its accidentals, dots and any clef, key or time change need.
- **FR-011**: A measure wider than the available width MUST get a system of its own.
  Only then may the layout be wider than the available width, and it MUST report the width it needs.
- **FR-012**: A measure whose contents do not match its time signature MUST be drawn as written, at the width its contents need, and MUST NOT cause the layout to fail.
- **FR-013**: With room reserved, every system MUST leave room above and below every note for the largest marks, so that the space taken by the notation never depends on which marks are drawn.

**Note positions**

- **FR-014**: Every engine note MUST have exactly one entry, at its first written notehead (never at a tied continuation), giving the notehead's bounds, its hit area, the measure and the note's place in reading order.
  No entry may name a note that is not in the notation.
- **FR-014a**: Each note's hit area MUST contain its notehead and extend over the note's column in its system, from the top to the bottom of the system, split between neighbouring notes, between voices and between the heads of a double stop.
  Hit areas MUST NOT overlap one another.
- **FR-015**: Reading order MUST be strictly increasing across the whole layout, ordered by measure, then by position in the measure, with grace notes before the note they precede, then voice, and the notes of a double stop from the lowest to the highest.

**Marks**

- **FR-016**: The app MUST be able to ask for these marks on a finished layout, each naming the note it belongs to and a colour role:
  - above the note: a triangle pointing up or down, in one of four size tiers;
  - below the note: a chevron pointing left or right, in one of four size tiers;
  - on the notehead: a solid ring or a dashed ring;
  - after a note, or before the first note: a small "+";
  - from one place to another: an arrow with a label the app provides, already translated; each end names a note, or a measure when the app has no note for it (a measure end stands for the start of that measure).
- **FR-017**: Size tiers 1 to 4 MUST be 0.4, 0.6, 0.8 and 1.0 of the tier-4 size.
  Which tier a mark gets is the app's choice.
- **FR-018**: Marks MUST be placed as follows:
  - above-note marks beyond the note's fingering and string marks;
  - below-note marks beyond its stem and beam;
  - rings enclosing the notehead and its accidental;
  - "+" marks at the top staff line, halfway to the next note, each extra "+" for the same note spaced evenly in that gap;
  - jump arrows above the measure where the jump starts (at its note, or at the measure's start), pointing back for an earlier target and forward for a later one, clear of ending brackets.
- **FR-019**: With room reserved, marks MUST NOT overlap any notation item (including fingerings, string marks, ledger lines, beams and ties) or one another.
  The one exception is a ring and its own note's items, which it encloses.
- **FR-020**: Drawing marks MUST NOT change the layout: the notation items and note entries are the same with and without marks, so switching between sets of marks is a redraw only.
- **FR-021**: A mark naming a note or measure that is not in the layout MUST be skipped without failing, and the number of skipped marks MUST be available so tests can detect it.
  The numbers of marks superseded by a later one in the same place, and of marks that overflowed their reserved room, MUST be available the same way.
- **FR-022**: Each mark's direction MUST be given by its shape and position alone, so it can be read without colour (desktop FR-030).
- **FR-023**: Items MUST carry a colour role, never a colour.
  The roles are ink (all notation), sharp, flat, early, late and attention.
  The renderer MUST NOT know what a role means beyond its name.
- **FR-023a**: Every text item MUST carry the box the renderer reserved for it, and the painter MUST fit the text inside that box, shrinking it if needed.
  Overlap checks (FR-008, FR-019) use these boxes.
  Text covers measure numbers, ending numbers, tuplet numbers, string numerals and jump labels; fingerings are symbols.
- **FR-024**: The renderer MUST NOT accept or depend on takes, reports, analyses, deviation values (cents, milliseconds), ratings or tier cut-offs.

**Determinism and images**

- **FR-025**: The same notation, layout request and marks MUST always give the same layout and the same marks, on every run and machine.
- **FR-026**: The renderer MUST export a layout, with or without marks, as a self-contained vector image (SVG) that is byte-identical for identical input.
  The image is for reference tests and debugging, not for the player.
  It can render every colour role in greyscale (for SC-010) and outline the text boxes.

**Verification**

- **FR-027**: The feature MUST include reference images for every engine score fixture, plus focused fixtures for each element of FR-004, and reference images with every kind of mark at every size tier on dense passages (ledger lines, beams, fingerings, string marks).
- **FR-028**: The feature MUST include tests over all fixtures that check the note-entry rules (FR-014, FR-014a, FR-015) and the absence of overlaps (FR-019), and benchmarks for layout and mark drawing (SC-003, SC-004).

### Client-facing contract

The Rust API is the crate's public surface (`crates/hindsight-notation/src/lib.rs`); the app links it in process.
It has no schema file.
Every function is pure, never fails and never panics for any notation the engine returns and any request, and keeps no global state.

| Operation | Input | Output |
|---|---|---|
| Lay out | the engine's notation; a layout request: available width, staff size in logical px per staff space, and whether to reserve mark room | A layout: systems in order, each with its measure range, bounds, drawing items (all role ink) and note entries; the overall width and height; the staff size and room flag actually used |
| Look up notes | a layout, and a note id or a point | all note entries in reading order; the entry of one engine note; the note whose hit area holds the point |
| Draw marks | a layout and a list of marks | one item list per system, in the layout's order, with the marks' roles; counts of skipped, superseded and overflowed marks |
| Export SVG | a layout, optionally its marks, and options (greyscale, show text boxes) | a self-contained SVG document |

- **Request limits**: the default staff size is 8 px, so a staff is 32 px tall.
  The staff size is clamped to 4–32 px and the width to at least 100 px; zero, negative or non-finite values become the minimum.
  The layout reports the values it used.
  The app chooses its zoom range inside these limits.
- **Coordinates**: logical pixels, origin top-left, y pointing down.
  A glyph item carries its pixel origin and the staff size in pixels; the painter scales the glyph's outline, which the renderer provides in staff spaces.
- **Item kinds**: glyph (a musical symbol), line, filled shape, outlined shape (with optional dash) and text.
  A text item carries its text, the box it must fit, its font size and its alignment in the box.
- **Note entry**: engine note id, reading order (0, 1, 2, …), notehead bounds, hit area, measure index and system index.
- **Marks**: above (shape triangle-up or triangle-down, tier, role), below (chevron-left or chevron-right, tier, role), head (ring or dashed ring, role), after (note id, or none for before the first note; role) and jump (from, to, translated label, role).
  A jump end is a note id or a measure index (measure numbers can repeat; the app maps the report's measure number to an index through the notation it already holds).
  A jump points back when its target is the same place as its start or earlier in the score, comparing measure index and then position, a measure end counting as the measure's start; it points forward when the target is later.
  A tier is built only from 1 to 4.
- **Note order key**: measure index; position in the measure; grace before main note; voice, in order of first appearance in the measure; among several graces before one note, document order; written pitch from low to high.
- **Painting**: the app paints the notation items, then the mark items; maps each role to the current style's colour; and fits each text into its box.
  It uses the point lookup for clicks, the reading order for the keyboard, and the id lookup to scroll to a note.

The request is made on resize and zoom, with room reserved in report views.
The app turns a report into marks, mapping report measure numbers to measure indices, and redraws marks when the pass, attempt or report changes.

### Key Entities

- **Written notation**: The engine's description of the cello part as written (engine FR-027): measures with clef, key and time changes, notes and rests, ties, accidentals, barlines, endings, and string and fingering marks.
  Each written notehead is linked to its engine note.
  Read-only input.
- **Layout request**: Available width, staff size (zoom), and whether to reserve room for marks.
- **Layout**: The drawn score: an ordered list of systems, with the overall width and height.
  Every measure is in exactly one system, and the systems' measure ranges are consecutive.
- **System**: One line of music: the measures it holds, its bounds, its drawing items, and the note entries in it.
  Every system starts with clef and key signature, the first also with the time signature.
  Every system but the last is as wide as the layout, unless it is a single over-wide measure.
- **Drawing item**: One thing to draw (musical symbol, line, filled shape, outlined shape, or text), with its position, size and colour role; text also carries the box it must fit in.
- **Note entry**: Where one engine note is drawn: note identifier, notehead bounds, hit area, measure, and place in reading order.
- **Mark**: A request to draw a deviation sign for a note: kind and shape (above, below, head, after, jump), size tier where it has one, colour role, and label for jumps.
  A jump names its two ends, each a note or a measure.
  It carries no measured value.
- **Colour role**: A name the painter maps to a colour for the current style: ink, sharp, flat, early, late, attention.

## Success Criteria

- **SC-001**: 100% of engine score fixtures and focused fixtures lay out without failure, including the inconsistent ones.
- **SC-002**: In 100% of fixtures, every engine note has exactly one note entry, no entry names an unknown note, reading order is strictly increasing, and no two hit areas overlap.
- **SC-003**: Laying out a 3,000-note score takes under 50 ms on a typical laptop (a recent consumer machine without a dedicated GPU).
- **SC-004**: Drawing 3,000 marks on a finished layout takes under 5 ms on the same machine.
- **SC-005**: At a width of 360 px and the default staff size, every measure of up to eight eighth notes in the fixtures fits in one system without exceeding the width, with or without reserved room.
- **SC-006**: With room reserved, 0 overlaps occur between marks and notation items, or between marks, across every reference image with marks.
- **SC-007**: In 100% of fixtures, the notation is identical with and without marks.
- **SC-008**: Exporting the same input twice gives byte-identical images in 100% of runs.
- **SC-009**: A cellist reviewing the reference images against the source scores finds every element of FR-004 drawn as written (pitch, rhythm, clef, key, time, barlines, repeats, endings, string and fingering marks) and reports no misreading in any fixture.
- **SC-010**: In a greyscale export, a reviewer identifies the direction of 100% of marks (up or down, left or right, back or forward) from shape and position alone.

## Assumptions and limits

- The desktop app is the only client.
  It decides the meaning of marks, the tier cut-offs, the colours per style, the zoom range and the default staff size, and it paints the output.
- Notehead shapes other than the ordinary ones (such as the diamond heads of artificial harmonics) are not drawn, because the engine's notation does not carry them: every head is drawn as an ordinary notehead, so an artificial harmonic reads as a double stop.
  Supporting them needs a later change to the engine and the renderer.
- Optimal line breaking across the whole piece, multiple staves, parts other than the cello, and drawing on screen are out of scope.
- Design scale is as in the desktop app: pieces of up to about 3,000 notes.

## Constitution constraints

The renderer draws static notation (Principle I).
It has no clock and no notion of a playing position or of time passing, and it takes no input that changes while the player plays, so it cannot follow, highlight or animate anything in time.
Marks are drawn only when the app passes them, and the app derives them only from a complete take's report, behind the ear-training gate (desktop FR-021, FR-023).
The renderer does no I/O and has no network access (Principle V), and it draws inconsistent scores as written, leaving the flag to the app (Principle VI).

## Related decisions

- [ADR 0013: A native, GTK-free notation renderer with Bravura outlines and generic marks](../../docs/adr/0013-native-notation-renderer.md)
- [ADR 0014: Text is drawn by the painter inside frames the renderer reserves](../../docs/adr/0014-text-in-renderer-reserved-frames.md)
- [ADR 0002: In-process library API, no IPC](../../docs/adr/0002-in-process-library-api-no-ipc.md)
- [ADR 0010](../../docs/adr/0010-notation-built-in-the-import-parse.md) and [ADR 0011](../../docs/adr/0011-notation-json-shape.md): the written notation this renderer takes as input

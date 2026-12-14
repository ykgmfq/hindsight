# 0010. Written notation is built in the import parse and linked to notes through tie continuations

- Status: Accepted
- Date: 2026-12-14
- Feature: 001-headless-backend

## Context
A client that draws a score needs the cello part as written: clefs, key and time changes, rests, beams, stems, tuplets, written accidentals and so on.
The spec requires that the file is not read again for this, that every score note is linked by exactly one written notehead, and that the notation is available for inconsistent scores too.
The score model merges tied notes into one `ScoreNote` with the summed duration, so a tied continuation has no note of its own.

## Decision
The MusicXML pass that builds the score structure and notes also builds the notation, element by element, and import stores it with the score record.
`Engine::notation` returns a clone of that stored value and never touches the file.

When the parser creates a `ScoreNote`, it records the note's id on the head being built.
For a note with `<tie type="stop">`, the parser's open-tie table gives the note it continues.
The head takes that note's id and is marked `continuation = true`.
A head that both starts and stops a tie (the middle of a chain) is a continuation too.
The invariant is therefore: each note has exactly one head with `continuation = false`, every other head with its id is a later continuation, and no head names a note outside the score.

## Alternatives considered
- **A second walk over the retained XML tree**: duplicates the id-assignment and tie logic, and the tree is dropped after import.
- **Deriving notation from `ScoreNote` alone**: loses rests, beams, stems, clefs and written accidentals.
- **Giving every head its own score note**: breaks alignment and every note count, since tied notes are one sounding note.

## Consequences
- Notation costs no file access and is deterministic for identical bytes, like the rest of the score.
- Parser and notation cannot disagree about note ids or ties, because they are produced in one pass.
- The parser carries more state per note, and any new element kind must be handled in the same pass.
- The linking invariant is the property the tests check, on every fixture.

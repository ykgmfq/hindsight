# 0006. Intonation reference: melodic-pythagorean-a, version 1

- Status: Accepted
- Date: 2026-12-13
- Feature: 001-headless-backend

## Context
The constitution forbids judging intonation against plain equal temperament alone and requires the reference to be
context-aware and named in every report. Scores may come from optical music recognition, so a reference that needs
key or harmony inference would be error-prone.

## Decision
One fixed reference, `melodic-pythagorean-a` version 1, shown as "Melodic intonation (Pythagorean, spelling-aware,
anchored at A)". Each note's reference pitch is equal temperament plus 1.955 cents x k, where k is the note's
distance in fifths from A on the line of fifths, taken from its written spelling (F = -1, C = 0, G = 1, D = 2,
A = 3, E = 4, B = 5, plus 7 per alteration, minus 3). Examples: C sharp +7.8 cents, D flat -15.6, F -7.8, E +2.0,
and the open strings C, G, D, A at -5.9, -3.9, -2.0 and 0.

Context-awareness comes from the notated spelling, which already encodes key and melodic function (C sharp versus
D flat). The reference is not client-selectable. Every report names it and its version. Reference versions are
independent of the API version, so old reports stay interpretable.

## Alternatives considered
- **5-limit just intonation relative to the tonic**: needs key and harmony inference, which is error-prone on OMR
  scores.
- **A fixed "high leading tone" rule only**: too narrow.

## Consequences
- Sharps and leading tones are judged high and flats low, and open strings sit where pure fifths tuned from A put
  them. This is the textbook string-player's melodic intonation.
- Deterministic and needs no harmonic analysis.
- Known limit: no adjustment for harmonic (just) context, such as a lowered third over a drone. That belongs to a
  later reference version.

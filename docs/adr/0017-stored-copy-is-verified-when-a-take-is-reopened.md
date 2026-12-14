# 0017. A file source re-hashes its stored copy whenever a take is re-opened

- Status: Accepted
- Date: 2026-12-14
- Feature: 005-io-module

## Context
A take keeps a verified read-only copy of its original file, and re-analysis reads that copy, never the player's original and never stored samples.
The copy lives in the engine's private work directory (0700, file mode 0400) for as long as the engine does (ADR 0008).
Re-analysis must fail with a specific reason, and leave the take and its earlier analyses untouched, when the copy is missing or no longer matches its recorded checksum.
Before the split, a vanished media file ended an analysis as `not_analysable` with `decode_error`.

## Decision
`FileSource::open` always checks that the stored copy exists, is a regular file, and has the recorded size and mode.
On every open after the first it also hashes the file and compares the SHA-256 with the recorded one.
Any mismatch is `StoredCopyChanged`, and the analysis ends `failed` with reason code `stored_copy_changed`.
Nothing already stored is modified.
The first open follows `prepare` in the same call chain, so it takes only the cheap check.

This replaces the old `decode_error` ending for a vanished file, deliberately.

## Alternatives considered
- **Hash on every open**: adds a full read of the copy to every first analysis for no gain, because the copy was just made and verified.
- **Never re-hash**: cannot detect an altered file of the same size, so the requirement to fail with a specific reason could not be met.
- **Keep reporting `decode_error`**: indistinguishable from a genuinely broken file, and it ends in `not_analysable`, which would suggest the recording is at fault.

## Consequences
- Adding a take costs nothing extra.
  A re-analysis of a 4 GiB copy pays one sequential read, which is seconds against a decode of up to 30 minutes of audio.
- A tampered or damaged copy is reported as the storage problem it is, and the earlier results stay readable.
- The checksum is not a security boundary, because the work directory is private to the process.
  It guards against damage and accidents.
- A source that keeps no copy (memory) has nothing to verify.
  A future live source must write a stored copy and be attached through a `FileSource` over it, so that it gets this check too.

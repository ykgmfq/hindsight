# Data model: record and save a take

Nothing is stored beyond the session except the file the player saves (FR-027, FR-040).
The engine's entities (score, take, analysis, report) are unchanged.

## Recording (in `hindsight-io`, one at a time)

A recording belongs to the app's session, not to a score's engine: it exists before any take does.

| State | Meaning | Holds | Leaves by |
|---|---|---|---|
| `Idle` | nothing started | nothing | `start` |
| `Recording` | the input is streaming | the capture thread's buffer, unreadable | `stop`, the limit, or a device failure |
| `Stopped` | finished, not saved | the samples (48 kHz mono) and an outcome | `save_to` → `Saving`, `discard` → `Discarded` |
| `Failed` | the input was lost or blocked | the samples captured before, if any, and the reason | `save_to` if there are samples, `discard` |
| `Saving` | the Opus file is being encoded and written | the samples, until the file is complete | `Saved` on success, back to `Stopped` or `Failed` (with the reason) on failure |
| `Saved` | written to the player's file | the path only | the file is then a take (below) |
| `Discarded` | dropped after confirmation | nothing | end |

**Outcome of `Stopped`**: `Stopped by the player` or `Reached the limit` (the engine's duration limit).
**Failure reason**: the IO module's plain message (FR-026).
**Start failure**: `start` returns the reason (no PipeWire, no input, input blocked) and the state stays `Idle`; nothing was opened.

A `Recording` has no method that returns samples, a level, a duration or a count (see the contract), so a state never exposes anything derived from the audio.

### Rules

- Only one recording exists at a time; a new one cannot start while one is `Recording`, `Stopped` or `Failed` with audio.
- Starting requires a loaded, consistent score (FR-007); the Record action is unavailable otherwise.
- `save_to` accepts a path once per recording unless it fails; an encoding or write failure returns the state to what it was before, with the samples intact, so the player can choose another place.
- While `Saving`, `discard` and a second `save_to` are refused; closing the window waits for the save to end (the quit warning still names the recording).
- Dropping a `Recording` that is `Recording` releases the input (existing behaviour of the capture source).

## Recording session (in the app)

What the window keeps about the recording beyond `Recording` itself.

| Field | Meaning |
|---|---|
| started at | wall-clock instant of the successful start, for the elapsed-time label |
| score | the score that was loaded at start; a recording can end up only as a take of this score |
| asking | whether "Discard this recording?" or the save chooser is open |

The recording is tied to the loaded score: opening another score is unavailable while recording (FR-040), so the score cannot change underneath it. A recording that is `Stopped` or `Failed` with audio counts as lost work in the quit warning, and Replace Score? lists it as well.

## Take created from a saved recording

Unchanged: a take labelled with the saved file's name, created through the existing `add_takes` path, whose media is the Opus file read-only (FR-014 as amended).
The Opus file is the only artefact of the recording in the engine's eyes, so nothing about the recording appears in `Take`.

## The saved file

Ogg Opus (`.opus`), one channel, 48 kHz (Opus's own rate), 96 kbps variable bitrate, from the recording's samples (the input is resampled to 48 kHz once, when it is not already 48 kHz, which PipeWire's graph usually is).
Lossy: it is not sample-exact with the recording.
Written once at the player's chosen path; read-only for the app afterwards.

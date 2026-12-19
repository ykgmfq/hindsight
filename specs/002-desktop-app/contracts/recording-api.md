# Contract: recording

Two interfaces: the Rust type the app uses, and what the player sees and can do.
Wording on screen goes through the translation mechanism (FR-032).

## 1. `hindsight_io::Recording`

The rustdoc is the reference once written; this fixes the shape and the rules.

```text
Recording::native(limit_seconds) -> Result<Recording, SourceError>
    The native backend. Probes the audio server (no input is opened).
    Err Unavailable: "PipeWire is not running" | "no audio input found" | "audio capture is not available on this build".

Recording::with_backend(backend, limit_seconds) -> Recording        // tests and tools

recording.start() -> Result<(), SourceError>
    Idle -> Recording. Returns once the input is streaming (5 s at most).
    Err StreamFailed: the input is missing or blocked. The state stays Idle.
    Err Unavailable: this system's FFmpeg cannot write Opus (checked first, before any input is opened).

recording.stop() -> Result<(), SourceError>
    Recording -> Stopped(by the player), or Failed if the input was lost.

recording.state() -> RecordingState
    Idle | Recording | Stopped(StopReason) | Failed(SourceError, has_audio: bool) | Saving | Saved | Discarded
    StopReason: Player | LimitReached
    Notices a recording that stopped by itself (limit, lost input) without a call.

recording.save_to(path) -> Result<(), SourceError>
    Stopped, or Failed with audio -> Saved. Encodes and writes the Opus file of the data model, on the calling thread (the app calls it from a worker).
    A write failure keeps the state and returns the reason.

recording.discard()
    Any state except Recording -> Discarded. The samples are dropped.
```

### Rules the tests keep

- **Silence**: `Recording` and its states carry no sample, level, duration, count or other value derived from the audio. The elapsed time shown to the player is the app's own wall clock.
- **Limit**: with `limit_seconds = n`, the recording stops by itself within one block of the nth second and its state is `Stopped(LimitReached)`; the saved file never holds more than `n` seconds.
- **Partial audio**: if the input is lost after samples were captured, the state is `Failed(.., has_audio: true)` and `save_to` writes exactly those samples.
- **Round trip**: a saved file, added as a take through `FileSource`, has the recording's length within one Opus frame, its pitch within the bounds of research R2 (tuning within 3 cents, onsets within one analysis frame), and no moved first onset. Lossy, so no equality.
- **No device is opened by**: `with_backend` with the stand-in, `native` itself (it probes only), `discard`, or dropping an `Idle` recording.
- **Source audit**: the app's `src` may name `Recording`, `RecordingState` and `StopReason`; it may not name `CaptureSource`, `CaptureBackend`, `CaptureSession` or `capture::`.

## 2. What the player sees

| Moment | Screen | Controls |
|---|---|---|
| Score view of a loaded, consistent score | header **Record** | Record |
| Recording, window wide | Score view with a bottom bar: "Recording", elapsed time `m:ss`, the limit stated once ("up to 30 minutes") | **Stop**, **Discard** |
| Recording, window narrow | a page in place of the score: the same three items | **Stop**, **Discard** |
| Stopped, by the player or by the limit | the save chooser (system's), file name suggested from the score's title and the time, filtered to `.opus` | chooser's own |
| Save chooser cancelled, or Discard pressed | dialog "Discard this recording?" | **Keep** (default) → chooser again, **Discard** (destructive) |
| Saving | the bar or page says "Saving" and everything is unavailable; the window stays responsive | none |
| Saved | the Takes view, with the file as a new take in the normal states | none new |
| Input lost, or none at the start | dialog with the IO module's reason; with audio the save chooser follows as after Stop | OK |
| Write failed (disk full, path gone) | dialog with the reason; the recording is kept, the chooser opens again after OK | OK |
| Stopped by the limit | a message naming the limit, then the save chooser | OK |

### While recording

- Unavailable: Open Score, Add Takes, opening a take, view switching, full-screen score, Preferences, Analyse Again (FR-040). Their controls are insensitive, not hidden.
- Closing or quitting shows the Quit? dialog with the recording named as lost (FR-027); Cancel is the default and leaves the recording running.
- The bar shows no level, waveform, pitch or score position (FR-003). The score can be scrolled by hand.
- The recording is announced to screen readers when it starts ("Recording started") and stops ("Recording stopped"); the elapsed time is not announced every second.

### Not changed

Take states, error sentences for the saved file's rejection, limits and reports are the file path's (FR-010 to FR-015).

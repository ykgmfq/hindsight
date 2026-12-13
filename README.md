# Hindsight

A cello practice companion that only speaks **after** you play.

No live cursor, tuner or colored notes while you play: real-time feedback
undermines play-by-ear skill. Record a take, then get a report.

## Plan

1. **Score in:** MusicXML (PDF via Audiveris later).
2. **Capture:** record a take with no on-screen feedback.
3. **Pitch:** pYIN (or CREPE) f0 tracking and onset detection.
4. **Align:** offline DTW/HMM alignment of the take to the score, robust to repeats, restarts and wrong notes.
5. **Report:** per-note cents deviation, aggregated across takes by pitch, string and position, against a context-aware reference (melodic/just intonation, not plain equal temperament). Example: "C#4 averages -18 cents (n=34), mostly on the A string after a shift."
6. **Ear training:** rate your own intonation before seeing the report, then compare.

## Stack (proposed)

Local web app: OpenSheetMusicDisplay for score display, Python backend
(librosa/pYIN), SQLite for takes and stats. Everything stays on your machine.

## Status

Idea stage.

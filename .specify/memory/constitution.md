<!--
Sync Impact Report (temporary; remove before commit)
- Version change: 1.0.0 → 1.1.0 (MINOR: new principle, expanded guidance)
- Modified principles: V (adds opt-in rule for off-machine services; title unchanged)
- Added sections: Principle VI (Scores Carry Provenance and Review Status); Technical
  Constraints bullets on score conversion and sidecar files
- Removed sections: none
- Deferred items: none
- Note: .venv was absent, so the template resolver ran with system python3.
-->
# Hindsight Constitution

## Core Principles

### I. Silence While Playing (NON-NEGOTIABLE)
During a take the application MUST NOT show or sound any real-time feedback about the
performance: no live cursor following the player, no tuner, no colored notes, no live pitch or
timing indicators. Capture is audio recording only. Feedback is produced exclusively after a
take has ended.
Rationale: real-time feedback undermines play-by-ear skill, which is the reason this product
exists. Any feature that conflicts with this principle MUST be rejected or redesigned.

### II. Offline Analysis, Robust to Real Playing
Analysis (f0 tracking, onset detection, score alignment) runs on completed takes. Alignment to
the score MUST tolerate repeats, restarts, skipped passages and wrong notes without discarding
the take. Analysis stages MUST be deterministic for identical inputs and be re-runnable on stored
takes when algorithms improve.
Rationale: practice is messy; a report that fails on the first mistake is useless.

### III. Context-Aware Musical Reference
Intonation MUST NOT be judged against plain equal temperament alone. Reports use a
context-aware reference (melodic / just intonation given the harmonic and melodic context), and
the reference used MUST be stated in the report. Rhythm deviation MUST be measured after
factoring out the player's overall tempo.
Rationale: judging against the wrong reference teaches the player the wrong corrections.

### IV. Actionable, Aggregated Reports
Reports MUST go beyond per-note numbers: deviations are aggregated across takes by pitch,
string, position and (for rhythm) section and subdivision, and report sample counts (n) so
confidence is visible. Findings SHOULD be phrased as concrete patterns the player can act on.
An ear-training step (rate yourself first, then compare) MUST precede showing a report where that
feature is enabled.

### V. Local-First, Private, Simple
All recordings, scores and statistics stay on the user's machine; no network upload or telemetry
of audio or practice data. Prefer the simplest design that works (YAGNI); added dependencies
and architectural layers MUST be justified in the plan. No audio, score or practice data
MAY be sent to any off-machine service (including cloud or LLM services) unless the user has
explicitly opted in for that specific use, and the use is recorded in the score's provenance.
Rationale: practice recordings are personal, and a small local tool is easier to trust and
maintain.

### VI. Scores Carry Provenance and Review Status
Every score used for analysis MUST record where it came from (hand-authored, publisher
MusicXML, or optical music recognition with tool and version) and a review status:
`unreviewed`, `checked` or `corrected`. Scores converted by OMR start as `unreviewed`. Any
report derived from an `unreviewed` score MUST say so visibly. A score whose measures do not
add up to the time signature MUST be flagged on import and MUST NOT be silently analyzed.
Rationale: a wrong score makes correct playing look like mistakes, which corrupts the very
statistics the product exists to produce.

## Technical Constraints

- Proposed stack: local web app, OpenSheetMusicDisplay for score display, Python backend
  (librosa/pYIN, with CREPE as an alternative), SQLite for takes and statistics. Deviations from
  this stack MUST be recorded in the relevant plan.
- Score input is MusicXML. PDF scores are converted ahead of time with Audiveris (run as a
  separate, external tool) and stored as sidecar files next to the PDF: `<name>.mxl` plus
  `<name>.omr.json` holding provenance and review status. The app reads sidecars; it MUST NOT
  modify or overwrite the user's PDFs.
- Repeats and endings MUST be unfolded from the score structure for alignment, not assumed to
  be correctly recognized by OMR.
- Pitch and timing algorithms MUST have automated tests using synthetic or fixture audio with
  known ground truth.

## Development Workflow

- Work follows Spec Kit: specify → plan → tasks → implement, each feature on its own branch.
- Every spec and plan MUST include a check against Principle I (no live feedback during capture).
- Changes to analysis or reference logic MUST include tests demonstrating the expected result on
  fixture takes.
- Commits are small and focused; commit messages describe the why.

## Governance

This constitution supersedes other practices. Amendments are made by editing this file through
`/speckit-constitution`, with the rationale recorded in the commit message. Versioning follows
semantic versioning: MAJOR for removing or redefining a principle, MINOR for adding a principle
or section or materially expanding guidance, PATCH for clarifications. Plans and reviews MUST
verify compliance with the principles, and any violation MUST be justified in writing in the plan
or rejected. Compliance is reviewed at each plan and before each merge.

**Version**: 1.1.0 | **Ratified**: 2026-12-13 | **Last Amended**: 2026-12-13

<!--
Sync Impact Report (temporary; remove before commit)
- Version change: 1.1.0 → 1.2.0 (MINOR: materially expanded guidance; no principle removed or
  redefined)
- Modified principles: none (Principle V is unchanged; the new architecture rules sit in
  Technical Constraints and apply its "simplest design" rule)
- Modified sections: Technical Constraints. The "proposed stack" (Python backend,
  librosa/pYIN with CREPE, SQLite, local web app, OpenSheetMusicDisplay) is replaced by binding
  rules, each stated as what is required: a compiled-language codebase, a single full-stack
  process, and in-process communication between components. No stack is named any more:
  language, libraries and storage are per-plan choices within these rules. Score conversion
  (PDF/OMR, Audiveris) is declared out of scope: the user provides MusicXML files and, for
  converted scores, the sidecar.
- Added sections: none
- Removed sections: none
- Templates: .specify/templates/plan-template.md, spec-template.md and tasks-template.md use
  generic constitution gates and need no change ✅
- Dependent feature docs: specs/001-headless-backend/plan.md records "a compiled language instead
  of Python" and "no local web app" as deviations. Both are now compliant, so its Constitution Check and
  Complexity Tracking should be refreshed ⚠ pending
- Deferred items: none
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

- **Compiled codebase**: all application code, including the engine, the GUI and any CLI, MUST
  be written in a compiled language and ship as native executables. Each plan chooses the
  language within this rule and records its choice. The rule covers shipped code only, so build
  scripts, Spec Kit scripts and fixture-generation commands may use any tooling.
  Rationale: one toolchain, native performance for audio analysis, and a single binary that is
  easy to trust and maintain.
- **Single full-stack process**: the application MUST run as one process that holds the engine
  (score import, take storage, analysis, reports) and the GUI together. Every executable (the
  GUI application, and any CLI) MUST embed the engine library and run its whole workflow
  within its own process.
- **In-process communication**: Hindsight's components MUST communicate through direct calls on
  the engine's library API.
  Rationale: with one local user and one process, direct calls are the simplest design that
  works (Principle V).
- **User-provided scores**: the user MUST provide every score as a MusicXML file (`.musicxml`
  or `.mxl`). Converting scores from other formats, such as PDF through optical music
  recognition, is outside Hindsight's scope and is done by the user beforehand, with tools of
  their choice. For a converted score, the user provides a sidecar `<name>.omr.json` next to
  `<name>.mxl`, holding its provenance (tool and version) and review status. The app opens the
  user's files read-only.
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

**Version**: 1.2.0 | **Ratified**: 2026-12-13 | **Last Amended**: 2026-12-13

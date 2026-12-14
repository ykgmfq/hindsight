# Implementation Plan: Desktop App

**Branch**: `002-desktop-app` | **Date**: 2026-12-13 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/002-desktop-app/spec.md`

## Summary

A GNOME desktop app (GTK 4 and libadwaita, in Rust) that embeds `hindsight-core` in its own process.
The player opens a MusicXML score, adds finished recordings as takes, and reads the engine's take and overview reports.
The score is drawn natively.
The GTK-free crate `hindsight-notation`, delivered by its own feature, lays out the engine's notation model with SMuFL (Bravura) glyph outlines.
It also places and draws the deviation marks, from generic annotations the app derives from each report.
The app's canvas only paints.
Because the engine parses the score once and the layout works from that parse, every notehead carries the engine's note id, and the marks sit on exactly the notes the engine measured.

The app shows performance data from report objects only.
The engine enforces the ear-training gate there, so the gate holds by construction.

Two prerequisites come from separate features:
1. **Engine run, API 1.1.0**: `Engine::notation`, and the missed, extra and jump data on `TakeReport` ([contracts/engine-api-1.1.md](./contracts/engine-api-1.1.md)).
2. **Renderer feature**: `crates/hindsight-notation` ([contracts/notation-renderer.md](./contracts/notation-renderer.md)), built on (1).

## Technical Context

**Language/Version**: Rust 1.100.1 (pinned in `rust-toolchain.toml`), edition 2024.

**Primary Dependencies**:
- `hindsight-core` (path dependency, API ≥ 1.1.0).
- `hindsight-notation` (path dependency, from the renderer feature).
- `gtk4` with feature `v4_16`, `libadwaita` with feature `v1_6`, and `glib` and `gio` from the same gtk-rs release.
- `gettext-rs` (system libintl).
- Test-only: headless `mutter`, `strace`, `flatpak-builder`.

**Storage**: none.
The engine holds the session in memory (FR-027), and the app keeps only report ids per take and UI state.

**Testing**:
- `cargo test`: the pure `present` module (states, errors, gate, marks, quit counts), and the dependency audit.
  Layout goldens belong to `hindsight-notation`.
- A `harness = false` GTK UI test binary under headless mutter.
- `tools/check-silence-and-network.sh` (strace).
- A test-only Flatpak sandbox run.
- Manual: the HIG review, Orca, and the usability test (see [quickstart.md](./quickstart.md)).

**Target Platform**: GNOME on Linux, x86_64 and aarch64.
GTK ≥ 4.16 and libadwaita ≥ 1.6 (GNOME 47+), tested on GNOME 50 and 51.

**Project Type**: desktop app (one new binary crate in the existing Cargo workspace).

**Performance Goals**:
- SC-004: every interaction < 100 ms while analysis runs.
- Notation layout of a 3,000-note score < 50 ms in release (renderer contract requirement 5).
- Scrolling at display refresh rate, with viewport culling and per-system render caching.
- SC-003 (report within the take's own length) is carried by the engine (001 perf tests).

**Constraints**:
- One process; no network sockets; no capture devices (FR-001, FR-025).
- Works sandboxed with portal file access only (FR-031).
- Narrowest width 360 px (SC-012).
- English, with all text through gettext (FR-032).
- Never reads `Analysis.result` (research R4).

**Scale/Scope**: one user; pieces up to about 3,000 unfolded notes; takes up to 30 minutes; a few dozen takes per score; about 8 screens and dialogs.

All points are settled in [research.md](./research.md).
None is left as NEEDS CLARIFICATION.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-checked after Phase 1 design (below).*

| Principle / Constraint | Status | How the design complies |
|---|---|---|
| **I. Silence While Playing** | ✅ | No capture code or capture dependency (dependency audit and strace check, R16). A take enters only as a finished file through `attach_media`. Nothing from a take is shown before it is `complete`, and progress shows stage and fraction only. The notation is static, scrolled by hand, and never follows or highlights anything in time. |
| **II. Offline, robust analysis** | ✅ n/a | Analysis is the engine's. The app shows restarts and skips (jumps, the attempt switcher) and keeps every take, including not-analysable ones. Analyse Again re-runs stored takes (FR-020). |
| **III. Context-aware reference** | ✅ | Every report shows the reference's name and version (FR-017, ui contract). Rhythm figures come from the engine after its tempo fit. |
| **IV. Actionable, aggregated reports** | ✅ | The Overview shows groups by pitch, string, position, section and subdivision with n and spread, and findings with n. The ear-training gate comes before any figure where enabled (R13), and is enforced by the engine because the app reads reports only (R4). |
| **V. Local-first, private, simple** | ✅ | No network, no telemetry, nothing persisted. New dependencies are justified below. No extra layers: plain gtk-rs, no Relm4, no `.ui` files or GResource (R1). The engine is used by direct calls. |
| **VI. Provenance and review status** | ✅ | Provenance and status are shown in the list, on the score page and in every report. The Score Origin dialog appears when there is no sidecar. The unreviewed notice is a banner. An inconsistent score is flagged with its issues, and adding takes is disabled. |
| **Compiled codebase** | ✅ | All shipped code is Rust. The glyph extraction script (Python via `uv`) is build tooling of the renderer feature, and its output is checked in. |
| **Single full-stack process** | ✅ | One process embeds `Engine`. No web view, no helper process (the OSMD/WebKitGTK option was rejected for this reason, among others, R2). |
| **In-process communication** | ✅ | Direct calls on `hindsight_core::Engine`. Blocking calls go through `gio::spawn_blocking` threads in the same process. |
| **User-provided scores; read-only** | ✅ | Opened through the system file chooser, read only by the engine (FR-014). |
| **Workflow: Principle I check in plan** | ✅ | This table, and the post-design re-check below. |

**Dependency justification (Principle V)**:
- `gtk4` and `libadwaita`: required by FR-028 (GNOME HIG), and the only toolkit with native GNOME style, adaptivity and portals.
- `gettext-rs`: required by FR-032, and the GNOME-standard translation mechanism.
- `hindsight-notation`: a workspace crate, not a third-party dependency.
  It is a separate crate so it builds and tests without GUI libraries and keeps layout free of GTK and report logic (research R19).

**Gate result (pre-research)**: PASS, with no violations.

## Project Structure

### Documentation (this feature)

```text
specs/002-desktop-app/
├── plan.md              # This file
├── research.md          # Phase 0: decisions R1–R19
├── data-model.md        # Phase 1: app-side entities, derived states, layout data
├── quickstart.md        # Phase 1: validation guide
├── contracts/
│   ├── engine-api-1.1.md   # what the separate engine run must deliver first
│   ├── notation-renderer.md # what the separate renderer feature must deliver
│   └── ui.md               # screens, words, marks, keyboard, guarantees
├── checklists/requirements.md
└── tasks.md             # Phase 2 (/speckit-tasks, not created here)
```

### Source Code (repository root)

```text
crates/
├── hindsight-core/                 # engine (API 1.1.0 delivered by the separate engine run)
├── hindsight-cli/                  # unchanged
├── hindsight-notation/             # score layout + annotation drawing (delivered by the separate renderer feature)
└── hindsight-app/                  # NEW: binary `hindsight-app`
    ├── Cargo.toml
    ├── src/
    │   ├── main.rs                 # gettext init, AdwApplication, engine creation
    │   ├── i18n.rs                 # text domain, locale dir (HINDSIGHT_LOCALEDIR for dev runs)
    │   ├── session.rs              # Session: engine handle, attach queue, polling, report history
    │   ├── present/                # GTK-free, unit-tested
    │   │   ├── take_status.rs      # TakeStatus + plain words (ui contract table)
    │   │   ├── errors.rs           # ErrorKind → translatable sentence
    │   │   ├── gate.rs             # ear-training visibility
    │   │   ├── marks.rs            # TakeReport → hindsight-notation annotations (shape, tier, role), occurrences
    │   │   ├── loss.rs             # quit LossSummary
    │   │   └── format.rs           # cents, ms, qpm, %, n formatting
    │   └── ui/
    │       ├── window.rs           # split view, breakpoints, actions, shortcuts
    │       ├── score_list.rs
    │       ├── score_page.rs       # Score / Takes / Overview stack
    │       ├── take_page.rs        # gate, Notation / Summary / Notes
    │       ├── score_canvas.rs     # paints Layout + annotation overlay with GSK; Role → style colour; selection; a11y announce
    │       ├── notes_table.rs      # GtkColumnView, accessible equivalent
    │       ├── overview.rs         # aggregate report
    │       ├── dialogs.rs          # Score Origin, Choose Part, Review Status, Quit?
    │       └── preferences.rs      # ear training switch
    └── tests/
        ├── present.rs  marks.rs  gate.rs  deps_audit.rs
        ├── ui/main.rs               # harness = false, headless mutter
        ├── sandbox/io.github.ykgmfq.Hindsight.Devel.json   # test-only, never published
        └── manual/hig-review.md
po/
├── POTFILES.in  LINGUAS  hindsight-app.pot
tools/
├── update-pot.sh
└── check-silence-and-network.sh
docs/adr/
├── 0010-gtk4-libadwaita-gui.md
├── 0011-native-notation-renderer.md        # written by the renderer feature; incl. the rejected OSMD/WebKitGTK option
└── 0012-reports-only-and-polling.md        # R4 + R9
```

**Structure Decision**: One new binary crate, `crates/hindsight-app`, joins the existing workspace (`members = ["crates/*"]`).
Report and state logic that needs no display (`present`) lives in a GTK-free module of the same crate, so it can be tested without a display.
It stays a module: it has no consumer but the app.
Score layout is the exception: it is the separately delivered crate `hindsight-notation` (research R19).
Neither the engine nor the layout is changed here.

## Phases (for `/speckit-tasks`)

0. **Prerequisites (separate features)**:
   - The engine run delivers API 1.1.0 per [contracts/engine-api-1.1.md](./contracts/engine-api-1.1.md).
   - The renderer feature then delivers `hindsight-notation` per [contracts/notation-renderer.md](./contracts/notation-renderer.md).

   App work that does not touch notation or the new report fields (session, dialogs, states, gate, translation scaffolding) may start before either lands.
1. **Skeleton**: crate, `AdwApplication`, window with split view and breakpoint, gettext set up, dependency audit test, UI test harness.
2. **US1 (P1)**: import flow and dialogs, score list with status, consistency banner, review status, playing order.
   Then the canvas over `hindsight-notation` (painting, culling, style following, selection), once the renderer has landed.
3. **US2 (P1)**: the file chooser for takes, the attach queue, take states in plain words, rejections and retry.
4. **US3 (P1)**: polling, the take report Summary, marks on the canvas, selection and details, the Notes table, Analyse Again, low confidence and not analysable.
5. **US5 (P2)**: preferences, the gate, the rating prompt.
   This comes before US4 so the Overview is built gate-aware.
6. **US4 (P2)**: Overview.
7. **Cross-cutting**: the Quit? dialog, style following, the 360 px pass, the keyboard pass, pseudo-locale, the strace check, the sandbox run, the HIG review, ADRs 0010–0012.

## Constitution Check (post-design re-check)

| Item | Result |
|---|---|
| I. Silence While Playing | ✅ Holds: the design adds no capture path, the gate and the reports-only rule hold by construction, and the canvas has no time-driven state. |
| V. Simplicity | ✅ One app crate with three third-party runtime dependencies, each justified, plus the workspace renderer crate (R19). The rejected OSMD/WebKitGTK option would have added a web engine, a helper process and JavaScript. |
| Single process / in-process / compiled | ✅ No new process, socket or interpreted shipped code. |
| VI. Provenance | ✅ Status is shown on every surface the ui contract lists (guarantee 4). |

**Gate result (post-design)**: PASS.

## Complexity Tracking

No constitution violations; nothing to justify.

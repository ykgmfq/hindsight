# Research: Desktop App

**Feature**: [spec.md](./spec.md) | **Plan**: [plan.md](./plan.md) | **Date**: 2026-12-13

Each entry records a decision, why it was made, and what else was considered.
Every open point in the Technical Context is settled here.

## R1. GUI toolkit

**Decision**: GTK 4 with libadwaita, through the gtk-rs bindings (`gtk4`, `libadwaita`, with `glib` and `gio` from the same release line).
Widgets are built in Rust code.
There are no `.ui` files, no Blueprint and no GResource bundle.

**Rationale**: FR-028 asks for the GNOME HIG, and libadwaita implements it: adaptive split views, breakpoints, the system light, dark and high-contrast styles, accent colours, alert dialogs and the system file chooser (portal-aware `GtkFileDialog`).
The bindings are mature, and they are Rust, so the GUI and the engine stay in one compiled codebase and one process (constitution: Technical Constraints).
Building widgets in code means there is one way to write a string (`gettext`) and one extraction path (R12), and no build-time resource compiler.

**Alternatives considered**:
- **Relm4** (an Elm-style layer over gtk-rs): a useful pattern, but it adds an architectural layer and a dependency the app does not need for a handful of pages (Principle V).
- **iced, egui, Slint**: none follows the GNOME HIG or the system style and accent, so FR-028 and SC-011 would mean imitating libadwaita by hand.
- **Composite templates or Blueprint**: idiomatic, but they need `glib-compile-resources` (and for Blueprint a Python compiler) at build time, plus a second gettext extraction path for UI files.

## R2. Drawing the score

**Decision**: A native renderer.
A GTK-free library crate, `hindsight-notation`, lays out the engine's notation model (R3) as a display list, delivered by its own feature (R19).
A custom GTK widget in the app paints that list through `GtkSnapshot` with `gsk::Path`.
The renderer also places and draws the deviation marks (R6) from annotations the app derives from the report.
The glyphs are SMuFL outlines from the Bravura font (SIL OFL 1.1), extracted once by a build-time script into a checked-in Rust table, together with Bravura's engraving defaults (line, stem and beam thickness).

**Rationale**: The renderer works from the engine's own parse, so every notehead carries the engine's `ScoreNote.id` exactly, and per-note marks need no matching step.
The notation subset in FR-004 (one staff, monophonic cello writing with the occasional chord) is small enough for a purpose-built layout.
Glyph outlines as vector paths scale cleanly on high-DPI displays and take the widget's foreground colour in every style.
The display list makes layout testable without a display (golden files in the renderer crate, R19).

**Alternatives considered**:
- **OpenSheetMusicDisplay in a WebKitGTK view** (proposed by the user and rejected by them on 2026-12-13): it engraves well, but OSMD parses the MusicXML again on its own and its notes do not carry the MusicXML note `id`.
  Placing marks would therefore need a heuristic mapping from OSMD notes to engine notes, which breaks on tied notes (the engine merges them) and on grace notes.
  It would also break the constitution: WebKitGTK always runs separate web processes, Rust and JavaScript would talk over a message channel, and the glue code would be JavaScript.
- **Verovio** (C++ via FFI, renders SVG): the same second-parser and mapping problem, plus a C++ build dependency and SVG rendering through librsvg.
- **LilyPond or MuseScore as a subprocess**: a second process, and output is images with no per-note hit regions.
- **Loading the Bravura font at runtime through Pango and fontconfig**: workable, but app-private font registration in GTK 4 is fiddly, and text shaping adds nothing for single glyphs.

## R3. Where the notation data comes from

**Decision**: An additive engine change, API 1.1.0: `Engine::notation(&ScoreId) -> Result<Notation>`.
The engine builds `Notation` in the same parse pass as `ScoreStructure`, from the selected cello part.
Each written notehead links to the engine note it belongs to.
A tied continuation links to the note it continues and is marked as a continuation.
See [contracts/engine-api-1.1.md](./contracts/engine-api-1.1.md).

**Rationale**: There is one MusicXML parser, so the drawn notes and the analysed notes cannot disagree.
The score bytes are read once, at import, so a sandboxed app needs no second file access and is not exposed to the file changing between reads (FR-031).
A new method keeps the change additive: `Include` and `Score` have public fields, so adding a field to either would break callers that build those structs.

**Alternatives considered**:
- **The app parses the MusicXML again**: a second parser that must stay in step with the engine, a second read of a file the sandbox may no longer grant, and the same note-mapping problem as R2.
- **`Include.notation` and `Score.notation`**: breaking for struct-literal callers within 1.x.

The spec says that whatever the app needs from the engine "is a separate engine change".
A separate engine run delivers it first (agreed with the user on 2026-12-13): its own spec, plan and branch, an updated 001 contract and a new API snapshot.
[contracts/engine-api-1.1.md](./contracts/engine-api-1.1.md) states what this feature needs from that run.
The app's tasks that touch notation or the new report fields depend on that run being merged.

## R4. Report data the app may show

**Decision**: The app shows performance data from `TakeReport` and `AggregateReport` only, and never reads `Analysis.result`.
For FR-016, `TakeReport` gains three additive fields (API 1.1.0): `missed` (note id, measure, pass), `extra` (time, the nearest preceding matched note, measured pitch) and `jumps` (kind, time, from and to note and measure).
From an `Analysis` the app reads only its id, state, progress, versions, `result_digest`, and, under the R13 rule, `outcome` and `outcome_reason`.

**Rationale**: The engine enforces the ear-training gate in `take_report`, but `Engine::analysis` returns the full result to any caller.
If every figure comes from a report, the gate holds by construction (FR-023, SC-006) and does not depend on UI discipline.
The 001 stability rules allow new fields on response types within 1.x.

**Alternatives considered**:
- **Read `Analysis.result` in the app and gate it there**: a second implementation of the gate, which a later page can forget.
- **Gate `Engine::analysis` in the engine**: it would change existing 1.0 behaviour that the CLI relies on.

## R5. Notation layout

**Decision**: A deterministic, single-staff layout, built by the renderer feature (R19).
The approach below was handed to that feature in [contracts/notation-renderer.md](./contracts/notation-renderer.md), whose spec takes over the detail:

- **Horizontal**: each measure is laid out at its natural width.
  Spacing grows with the logarithm of note duration, plus room for accidentals, clef, key and time changes, and barlines.
- **Systems**: measures fill a system greedily up to the available width (from the widget width, at a zoom-dependent staff size).
  Every system but the last is justified.
  The first measure of each system repeats the clef and key.
  A measure wider than the window gets a system of its own and scrolls horizontally, the only horizontal scrolling allowed (FR-029).
- **Vertical**: staff positions follow from the written pitch and the clef (bass, tenor, treble, and treble-8vb as written).
  Ledger lines are drawn.
  Stems follow MusicXML `<stem>` when given, and otherwise the middle-line rule, with voice 1 up and voice 2 down when two voices share the staff.
- **Beams**: from MusicXML `<beam>`, sloped by the end notes and clamped to one staff space.
  Flags are used otherwise.
  Tuplets show their number.
- **Accidentals**: from MusicXML `<accidental>` when present, otherwise from the key signature and the measure's earlier accidentals.
  Ties are drawn as curves, across systems as two halves.
- **Barlines**: regular, double, final and repeat barlines (with dots).
  Volta brackets carry their numbers, as open or closed endings.
- **Marks**: fingering above (`0` to `4`, thumb), string numbers as Roman numerals `I`–`IV` (the cello convention), with room reserved above and below each note in report views for the deviation marks (R6).

The app computes the layout once per width and staff size and caches it per system.
Drawing culls systems outside the viewport.

**Rationale**: This covers FR-004 for cello parts at the design scale (about 3,000 notes).
Its output is plain data (display list and hit regions), so it is testable headlessly.
Its cost is linear, so a re-layout on resize stays well under the 100 ms in SC-004.

**Alternatives considered**: Knuth-Plass style optimal line breaking (better balance, more code, not needed at this scale), and fixed measures per system (does not adapt to width, so FR-029 and SC-012 fail).

## R6. Deviation marks on the notation

**Decision**: Every analysed note carries up to two marks, which never rely on colour alone:

| Measure | Position | Shape | Direction | Colour role |
|---|---|---|---|---|
| Intonation (cents) | above the note | triangle | ▲ sharp, ▼ flat | sharp: warm, flat: cool |
| Onset (ms) | below the note | chevron | ◀ early, ▶ late | early and late: two further hues |

- **Size**: four tiers by amount.
  The first tier stays within the engine's finding threshold (`methods.finding_thresholds`), and the cut-offs between tiers are named constants in the contract (initial values: 5/15/30 cents and 20/50/100 ms), to be tuned in the usability test for SC-008.
- **Wrong pitch**: the notehead is circled and the intonation mark is left out.
- **Missed**: a dashed ring around the notehead.
- **Extra**: a small `+` after the nearest preceding matched note.
- **Jumps**: a labelled arrow at the measure the jump starts from, naming the target measure.
- **Excluded notes** (double stops, grace notes, ornaments, harmonics): no mark.
  Their counts appear in the report (FR-016).
- **Colours**: derived from the libadwaita palette in light, dark and high-contrast styles, with the canvas contrast checked by test (R11).

**Who does what**:
- **The app** turns the report into marks: shape kind, tier and colour role, in `present::marks`, using the tier cut-offs.
  The rules are in [contracts/ui.md](./contracts/ui.md#deviation-marks).
- **The renderer** owns their geometry and placement ([contracts/notation-renderer.md](./contracts/notation-renderer.md)), R19.

**Rationale**: Direction is carried by shape and position, so it holds for colour-blind players, in high contrast and in greyscale (FR-030).
Amount is carried by size, which matches the clarification of 2026-12-13.
Exact values appear on selection (R8).

## R7. Notes heard more than once (repeats, restarts)

**Decision**: When a take has more than one match for a written note (a repeat pass, or a restarted passage), the report view shows an occurrence switcher ("Pass 1 / Pass 2", "Attempt 1 / 2").
The latest pass, or the latest attempt after a restart, is shown by default.
The note details (R8) always list every occurrence of the selected note.

**Rationale**: Written notation has one notehead per written note.
Showing one occurrence at a time keeps each mark unambiguous, and the details keep every value reachable.

**Alternative considered**: the mean over occurrences, which hides the very difference a restart makes.

## R8. Selection and screen-reader access

**Decision**:

- The score canvas is one focusable widget with a roving selection.
  The selection moves with Left and Right (note), Up and Down (system), Home and End, and Page Up and Page Down, and a click selects the note under the pointer (hit regions from R5).
- The selected note's pitch, measure, beat, string and position, cents, milliseconds and status are shown in a native details panel built from labelled libadwaita rows.
  They are also announced with `gtk::Accessible::announce` (GTK ≥ 4.14).
- The report has a **Notes** view: a `GtkColumnView` table of every analysed note with the same values.
  It is the full screen-reader equivalent of the canvas.
  Its selection and the canvas selection stay in step.

**Rationale**: GTK cannot expose thousands of drawn glyphs as separate accessible objects cheaply, but a table of rows is exactly what screen readers handle well.
This meets FR-016 ("the same values MUST be available to screen readers") and FR-030 without per-glyph accessibles.

**Alternative considered**: one accessible child object per note (possible since GTK 4.10 through custom `GtkAccessible` implementations).
It means thousands of objects and an unproven experience in Orca, so it is deferred.

## R9. Threading, progress and the take queue

**Decision**:

- The blocking engine calls (`import_score`, `attach_media`) run through `gio::spawn_blocking`, and their results are awaited on the GLib main context.
- All other engine calls are made on the UI thread, which the 001 contract allows: they return within milliseconds.
- Progress is polled with `glib::timeout_add_local` every 200 ms, and only while some analysis is queued or running.
  The engine offers no events by design (silence rule), so polling is the contract.
- Several chosen files become takes at once, labelled with their file names.
  One sequential attach task copies them in order, and each take's analysis starts as soon as its media is complete.
  The engine's FIFO worker then runs the analyses in turn, and waiting takes show **Queued** (US2 #4).

**Rationale**: This keeps the UI responsive (SC-004, FR-015) without the app keeping a thread pool of its own.
Sequential copying avoids competing reads of several large files.

## R10. Adaptive layout

**Decision**:

- An `AdwNavigationSplitView`: the sidebar holds the score list, the content shows the selected score.
- Within a score, an `AdwViewStack` holds the pages **Score**, **Takes** and **Overview** (the aggregate report).
  An `AdwViewSwitcher` sits in the header when the window is wide, an `AdwViewSwitcherBar` at the bottom when it is narrow.
- A take opens as a pushed navigation page with the views **Notation**, **Summary** and **Notes**.
- An `AdwBreakpoint` collapses the split view below 600 sp.
- The minimum width is 360 px (SC-012).
- The only horizontal scroller is the score canvas, for a measure wider than the window.

**Rationale**: These are the HIG's standard adaptive patterns (FR-028, FR-029).
No function hides behind width: every action is in a page's header bar or in its content.

## R11. System style and colours

**Decision**:

- The canvas takes its ink from the widget's current foreground colour (`Widget::color`, GTK ≥ 4.10), and its accent from `AdwStyleManager` (`accent-color`, libadwaita ≥ 1.6).
- It redraws on `notify::dark`, `notify::high-contrast` and `notify::accent-color`, so a style change applies at once.
- The mark palette has one entry per style (light, dark, high contrast), taken from the GNOME palette.
- A unit test checks the contrast of each mark against its background at ≥ 3:1, the WCAG level for graphics.

## R12. Translation

**Decision**:

- All user-facing text goes through gettext with the `gettext-rs` crate, using the system libintl (glibc) and the text domain `hindsight-app`.
  Plurals go through `ngettext`, and context through `pgettext` where a word is ambiguous.
- `po/` holds `POTFILES.in`, an empty `LINGUAS` and the template `hindsight-app.pot`.
  The template is extracted with `xgettext --language=Rust` (GNU gettext ≥ 0.24).
  If that is unavailable, the `xtr` tool extracts the same keywords, which only affects the build tooling.
- Engine reasons are not shown as raw engine text.
  The app maps each `ErrorKind` (and its `detail`) to its own translatable sentence.
  A reason the app does not know falls back to the engine's message (spec edge case).
- A test runs the UI under a generated pseudo-locale (every msgid wrapped as `⟦…⟧`) and fails on any visible label without the markers.

**Rationale**: This is FR-032: English ships, and a language is added by dropping a `.po` file into `po/` with no code change.

## R13. The ear-training gate in the app

**Decision**: While ear training is on and a take has no rating:

- The take shows only **Analysis finished: rate this take to see the report**.
  Its outcome (analysed, low confidence, not analysable) is held back as well, because it judges the playing.
- No report call is made for display, no figure, mark or finding is drawn, and the take's list row shows no figure.
- The overview (aggregate) lists unrated takes as left out and does not reveal them (the engine already excludes them, under `excluded.unrated`).
- Giving a rating calls `set_rating` and then `take_report`.
  The engine locks the rating on that first success, and the report is shown with the rating beside it (FR-024).

The setting lives in a Preferences dialog and is passed to the engine with `set_settings`.
Like everything else it lasts for the session (FR-022, FR-027), so the app uses no GSettings schema.

**Rationale**: FR-023 and SC-006 forbid anything derived from the playing before the rating.
The outcome is such a judgement.
US5 #5 holds because the engine applies the setting to reports not yet returned.

## R14. Quitting

**Decision**: On `close-request` and on `app.quit`, the app counts what would be lost: takes, ratings, reports, and running or queued analyses.
If any take exists, an `AdwAlertDialog` names the counts ("3 takes, 2 ratings and 4 reports will be lost. 1 analysis is still running and will stop.") with **Cancel** (default) and a destructive **Quit**.
Scores alone do not warn: they are the player's own files, and they reopen next session.

## R15. Sandbox verification without packaging

**Decision**: A test-only Flatpak manifest under `crates/hindsight-app/tests/sandbox/` builds the executable in `org.gnome.Sdk` (with the `rust-stable` SDK extension) and runs it as a development app.
- **App id**: `io.github.ykgmfq.Hindsight.Devel`, taken from the repository's GitHub origin.
- **Permissions**: `--socket=wayland`, `--socket=fallback-x11`, `--share=ipc` and `--device=dri` only.
  There is no filesystem permission, no network and no audio device.
- **Codecs**: the manifest adds the Freedesktop codecs extension, so AAC and H.264 fixtures decode as they do on the host.
- **Not packaging**: there is no desktop entry, icon, metainfo or repository, and the manifest is never published.

The manual sandbox check opens a score and media from outside the sandbox through the file chooser portal, and confirms that import, attach and analysis work.

**Rationale**: The portal path (`/run/user/…/doc/…`) is only produced for a sandboxed app with an app id.
A plain bubblewrap wrapper gets no portal access, so it cannot exercise FR-031 for real.

**Alternatives considered**: running the binary inside `flatpak run org.gnome.Platform` (no app id, so portal behaviour is undefined), and a bubblewrap script (no portals).

## R16. Proving no capture and no network

**Decision**: Three layers:

1. **Dependencies**: a test fails if `cargo tree -p hindsight-app` contains an audio or video capture crate (`cpal`, `gstreamer*`, `pipewire*`, `alsa*`, `pulse*`, `v4l*`) or a networking crate (`reqwest`, `hyper`, `tokio`, `ureq`).
2. **Code**: the app uses no `GtkMediaStream`, `GtkVideo` or camera and device portals, and grep-based tests guard this.
3. **Runtime**: `tools/check-silence-and-network.sh` runs a scripted session (open score, add take, wait for the report) under `strace -f`.
   It fails on any `socket(AF_INET|AF_INET6|AF_PACKET…)`, any `open` of `/dev/snd/*` or `/dev/video*`, and any `connect` to a PipeWire or PulseAudio socket.

**Rationale**: This covers SC-001 and SC-007.
GTK's own D-Bus and Wayland sockets are `AF_UNIX` and allowed.

## R17. Testing the GUI

**Decision**:

- **Pure logic** sits in the GTK-free `present` module and is tested with plain `cargo test`.
  This covers plain-word states, error sentences, the gate, quit counts and mark computation.
  Layout goldens belong to the renderer crate (R19).
- **UI tests** run as one `harness = false` test binary on the GTK main thread, inside a headless compositor (`mutter --headless --wayland --virtual-monitor 1280x800`).
  They drive real widgets: the provenance dialog, a score import, a take queue, the ear-training gate, keyboard-only reachability (tab order), and the quit dialog.
- **Manual checks**: the HIG review (SC-011), Orca reading the Notes table, and the SC-008 usability test.
  These are listed in [quickstart.md](./quickstart.md).

**Alternative considered**: GTK's Broadway backend for headless tests, rejected because it opens a TCP listener, and tests should not have to carve an exception into R16.

## R18. Toolkit versions and build environment

**Decision**:

- **Minimum versions**: GTK ≥ 4.16 and libadwaita ≥ 1.6 (GNOME 47), enabled through the binding features `v4_16` and `v1_6`.
  These bring `AdwBreakpoint`, `AdwNavigationSplitView`, `AdwAlertDialog`, accent colours, `gsk::Path` and `Accessible::announce`.
- **Tested on**: GNOME 50 and 51 (both installed as Flatpak runtimes on the development machine).
- **Build environment**: the host is an image-based system without development headers.
  Development builds therefore run in a toolbox with `gtk4-devel`, `libadwaita-devel` and `ffmpeg-devel` (the engine already needs FFmpeg headers), and sandbox builds use the GNOME SDK (R15).
- **Rust toolchain**: unchanged (1.100.1, pinned in `rust-toolchain.toml`).

## R19. The score renderer as its own feature and crate

**Decision**: The score renderer is split out of this feature into a feature of its own (decided with the user on 2026-12-14).
It is delivered as the library crate `crates/hindsight-notation`:
- it depends on `hindsight-core` for types only, and on no GUI library;
- it takes `Notation` and returns systems, display items and per-note anchors;
- it places and draws generic annotations (shape, size tier, colour role, label) over a finished layout;
- it includes an SVG writer for goldens.

The app keeps the GTK canvas, which paints items and maps colour roles to style colours, plus selection and keyboard navigation.
It also keeps the meaning of the marks: `present::marks` turns a report into annotations, with the tier cut-offs and the gate in front of it.
The renderer never sees a report, cents or milliseconds.
[contracts/notation-renderer.md](./contracts/notation-renderer.md) states what this feature needs from it.

**Rationale**:
- **Separable**: the layout engine is the largest and least certain part of the work, and it has a clean interface.
  It can be specified, tested and reviewed on its own.
- **Parallel work**: the app's other work (import, takes, states, gate, reports, the Notes table) does not depend on it.
  Only the notation tasks wait.
- **Why a crate rather than a module**: a crate builds and tests without GTK and libadwaita development files, which suits CI and the image-based host.
  It also enforces the boundary: no GTK types and no report logic can leak into layout.
  It adds a crate boundary, not a runtime dependency, process or layer of calls (Principle V).

**Alternatives considered**:
- **A module inside `hindsight-app`** (the first version of this plan): simpler, but its tests need the GUI libraries to link, and the boundary is a convention only.
- **Putting layout in `hindsight-core`**: mixes presentation into the engine, against the engine's role in 001.
- **The app draws the marks itself, at anchors from the renderer** (the first version of R19): this splits geometry that depends on the layout across two crates.
  The app would have to reserve a guessed amount of room, collisions with fingerings and beams could not be prevented properly, and the goldens would not show what the player sees.
  Rejected on 2026-12-14.
- **The renderer takes report types**: this would tie the layout crate to report semantics and the gate.
  Generic annotations keep the renderer report-agnostic.

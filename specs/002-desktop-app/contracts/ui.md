# Contract: Desktop app user interface

**App id**: `io.github.ykgmfq.Hindsight` (`.Devel` for the sandbox test build) | **Binary**: `hindsight-app` | **Gettext domain**: `hindsight-app`

This is what the player and the tests may rely on: the screens, the words for states and errors, the deviation marks, the keyboard model and the guarantees.
The wording below is the English source text (msgid).
Where the code and this file disagree, this file wins until it is changed in review.

## Screens and navigation

```text
AdwApplicationWindow
└─ AdwNavigationSplitView                    (collapses below 600 sp)
   ├─ sidebar: "Scores"                       header: [Open Score…]  main menu (Preferences, Keyboard Shortcuts, About)
   │   └─ list of scores: title · provenance · review-status badge · "inconsistent" badge
   └─ content: selected score                 header: title, review-status badge, [Add Takes…]
       ├─ AdwViewStack (switcher in header when wide, bottom bar when narrow)
       │   ├─ "Score"     notation (static), consistency banner, provenance & review row, playing order
       │   ├─ "Takes"     take list: label · state in plain words · progress (stage + fraction only)
       │   └─ "Overview"  aggregate report (US4)
       └─ pushed page per take (AdwNavigationView)
           header: take label, [Analyse Again]
           ├─ gate: rating prompt (ear training on, unrated) — replaces the whole page content
           └─ AdwViewStack: "Notation" (marks) · "Summary" (figures) · "Notes" (table)
```

The empty state (no scores yet) is an `AdwStatusPage`: "Open a MusicXML score to begin", with an **Open Score…** button.

## Dialogs

| Dialog | When | Content | Result |
|---|---|---|---|
| **Score Origin** (`AdwAlertDialog` with extra child) | opening a score without an OMR sidecar (FR-006) | Origin: ◉ Written by hand / ○ Publisher MusicXML. Review status: ◉ Unreviewed / ○ Checked / ○ Corrected | **Import** → `import_score` with `provenance` and `review_status`; **Cancel** → nothing added |
| **Choose Part** | `AmbiguousPart` from the engine (US1 #8) | radio list of the parts the engine names in `detail` | **Import** → retry with `part_id`; **Cancel** → nothing added |
| **Change Review Status** | the review row on the Score page | Unreviewed / Checked / Corrected | `set_review_status`; earlier reports keep theirs |
| **Quit?** | close or quit while any take exists (FR-027) | counts of takes, ratings and reports lost, plus running analyses that will stop | **Cancel** (default) / **Quit** (destructive) |
| **Preferences** (`AdwPreferencesDialog`) | menu, Ctrl+, | switch "Rate takes before seeing the report" (ear training), off by default | `set_settings` |

Opening a score that is already in the list shows a toast naming it ("This score is already open as “<title>”") and selects it (FR-009).
A name clash adds the score and shows a banner on its Score page.
File choosers are `GtkFileDialog`, filtered to `.musicxml, .xml, .mxl` (scores) and to audio and video (takes, multiple selection).

## Take states in plain words (FR-012)

The app shows each take's state as one of these phrases.
Which one applies is decided in `present::take_status` from the engine values: `Take.state`, `media_in_progress`, `last_media_error`, the latest `Analysis.state` and `outcome`, and the gate.

| Condition (first match wins) | Words | Extra |
|---|---|---|
| `media_in_progress` | Copying recording… | spinner |
| `state = receiving` and `last_media_error` set | Recording not usable | the media error sentence below, plus **Choose Another File…** |
| `state = receiving` | Waiting for recording | |
| latest analysis `queued` | Queued | |
| latest analysis `running` | Analysing — {stage} | progress bar (`fraction`), stage words below |
| latest analysis `failed` | Analysis failed | the reason, plus **Analyse Again**; if an earlier report exists, it stays in view below the reason (FR-020) |
| `succeeded`, ear training on, no rating | Analysis finished — rate this take to see the report | outcome held back (research R13) |
| `succeeded`, outcome `analysed` | Analysed | |
| `succeeded`, outcome `low_confidence` | Low confidence | the reason |
| `succeeded`, outcome `not_analysable` | Not analysable | the reason |
| `state = complete`, no analysis | Ready to analyse | (transient: analysis starts automatically) |

Stage words: Decoding audio · Tracking pitch · Finding note starts · Aligning to the score · Building the report.

## Error sentences (FR-013, FR-026)

Each engine `ErrorKind` gets an app sentence, with placeholders filled from the engine's `detail`.
Excerpt (the full table lives in `present::errors` and the `.pot` file):

| Kind | Sentence |
|---|---|
| `InvalidScore` | “{file}” is not a MusicXML score the app can read: {engine detail summary}. |
| `InvalidSidecar` | The OMR sidecar “{file}” is not valid: {problem}. Nothing was added. |
| `DuplicateScore` | (toast, see above) |
| `ScoreInconsistent` | Takes cannot be added: {n} measures do not match their time signature. |
| `UndecodableMedia` | “{file}” could not be decoded as audio or video. |
| `NoAudioTrack` | “{file}” contains video but no audio track. |
| `TooLarge` | “{file}” is larger than the limit of {limit}. |
| `TooLong` | “{file}” is longer than the limit of {limit}. |
| `SourceChanged` | “{file}” changed while it was being copied. If it is still being written, try again when it is finished. |
| `Interrupted` | Reading “{file}” stopped part-way. Try again. |
| unknown kind (including `SourceNotFinished`, which the app cannot reach) | the engine's message, unchanged |

Analysis endings that come with a reason code (`outcome_reason`, or `error` for a failed analysis):

| Reason | Sentence |
|---|---|
| `stored_copy_changed` | The saved copy of this recording is missing or has changed, so it cannot be analysed again. The earlier report is kept. |
| `source_failed` | Reading this recording stopped part-way: {engine message}. |
| `decode_error` | “{file}” could not be decoded as audio. |
| any other code | the engine's message, unchanged |

## Deviation marks

`present::marks` turns a `TakeReport` (only; research R4, R6) into `hindsight-notation` annotations.
The renderer draws and places them ([004 FR-016 to FR-022](../../004-notation-renderer/spec.md)); the tables name them by their `hindsight_notation::Mark` variants.

| Report data | Mark | Role |
|---|---|---|
| `ReportNote` `correct`, `deviation_cents` ≥ 0 | `Above TriangleUp` (▲ sharp) | `Sharp` (warm hue) |
| `ReportNote` `correct`, `deviation_cents` < 0 | `Above TriangleDown` (▼ flat) | `Flat` (cool hue) |
| `onset_deviation_ms` < 0 | `Below ChevronLeft` (◀ early) | `Early` |
| `onset_deviation_ms` ≥ 0 | `Below ChevronRight` (▶ late) | `Late` |
| `wrong_pitch` | `Head Ring`, no `Above` | `Attention` |
| `missed` entry | `Head DashedRing` | `Attention` |
| `extra` entry | `After { note_id: after_note_id }` (`None` before the first note) | `Attention` |
| `jumps` entry | `Jump` from note or measure to note or measure, label “Restart to m. {to}” / “Skip to m. {to}” (translated) | `Ink` |

Size tier from the absolute value (initial cut-offs, to be tuned for SC-008; the renderer owns the scale per tier, 0.4 to 1.0):

| Tier | Cents | ms |
|---|---|---|
| 1 | < 5 | < 20 |
| 2 | < 15 | < 50 |
| 3 | < 30 | < 100 |
| 4 | ≥ 30 | ≥ 100 |

- **Low confidence and not analysable**: no marks, and the Notation view shows a banner with the reason (FR-018).
- **Occurrence switcher**: shown when any note has more than one occurrence (pass or attempt).
  The default is the latest one (research R7).
- **Note details panel**: selecting a note shows pitch, measure, beat, string and position, then each occurrence's cents (±0.1), ms (±1) and status.
  The same text is announced to screen readers.
- **Colours**: the canvas maps each `Role` to a colour per style (light, dark, high contrast), with contrast against the canvas ≥ 3:1.
  Direction is never carried by colour alone.

## Reports (FR-016–FR-020)

- **Every report** (take and overview) shows at its top:
  - the intonation reference, as “Reference: {name} (version {version})”;
  - the score's review status at report time;
  - the unreviewed notice when `unreviewed_notice` is set, as an `AdwBanner`;
  - the n beside each figure.
- **Summary view of a take**:
  - the tuning offset from A4 = 440 Hz, as “{±x} cents”;
  - tempo by section pass, with drift %;
  - counts of correct, wrong-pitch, extra and missed notes;
  - left-out counts with reasons (double stops, grace notes, ornaments, harmonics, rhythm not fitted);
  - the rating, when present.
- **Analyse Again**: starts a new analysis and shows the new report next to the previous one (R21).
  Each names its versions: “Analysis {analysis_version} · Reference {name} {version} · Decoder {decoder}”.
  A line says “Same result as before”, or “Result changed: tuning offset {a} → {b} cents, {n} of {m} notes differ”.
  Earlier reports stay reachable from a “Previous reports” list.
  If the stored copy of the recording is gone or changed, the take shows the reason and keeps the earlier report in view.
- **Overview**:
  - groups by pitch, string, position, section and subdivision, each with mean, spread (sd) and n;
  - the findings text with its n;
  - a “Low sample” banner when `low_sample` is set;
  - left-out takes by reason;
  - notes left out of the string and position groups.

## Notation size

The notation has one fixed size: the renderer's default staff size scaled by the system text scale (R20).
It has no zoom control and no zoom shortcut, and it is laid out again when the text scale changes.

## Keyboard

| Keys | Action |
|---|---|
| Ctrl+O | Open Score… |
| Ctrl+Shift+O | Add Takes… (selected score) |
| Ctrl+R | Analyse Again (open take) |
| Ctrl+, | Preferences |
| Ctrl+? | Keyboard Shortcuts |
| Ctrl+W / Ctrl+Q | Close window / Quit (with the Quit? dialog when needed) |
| F10 | Main menu |
| Alt+1 … Alt+3 | Switch view in the current view stack |
| Score canvas: ← → | Previous / next note |
| Score canvas: ↑ ↓ | Previous / next system |
| Score canvas: Home / End, Page Up / Page Down | First / last note, scroll by a screen |
| Score canvas: Enter | Move focus to the note details |
| Score canvas: Escape | Clear the selection |

Every control can be reached with Tab and Shift+Tab, and every dialog has a default and a cancel response.

## Guarantees tests rely on

1. **Silence rule**: no input device is opened, nothing from a take is shown before it is `complete`, and the score never moves by itself (FR-001–FR-003).
2. **Reports only**: figures and marks come from report objects only, never from `Analysis.result` (FR-021, FR-023).
3. **Gate**: with ear training on and no rating, no page, row, tooltip, announcement or overview shows a figure, finding, mark or outcome of that take (FR-023, SC-006).
4. **Status everywhere**: the review status is visible in the score list, on the score page, and in every report (FR-005, FR-017).
5. **Read-only**: user files are only read (FR-014).
6. **No network**: the app opens no `AF_INET` or `AF_INET6` socket (FR-025, SC-007).

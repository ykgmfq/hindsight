# Data Model: Headless Backend

**Feature**: [spec.md](./spec.md) | **Research**: [research.md](./research.md) | **Contract**: [contracts/engine-api.md](./contracts/engine-api.md), [contracts/hindsight-types.schema.json](./contracts/hindsight-types.schema.json)

This describes the entities the `Engine` keeps in memory while it lives, which is the whole scope of FR-019's
removal. Their serialised JSON shapes are defined in the contract. This file gives fields, relationships, validation rules and state
transitions. Time inside a score is exact rational quarter notes, written as strings such as `"3/2"`. Time inside a
take is seconds.

Identifiers are opaque strings with a type prefix: `scr_`, `tak_`, `ana_` and `rep_`, each followed by a UUIDv4 in
hex. They are not used in any analysis computation, so they do not affect determinism.

```text
Settings (1)

Score 1 ──< Take 1 ──< Analysis 1 ──< Report (take)
  │            └── 0..1 SelfRating
  └──< Report (aggregate) >── many Analysis (latest successful one per take)
```

---

## Score

| Field | Type | Rules |
|---|---|---|
| `id` | `scr_…` | Assigned on import. |
| `title` | string | From `<work-title>`, else `<movement-title>`, else the file name stem. |
| `source` | {`path`, `format` (`musicxml` \| `mxl`), `size_bytes`, `sha256`, `sidecar_path` (or null), `sidecar_detected` (bool)} | `path` is the client's file at import time. `sha256` is taken over the score bytes read then and used to detect duplicates. |
| `part` | {`id`, `name`} | The part used (research R4). |
| `provenance` | Provenance | Required. See below. |
| `review_status` | `unreviewed` \| `checked` \| `corrected` | OMR scores always start `unreviewed`. Others use the client's value, default `unreviewed`. |
| `review_history` | list of {`status`, `changed_at`} | Appended on every change, oldest first. |
| `consistency` | {`consistent`: bool, `issues`: list of ConsistencyIssue} | Fixed at import (research R5). |
| `measures` | list of Measure | Written order. |
| `notes` | list of ScoreNote | Written order. |
| `unfolded` | {`measure_order`: list of {`occurrence`, `measure_index`}, `events`: list of UnfoldedEvent, `fallback`: bool} | `fallback` = true when the repeat structure could not be unfolded and the written order is used (with a warning). |
| `sections` | list of Section | At least one. |
| `warnings` | list of {`code`, `message`, `detail`} | For example `name_conflict`, `unfold_fallback` or `unknown_marking`. |
| `imported_at` | timestamp | |

A score's content never changes after import. Only `review_status` (and so `review_history`) can change (FR-005).
The backend reads the user's score and sidecar files once, read-only, and keeps the bytes. It never writes, renames
or deletes the user's files (FR-008).

### Provenance

| Field | Type | Rules |
|---|---|---|
| `kind` | `hand_authored` \| `publisher_musicxml` \| `omr` | `omr` exactly when a sidecar was supplied. |
| `omr_tool`, `omr_tool_version` | string | Required when `kind = omr` (from the sidecar). |
| `source_pdf` | string or null | The PDF file name from the sidecar, for information only. |
| `converted_at` | timestamp or null | From the sidecar. |
| `sidecar_review_status` | review status or null | As recorded in the sidecar. Informational (research R20). |
| `off_machine_uses` | list of {`service`, `purpose`, `opted_in_at`} | Always empty in this feature (FR-020). |

The sidecar format is defined in [contracts/omr-sidecar.schema.json](./contracts/omr-sidecar.schema.json).

### Measure

`index` (0-based, written order), `number` (MusicXML `number` attribute, as a string), `time_signature`
{`beats`, `beat_type`}, `expected_length` and `actual_length` (rationals), `implicit` (bool), `barline_left` and
`barline_right` (style, repeat direction and times, ending numbers and type), `jumps` (segno, coda, D.C., D.S., Fine
and To Coda marks from `<sound>`), and `section_id`.

### ConsistencyIssue

`measure_index`, `measure_number`, `voice`, `expected_length`, `actual_length`, `kind` (`overfull` \| `underfull`).

### ScoreNote

| Field | Type | Rules |
|---|---|---|
| `id` | string | Stable within the score, for example `m12-v1-n3`. |
| `measure_index`, `voice` | int, string | |
| `offset` | rational | Offset within the measure. |
| `duration` | rational | Sounding duration after merging ties. |
| `pitch` | {`step`, `alter`, `octave`, `midi`, `name`} | Written spelling is kept, for example `C#4`, because the reference depends on it (research R10). `<transpose>` is applied. |
| `kind` | `single` \| `simultaneous` \| `grace` | `simultaneous` for chord or double-stop members (spec clarification). |
| `measure_excluded_reason` | null \| `ornament` \| `harmonic` | Aligned, but never measured for intonation (research R4). |
| `string` | 1–4 or null | Only from `<technical><string>`. 1 = A, 2 = D, 3 = G, 4 = C. |
| `fingering` | 0–4, `thumb` or null | Only from `<technical>`. |
| `position` | string or null | Derived only when `string` and `fingering` are both present (research R13). |
| `subdivision` | `beat` \| `1/2` \| `1/4` \| `3/4` \| `1/3` \| `2/3` \| `other` | From `offset` relative to the beat (research R14). |
| `section_id` | string | |

### UnfoldedEvent

`index` (0-based in playing order), `occurrence` (the index into `measure_order`), `note_ids` (one id for a single
or grace note, several for a simultaneous event), `beat` (rational, quarter notes from the start of the unfolded
piece), `section_pass` ({`section_id`, `pass`}, where pass is 1-based), `is_measure_start` (bool, a legal jump
target for alignment, research R9).

### Section

`id`, `label` (rehearsal text, title text, `"Whole piece"`, or `"mm. a–b"`), `source` (`rehearsal_mark` \|
`double_barline` \| `title` \| `whole_piece`), `first_measure_index`, `last_measure_index`.

---

## Take

| Field | Type | Rules |
|---|---|---|
| `id` | `tak_…` | |
| `score_id` | `scr_…` | Must exist when the take is created. |
| `label` | string or null | Free text from the client. |
| `state` | `receiving` \| `complete` \| `analysed` | See the transitions below. |
| `created_at`, `completed_at` | timestamps | `completed_at` is set on the move to `complete`. |
| `last_media_error` | null \| `interrupted` \| `source_changed` \| `undecodable_media` \| `no_audio_track` \| `too_large` \| `too_long` | Set when an `attach_media` attempt fails, and cleared when one succeeds. |
| `media_in_progress` | bool | True while a copy is running. A second `attach_media` on the same take is refused with `media_in_progress`. |
| `media` | MediaInfo or null | Null until the take is `complete`. |
| `rating` | SelfRating or null | |
| `analysis_ids` | list | Newest last. |

### MediaInfo

`source_path` (the client's path), `stored_path` (the backend's read-only copy, which clients may read to retrieve
the file unchanged), `size_bytes`, `sha256`, `container` (the FFmpeg format name),
`duration_seconds`, `has_video` (bool), `audio_track_count`, and `audio_track` {`stream_index`, `codec`,
`channels`, `sample_rate`, `language`, `title`, `is_default`, `selection_reason` (`default_disposition` \|
`first_audio_stream`)}.

These are container facts from the probe. None of them is derived from the performance.

### State transitions

```text
            attach_media OK (whole file copied, source unchanged, audio stream probed)
 receiving ───────────────────────────────────────────────────────────────▶ complete
   │  ▲                                                                       │
   └──┘ copy interrupted / source changed / undecodable / no audio / limits   │ first Analysis succeeds
        (partial or rejected copy discarded; last_media_error set)            ▼
                                                                          analysed
```

The rules below enforce the silence rule (Principle I, FR-010, SC-007):

- While a take is `receiving`, every analysis or report request is refused with `take_not_complete`, and
  `media.stored_path` is null. Nothing derived from the performance exists yet: the file is not decoded beyond the
  container probe, which runs only once the whole copy is done.
- `complete` and `analysed` are final with respect to media. A second `attach_media` is refused with
  `media_already_complete`.
- The API has no streaming input, no callbacks and no events, so nothing about a take can reach the caller during
  capture.

---

## SelfRating

`value` (`poor` \| `average` \| `above_average`), `rated_at`, `locked` (bool).

- Any other value is refused with `invalid_rating`, and the error names the allowed values.
- A rating can be set once the take exists, in any state.
- `locked` becomes true when the take's report is first returned. After that, changes are refused with
  `rating_locked` (research R20).

---

## Analysis

| Field | Type | Rules |
|---|---|---|
| `id` | `ana_…` | Each run creates a new Analysis, so results are never overwritten. |
| `take_id`, `score_id` | ids | |
| `state` | `queued` \| `running` \| `succeeded` \| `failed` | See the transitions below. |
| `progress` | {`stage`, `fraction` 0–1} | Stages are `queued`, `decoding`, `pitch`, `onsets`, `aligning`, `reporting` and `done`. It carries no data about the performance. |
| `versions` | {`analysis_version`, `reference` {`id`, `version`}, `decoder` (the libavcodec version)} | Recorded at the start (research R16). |
| `score_review_status` | review status | A snapshot taken when the run starts. |
| `outcome` | null \| `analysed` \| `low_confidence` \| `not_analysable` | Set when the state is `succeeded`. |
| `outcome_reason` | null or {`code`, `message`} | Required for `low_confidence` and `not_analysable`. |
| `error` | null or {`code`, `message`} | Set when the state is `failed`, for internal errors only. |
| `queued_at`, `started_at`, `finished_at` | timestamps | |
| `result` | AnalysisResult or null | Present when the state is `succeeded` and the outcome is not `not_analysable`. |
| `result_digest` | hex SHA-256 or null | Taken over the canonical JSON of `result` and `outcome`. |

```text
queued ──▶ running ──▶ succeeded (outcome: analysed | low_confidence | not_analysable)
                  └──▶ failed (internal error; take unchanged; can be re-run)
```

Preconditions for creating an analysis:

- The take is `complete` or `analysed`. Otherwise the request is refused with `take_not_complete`.
- The score's `consistency.consistent` is true. Otherwise it is refused with `score_inconsistent`.

### AnalysisResult

| Field | Content |
|---|---|
| `duration_seconds` | Length of the decoded audio. |
| `tuning_offset_cents` | The take's A relative to A4 = 440 Hz (research R8). |
| `alignment` | {`confidence` 0–1, `threshold` (0.60), `jumps`: list of {`kind` (`restart` \| `skip_forward`), `at_seconds`, `from_event`, `to_event`}} |
| `tempo` | {`overall_qpm`, `section_passes`: list of {`section_id`, `pass`, `mean_qpm`, `ratio_to_overall`, `start_qpm`, `end_qpm`, `drift_percent`, `n`}} |
| `matches` | List of {`event_index`, `note_id`, `onset_seconds`, `offset_seconds`, `measured_cents` (absolute, MIDI×100), `reference_cents`, `deviation_cents` (after removing the offset), `onset_deviation_ms` or null (`rhythm_unfitted`), `status` (`correct` \| `wrong_pitch`), `after_shift`}. For `low_confidence` results, `deviation_cents` and `onset_deviation_ms` are null (FR-011a). |
| `extra_notes` | List of {`onset_seconds`, `measured_cents`}. Played notes with no score note. |
| `missed_event_indices` | Score events inside the aligned range that were not played. |
| `excluded_counts` | {`simultaneous`, `grace`, `ornament`, `harmonic`, `rhythm_unfitted`}. The number of score notes in the aligned range left out of measurement, by reason. `simultaneous` is required in every report (FR-011). |

---

## Report

A report is an immutable record. It is built from an analysis, or from a set of analyses, together with the score's
review status at build time. Rebuilding with the same inputs returns the existing record (research R20).

### Common fields

| Field | Rules |
|---|---|
| `id` (`rep_…`), `kind` (`take` \| `aggregate`), `score_id`, `created_at` | |
| `reference` | {`id`: `melodic-pythagorean-a`, `version`, `name`: "Melodic intonation (Pythagorean, spelling-aware, anchored at A)"}. Present in every report (FR-013, SC-008). |
| `score_review_status` and `unreviewed_notice` | `unreviewed_notice` is a non-null sentence whenever the status is `unreviewed` (FR-017). |
| `groups` | {`by_pitch`, `by_string`, `by_position`, `by_section`, `by_subdivision`}. Each is a list of GroupStat. |
| `grouping_exclusions` | {`no_string_marking`: n, `no_position`: n}. Notes left out of the string and position groups (FR-015). |
| `findings` | List of Finding (research R14). |
| `low_sample` | bool |
| `methods` | {`analysis_versions`, `confidence_threshold`, `finding_thresholds`, `position_derivation`: "closed-hand approximation", `tempo_unit`: "qpm"} |

`GroupStat` is {`key`, `intonation` {`n`, `mean_cents`, `median_cents`, `sd_cents`, `se_cents`}, `rhythm` {`n`,
`mean_ms`, `median_ms`, `sd_ms`, `se_ms`}}. Each group gives n even when it is small (FR-015).

`Finding` is {`kind` (`intonation` \| `rhythm`), `text`, `group` {`dimension`, `key`}, `mean`, `unit`, `n`,
`takes`, `qualifiers`}.

### Take report fields

`take_id`, `analysis_id`, `outcome`, `outcome_reason`, `tuning_offset_cents`, `alignment` {`confidence`,
`threshold`, `low_confidence`: bool}, `tempo` (as in AnalysisResult), `notes` (the per-note list; empty when the
outcome is `low_confidence`), `counts` {`matched`, `correct`, `wrong_pitch`, `extra`, `missed`, `excluded`
(the AnalysisResult `excluded_counts`)}, and `rating` (a SelfRating, present only when ear training was on when
the report was returned).

- `low_confidence`: `notes`, `groups` and `findings` are empty, `tuning_offset_cents` is still given, and
  `outcome_reason` explains why.
- `not_analysable`: only the common fields, `outcome` and `outcome_reason` are filled.

### Aggregate report fields

| Field | Rules |
|---|---|
| `included` | A list of {`take_id`, `analysis_id`, `analysis_version`}, using each take's latest successful analysis whose outcome is `analysed`. |
| `excluded` | {`low_confidence`, `not_analysable`, `not_analysed`, `unrated`}. Takes left out, by reason (FR-015 and research R20). Always present, even when 0. |
| `takes_total` | All takes of the score. |

An aggregate covers takes of one score only (spec clarification). It holds no per-note list and no tempo
breakdown. Its `by_section` groups give drift and tempo figures per section across the takes.

---

## Settings

| Field | Type | Default |
|---|---|---|
| `ear_training_enabled` | bool | `false`. Set through `Engine::set_settings`, or with the CLI flag `--ear-training`. |
| `limits` | {`max_media_bytes`, `max_media_seconds`} | 4 GiB and 1 800 s. Set in `EngineConfig` when the engine is created. |

---

## Validation rules mapped to requirements

| Rule | Requirement |
|---|---|
| Paths must be absolute and name readable regular files; otherwise `invalid_path` | FR-021 |
| Score must parse as MusicXML or MXL, and the sidecar must validate against its schema; otherwise `invalid_score` or `invalid_sidecar` | FR-003, FR-021 |
| Provenance and review status present on every score; OMR scores start `unreviewed` | FR-004 |
| Inconsistent score: analysis refused with `score_inconsistent` | FR-006 |
| Media must be complete before anything derived from the performance exists | FR-010, SC-007 |
| `undecodable_media`, `no_audio_track`, `not_found`, `take_not_complete`, `rating_required`, `invalid_rating`, `rating_locked`, `duplicate_score`, `analysis_not_ready`, `media_already_complete`, `media_in_progress`, `invalid_path` | FR-021 |
| Reference, sample counts and review status in every report | SC-008 |
| Low-confidence takes give no per-note deviations and are left out of aggregates, with the number left out stated | FR-011a, FR-015, SC-011 |

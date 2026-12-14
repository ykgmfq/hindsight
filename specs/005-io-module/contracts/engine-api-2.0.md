# Contract delta: engine API 1.1.0 → 2.0.0

What changes in [`specs/001-headless-backend/contracts/engine-api.md`](../../001-headless-backend/contracts/engine-api.md) and `hindsight-types.schema.json`.
These edits are made **first** (plan phase 0), and the tests then drive the code.
Everything not listed here is unchanged.

## Why a major version

The 1.x rule allows additive changes only.
`attach_media` is replaced, and `SystemInfo.decoder` is removed.

## Methods

| 1.1.0 | 2.0.0 |
|---|---|
| `attach_media(&self, take: &TakeId, path: &Path)` | `attach_source(&self, take: &TakeId, source: Arc<dyn AudioSource>) -> Result<Take>` |

`Arc<dyn AudioSource>` is `hindsight_audio::AudioSource`; the engine crate re-exports the trait and the types it needs, so a client can write its own source with `hindsight-core` and `hindsight-audio` alone.

`start_analysis(&self, take)` and every other method keep their signatures.

### `attach_source` behaviour (replaces `attach_media` behaviour)

- **Blocks** while the source prepares itself (for a file: copy, hash, probe). No engine-wide lock is held.
- The engine builds a `SourceContext` from `EngineConfig` (`max_media_bytes`, `max_media_seconds`) and the path `<work dir>/<take id>.media`, and calls `source.prepare`.
  It reads no audio.
- The take becomes `complete` only when `prepare` succeeds and the description is within the limits (the duration check is repeated by the engine for every kind of source).
- The engine keeps the source for the take's lifetime.
  Analysis and re-analysis open a stream from it.
  For a file source, each re-open verifies the stored copy (research R9).
- On any error the engine deletes `<take id>.media`, the take stays `receiving`, and `last_media_error` is set when the error is one of the six media failures.
  A later attempt may succeed.
- A source that is still capturing is refused with `SourceNotFinished`.
- The take's `media` record is built from the description (data-model.md, MediaInfo).
  For a file source it is identical to 1.1.0.

### Analysis behaviour

- The worker opens the stream, checks its format and every chunk, enforces the duration cap and the exact-length rule (research R8), and records the stream's decoder version in `versions.decoder`.
- Failures end the analysis as in the table in data-model.md.
  New analysis reason codes: `source_failed` (outcome `not_analysable`, nothing partial kept) and `stored_copy_changed` (state `failed`, earlier results untouched).
  Existing codes are unchanged, including `decode_error`.

## Types

- `MediaInfo`: `stored_path`, `size_bytes`, `sha256` and `audio_track` become nullable; `source_path` is the source's label.
  JSON for file sources is unchanged.
- `SystemInfo`: `decoder` is removed.
  `hindsight info` and `hindsight run` still print a `decoder` object, added by the CLI from `hindsight_io::decoder_versions()`.
- `AudioTrack`, `SelectionReason`: defined in `hindsight-audio`, re-exported by the engine; shape unchanged.
- `Versions.decoder`: still a string, now the decoder version label reported by the opened stream.

## Errors

- New `ErrorKind::SourceNotFinished` (`source_not_finished`): "The source is still being captured; it can be attached after it ends."
  `ErrorKind::ALL` has 23 entries, and the schema's reason table and the `api_snapshot` test list it.
- Existing kinds keep their meaning; `attach_source` can return `NotFound`, `MediaAlreadyComplete`, `MediaInProgress`, `InvalidPath`, `UndecodableMedia`, `NoAudioTrack`, `TooLarge`, `TooLong`, `Interrupted`, `SourceChanged`, `SourceNotFinished`, `Internal`.

## Guarantees

- The silence rule gets one more line: the engine calls `AudioSource::open` only from its worker and only for a `complete` take, and `prepare` is specified to read no audio.
- The engine API names no multimedia library, and the engine's dependency list contains none (checked by `deps_audit`).

## CLI

No command-line change: the same commands, options, output and exit codes.
Internally `run_take` builds `FileSource::new(absolute(path))` and calls `attach_source`.

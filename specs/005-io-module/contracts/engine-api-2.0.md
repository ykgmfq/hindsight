# Contract delta: engine API 1.1.0 → 2.0.0

What changes in [`specs/001-headless-backend/contracts/engine-api.md`](../../001-headless-backend/contracts/engine-api.md) and `hindsight-types.schema.json`.
Everything not listed here is unchanged.

## Why a major version

The 1.x rule allows additive changes only.
`attach_media` is replaced, and `SystemInfo.decoder` is removed.

## Methods

| 1.1.0 | 2.0.0 |
|---|---|
| `attach_media(&self, take: &TakeId, path: &Path)` | `attach_source(&self, take: &TakeId, source: Arc<dyn AudioSource>) -> Result<Take>` |

`start_analysis(&self, take)` and every other method keep their signatures.

The behaviour of `attach_source` and of the analysis is in [engine-api.md](../../001-headless-backend/contracts/engine-api.md).
New analysis reason codes are `source_failed` and `stored_copy_changed`; existing codes are unchanged, including `decode_error`.

## Types

- `MediaInfo`: `stored_path`, `size_bytes`, `sha256` and `audio_track` become nullable; `source_path` is the source's label.
  JSON for file sources is unchanged.
- `SystemInfo`: `decoder` is removed.
  `hindsight info` and `hindsight run` still print a `decoder` object, added by the CLI from `hindsight_io::decoder_versions()`.
- `AudioTrack`, `SelectionReason`: defined in `hindsight-audio`, re-exported by the engine; shape unchanged.
- `Versions.decoder`: a string, the decoder version label reported by the opened stream.

## Errors

- New `ErrorKind::SourceNotFinished` (`source_not_finished`): "The source is still being captured; it can be attached after it ends."
  `ErrorKind::ALL`, the schema's reason table and the `api_snapshot` test list it.
- Existing kinds keep their meaning; `attach_source` can return `NotFound`, `MediaAlreadyComplete`, `MediaInProgress`, `InvalidPath`, `UndecodableMedia`, `NoAudioTrack`, `TooLarge`, `TooLong`, `Interrupted`, `SourceChanged`, `SourceNotFinished`, `Internal`.

## Guarantees

- The silence rule gets one more line: the engine calls `AudioSource::open` only from its worker and only for a `complete` take, and `prepare` is specified to read no audio.
- The engine API names no multimedia library, and the engine's dependency list contains none (checked by `deps_audit`).

## CLI

No command-line change: the same commands, options, output and exit codes.

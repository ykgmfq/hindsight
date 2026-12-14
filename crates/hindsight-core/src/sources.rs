//! What the engine does with an [`AudioSource`]: the per-take registry, the mapping of source
//! errors, and the guarded read of a stream into the one buffer the analysis needs.

use crate::error::{Error, ErrorKind};
use crate::types::{MediaInfo, TakeId};
use hindsight_audio::{
    AudioSource, AudioStream, SAMPLE_RATE, SEAM, SourceDescription, SourceError, SourceErrorKind,
    verify_chunk,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A take's source with what its description promised about its length.
#[derive(Clone)]
pub(crate) struct Registered {
    pub source: Arc<dyn AudioSource>,
    /// The exact length in samples, for a source that knows it.
    pub exact_samples: Option<u64>,
}

/// The source of every complete take, for the engine's lifetime.
#[derive(Default)]
pub(crate) struct Sources {
    by_take: Mutex<HashMap<TakeId, Registered>>,
}

impl Sources {
    /// Keep `source` for `take`.
    pub fn insert(&self, take: &TakeId, source: Arc<dyn AudioSource>, exact_samples: Option<u64>) {
        self.by_take
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(
                take.clone(),
                Registered {
                    source,
                    exact_samples,
                },
            );
    }

    /// The source of `take`, if it has one.
    pub fn get(&self, take: &TakeId) -> Option<Registered> {
        self.by_take
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(take)
            .cloned()
    }
}

/// The engine error for a source error raised while attaching.
pub(crate) fn attach_error(e: SourceError) -> Error {
    let kind = match e.kind {
        SourceErrorKind::InvalidPath => ErrorKind::InvalidPath,
        SourceErrorKind::TooLarge => ErrorKind::TooLarge,
        SourceErrorKind::TooLong => ErrorKind::TooLong,
        SourceErrorKind::SourceChanged => ErrorKind::SourceChanged,
        SourceErrorKind::Interrupted | SourceErrorKind::StreamFailed => ErrorKind::Interrupted,
        SourceErrorKind::UndecodableMedia => ErrorKind::UndecodableMedia,
        SourceErrorKind::NoAudioTrack => ErrorKind::NoAudioTrack,
        SourceErrorKind::StillCapturing => ErrorKind::SourceNotFinished,
        _ => ErrorKind::Internal,
    };
    Error::with_detail(kind, e.message, e.detail.unwrap_or(Value::Null))
}

/// How an analysis ends when its source fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ending {
    /// The take is kept and cannot be analysed, with this reason code and no result.
    NotAnalysable(&'static str),
    /// The analysis itself failed, with this code.
    Failed(&'static str),
}

/// The ending of an analysis whose source failed with `kind`.
pub(crate) fn ending(kind: SourceErrorKind) -> Ending {
    match kind {
        SourceErrorKind::TooLong => Ending::NotAnalysable("too_long"),
        SourceErrorKind::UndecodableMedia => Ending::NotAnalysable("decode_error"),
        SourceErrorKind::StoredCopyChanged => Ending::Failed("stored_copy_changed"),
        SourceErrorKind::StillCapturing
        | SourceErrorKind::Unavailable
        | SourceErrorKind::Internal => Ending::Failed("internal"),
        _ => Ending::NotAnalysable("source_failed"),
    }
}

/// The take's `media` record for a prepared source.
pub(crate) fn media_info(d: &SourceDescription) -> MediaInfo {
    MediaInfo {
        source_path: d.label.clone(),
        stored_path: d.stored.as_ref().map(|s| s.path.display().to_string()),
        size_bytes: d.stored.as_ref().map(|s| s.size_bytes),
        sha256: d.stored.as_ref().map(|s| s.sha256.clone()),
        container: d.container.clone(),
        duration_seconds: d.duration_seconds,
        has_video: d.has_video,
        audio_track_count: d.audio_track_count,
        audio_track: d.audio_track.clone(),
    }
}

/// Refuse a description longer than the limit, whatever kind of source made it.
pub(crate) fn check_duration(d: &SourceDescription, max_seconds: u32) -> Result<(), Error> {
    if d.duration_seconds > f64::from(max_seconds) {
        return Err(Error::with_detail(
            ErrorKind::TooLong,
            format!(
                "{} lasts {:.1} s, over the limit of {max_seconds} s",
                d.label, d.duration_seconds
            ),
            json!({
                "path": d.label,
                "duration_seconds": d.duration_seconds,
                "max_media_seconds": max_seconds,
            }),
        ));
    }
    Ok(())
}

/// What `read_samples` needs to know about the take besides the stream.
pub(crate) struct ReadPlan {
    /// The longest accepted audio, in seconds.
    pub max_seconds: u32,
    /// The description's duration, for pre-allocation and progress only.
    pub duration_hint: f64,
    /// The exact length the source promised, if it did.
    pub exact_samples: Option<u64>,
}

/// Read `stream` to the end into one buffer, applying the engine's guards.
///
/// Every chunk is verified, the format is compared with the seam, reading stops at the chunk
/// that would pass the duration cap, and a promised length must be met exactly.
/// `progress` receives the fraction of the announced duration read so far, in `[0, 1]`.
pub(crate) fn read_samples(
    stream: &mut dyn AudioStream,
    plan: &ReadPlan,
    progress: &mut dyn FnMut(f64),
) -> Result<Vec<f32>, SourceError> {
    let info = stream.info().clone();
    if info.format != SEAM {
        return Err(SourceError::format_mismatch(format!(
            "the stream delivers {:?}, not the seam format {SEAM:?}",
            info.format
        )));
    }
    let rate = f64::from(SAMPLE_RATE);
    let cap = u64::from(plan.max_seconds) * u64::from(SAMPLE_RATE);
    let expected = (plan.duration_hint.max(0.0) * rate) as usize;
    let mut samples: Vec<f32> = Vec::with_capacity(expected.min(cap as usize));
    while let Some(chunk) = stream.read()? {
        // Checked before the chunk is kept, so the last chunk of a stream cannot slip past the cap.
        if (samples.len() + chunk.len()) as u64 > cap {
            return Err(SourceError::too_long(format!(
                "the audio is longer than the limit of {} s",
                plan.max_seconds
            )));
        }
        verify_chunk(chunk)?;
        samples.extend_from_slice(chunk);
        if expected > 0 {
            progress((samples.len() as f64 / expected as f64).min(1.0));
        }
    }
    for promised in [plan.exact_samples, info.announced_samples]
        .into_iter()
        .flatten()
    {
        if samples.len() as u64 != promised {
            return Err(SourceError::stream_ended_early(format!(
                "the source delivered {} samples but announced {promised}",
                samples.len()
            )));
        }
    }
    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hindsight_audio::{MemorySource, SourceContext, SourceKind, StoredCopy};
    use std::path::PathBuf;

    /// Every `SourceErrorKind`, so that the mapping tables below cannot silently miss one.
    fn all_kinds() -> Vec<SourceErrorKind> {
        use SourceErrorKind::*;
        vec![
            InvalidPath,
            TooLarge,
            TooLong,
            SourceChanged,
            Interrupted,
            UndecodableMedia,
            NoAudioTrack,
            StreamFailed,
            StreamEndedEarly,
            FormatMismatch,
            StoredCopyChanged,
            StillCapturing,
            Unavailable,
            Internal,
        ]
    }

    #[test]
    fn every_source_error_kind_has_its_attach_error() {
        use ErrorKind as E;
        use SourceErrorKind as S;
        let table = [
            (S::InvalidPath, E::InvalidPath),
            (S::TooLarge, E::TooLarge),
            (S::TooLong, E::TooLong),
            (S::SourceChanged, E::SourceChanged),
            (S::Interrupted, E::Interrupted),
            (S::UndecodableMedia, E::UndecodableMedia),
            (S::NoAudioTrack, E::NoAudioTrack),
            (S::StreamFailed, E::Interrupted),
            (S::StreamEndedEarly, E::Internal),
            (S::FormatMismatch, E::Internal),
            (S::StoredCopyChanged, E::Internal),
            (S::StillCapturing, E::SourceNotFinished),
            (S::Unavailable, E::Internal),
            (S::Internal, E::Internal),
        ];
        assert_eq!(table.len(), all_kinds().len());
        for (s, e) in table {
            let err = attach_error(SourceError::with_detail(s, "msg", json!({"a": 1})));
            assert_eq!(err.kind, e, "{s:?}");
            assert_eq!(err.message, "msg");
            assert_eq!(err.detail, json!({"a": 1}));
        }
        assert_eq!(attach_error(SourceError::internal("x")).detail, Value::Null);
    }

    #[test]
    fn every_source_error_kind_has_its_ending() {
        use Ending::*;
        use SourceErrorKind as S;
        let table = [
            (S::InvalidPath, NotAnalysable("source_failed")),
            (S::TooLarge, NotAnalysable("source_failed")),
            (S::TooLong, NotAnalysable("too_long")),
            (S::SourceChanged, NotAnalysable("source_failed")),
            (S::Interrupted, NotAnalysable("source_failed")),
            (S::UndecodableMedia, NotAnalysable("decode_error")),
            (S::NoAudioTrack, NotAnalysable("source_failed")),
            (S::StreamFailed, NotAnalysable("source_failed")),
            (S::StreamEndedEarly, NotAnalysable("source_failed")),
            (S::FormatMismatch, NotAnalysable("source_failed")),
            (S::StoredCopyChanged, Failed("stored_copy_changed")),
            (S::StillCapturing, Failed("internal")),
            (S::Unavailable, Failed("internal")),
            (S::Internal, Failed("internal")),
        ];
        assert_eq!(table.len(), all_kinds().len());
        for (s, e) in table {
            assert_eq!(ending(s), e, "{s:?}");
        }
    }

    #[test]
    fn media_info_of_a_memory_source_has_no_stored_copy() {
        let d = MemorySource::tone(220.0, 1.0)
            .prepare(&SourceContext {
                limits: hindsight_audio::Limits {
                    max_bytes: 1,
                    max_seconds: 10,
                },
                store_path: PathBuf::from("/nonexistent"),
            })
            .unwrap();
        let m = media_info(&d);
        assert_eq!(m.container, "memory");
        assert!(m.stored_path.is_none() && m.size_bytes.is_none() && m.sha256.is_none());
        assert!(m.audio_track.is_none());
    }

    #[test]
    fn media_info_of_a_stored_copy_carries_its_facts() {
        let d = SourceDescription {
            kind: SourceKind::File,
            label: "/a/b.flac".into(),
            container: "flac".into(),
            duration_seconds: 2.0,
            exact_samples: None,
            has_video: false,
            audio_track_count: 1,
            audio_track: None,
            stored: Some(StoredCopy {
                path: PathBuf::from("/w/t.media"),
                size_bytes: 7,
                sha256: "ab".into(),
            }),
        };
        let m = media_info(&d);
        assert_eq!(m.source_path, "/a/b.flac");
        assert_eq!(m.stored_path.as_deref(), Some("/w/t.media"));
        assert_eq!((m.size_bytes, m.sha256.as_deref()), (Some(7), Some("ab")));
    }

    #[test]
    fn the_engine_repeats_the_duration_check() {
        let mut d = SourceDescription {
            kind: SourceKind::Memory,
            label: "memory".into(),
            container: "memory".into(),
            duration_seconds: 10.0,
            exact_samples: None,
            has_video: false,
            audio_track_count: 0,
            audio_track: None,
            stored: None,
        };
        assert!(check_duration(&d, 10).is_ok());
        d.duration_seconds = 10.5;
        assert_eq!(check_duration(&d, 10).unwrap_err().kind, ErrorKind::TooLong);
    }

    /// A read plan with the given cap, duration hint and promised length.
    fn plan(max_seconds: u32, hint: f64, exact: Option<u64>) -> ReadPlan {
        ReadPlan {
            max_seconds,
            duration_hint: hint,
            exact_samples: exact,
        }
    }

    #[test]
    fn a_whole_stream_is_read_with_rising_progress() {
        let s = MemorySource::tone(220.0, 1.0);
        let mut stream = s.open().unwrap();
        let mut seen = Vec::new();
        let v = read_samples(&mut *stream, &plan(10, 1.0, Some(22_050)), &mut |f| {
            seen.push(f)
        })
        .unwrap();
        assert_eq!(v.len(), 22_050);
        assert!(seen.windows(2).all(|w| w[0] <= w[1]));
        assert!((seen.last().unwrap() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_stream_that_fails_keeps_its_error() {
        let s = MemorySource::tone(220.0, 1.0).then_fail_at(5_000, "the device went away");
        let mut stream = s.open().unwrap();
        let e = read_samples(&mut *stream, &plan(10, 1.0, None), &mut |_| {}).unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::StreamFailed);
        assert!(e.message.contains("device went away"));
    }

    #[test]
    fn a_stream_that_ends_early_is_refused() {
        let s = MemorySource::tone(220.0, 1.0).then_end_at(10_000);
        let mut stream = s.open().unwrap();
        let e = read_samples(&mut *stream, &plan(10, 1.0, Some(22_050)), &mut |_| {}).unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::StreamEndedEarly);
    }

    #[test]
    fn a_stream_over_the_cap_is_refused() {
        let s = MemorySource::tone(220.0, 3.0);
        let mut stream = s.open().unwrap();
        let e = read_samples(&mut *stream, &plan(1, 3.0, None), &mut |_| {}).unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::TooLong);
    }

    #[test]
    fn a_last_chunk_that_passes_the_cap_is_refused() {
        let cap = SAMPLE_RATE as usize;
        let s = MemorySource::from_samples(vec![0.1; cap + 1]);
        let mut stream = s.open().unwrap();
        let e = read_samples(&mut *stream, &plan(1, 1.0, None), &mut |_| {}).unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::TooLong);
        let s = MemorySource::from_samples(vec![0.1; cap]);
        let mut stream = s.open().unwrap();
        assert!(read_samples(&mut *stream, &plan(1, 1.0, None), &mut |_| {}).is_ok());
    }

    #[test]
    fn a_non_finite_sample_is_refused() {
        let mut samples = vec![0.1_f32; 5_000];
        samples[4_000] = f32::NAN;
        let s = MemorySource::from_samples(samples);
        let mut stream = s.open().unwrap();
        let e = read_samples(&mut *stream, &plan(10, 0.2, None), &mut |_| {}).unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::FormatMismatch);
    }
}

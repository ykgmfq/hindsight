//! Whatever goes wrong inside a source ends the analysis with a verdict that names the cause,
//! and never leaves a partial result or notes behind.
mod support;

use hindsight_audio::{
    AudioSource, AudioStream, MemorySource, SEAM, SeamFormat, SourceContext, SourceDescription,
    SourceKind, StreamInfo,
};
use hindsight_core::*;
use std::sync::Arc;
use support::*;

/// A source made of explicit chunks, so a test can shape what the stream delivers and what the
/// description promises independently of each other.
#[derive(Debug)]
struct Scripted {
    description_seconds: f64,
    exact_samples: Option<u64>,
    format: SeamFormat,
    announced: Option<u64>,
    chunks: Vec<Vec<f32>>,
}

impl Scripted {
    /// `seconds` of a steady tone, described honestly, in `chunk`-sample chunks.
    fn tone(seconds: f64, chunk: usize) -> Scripted {
        let n = (seconds * f64::from(SAMPLE_RATE)) as usize;
        let samples: Vec<f32> = (0..n)
            .map(|i| (0.5 * (0.0314 * i as f64).sin()) as f32)
            .collect();
        Scripted {
            description_seconds: seconds,
            exact_samples: Some(n as u64),
            format: SEAM,
            announced: Some(n as u64),
            chunks: samples.chunks(chunk).map(<[f32]>::to_vec).collect(),
        }
    }
}

/// The stream of a [`Scripted`] source: its chunks, one per `read`.
struct ScriptedStream {
    info: StreamInfo,
    chunks: std::vec::IntoIter<Vec<f32>>,
    current: Vec<f32>,
}

impl AudioStream for ScriptedStream {
    fn info(&self) -> &StreamInfo {
        &self.info
    }
    fn read(&mut self) -> Result<Option<&[f32]>, SourceError> {
        match self.chunks.next() {
            Some(c) => {
                self.current = c;
                Ok(Some(&self.current))
            }
            None => Ok(None),
        }
    }
}

impl AudioSource for Scripted {
    fn prepare(&self, _: &SourceContext) -> Result<SourceDescription, SourceError> {
        Ok(SourceDescription {
            kind: SourceKind::Memory,
            label: "scripted".into(),
            container: "memory".into(),
            duration_seconds: self.description_seconds,
            exact_samples: self.exact_samples,
            has_video: false,
            audio_track_count: 0,
            audio_track: None,
            stored: None,
        })
    }
    fn open(&self) -> Result<Box<dyn AudioStream>, SourceError> {
        Ok(Box::new(ScriptedStream {
            info: StreamInfo {
                format: self.format,
                decoder: "scripted".into(),
                announced_samples: self.announced,
            },
            chunks: self.chunks.clone().into_iter(),
            current: Vec::new(),
        }))
    }
    fn decoder_version(&self) -> String {
        "scripted".into()
    }
}

/// Attach `source`, analyse the take, and require the verdict `not_analysable` with `code`, no
/// result, and a take that is still usable.
fn assert_not_analysable(engine: &Engine, source: impl AudioSource + 'static, code: &str) {
    let score = import_hand(engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    engine.attach_source(&take.id, Arc::new(source)).unwrap();
    let queued = engine.start_analysis(&take.id).unwrap();
    let done = wait_for_analysis(engine, &queued.id);

    assert_eq!(done.state, AnalysisState::Succeeded, "{:?}", done.error);
    assert_eq!(done.outcome, Some(Outcome::NotAnalysable));
    let reason = done.outcome_reason.expect("a reason");
    assert_eq!(reason.code, code, "{}", reason.message);
    assert!(!reason.message.is_empty());
    assert!(done.error.is_none());
    assert!(done.result.is_none(), "no notes may be stored");
    let listed = engine.analyses(&take.id).unwrap();
    assert!(listed.iter().all(|a| a.result.is_none()));
    let again = engine.analysis(&queued.id).unwrap();
    assert!(again.result.is_none(), "no notes may be stored");
    assert_eq!(engine.take(&take.id).unwrap().state, TakeState::Analysed);
}

/// An engine that refuses media longer than `max_media_seconds`.
fn engine_with_limit(max_media_seconds: u32) -> Engine {
    Engine::new(EngineConfig {
        max_media_seconds,
        ..EngineConfig::default()
    })
    .unwrap()
}

#[test]
fn a_source_that_fails_after_some_samples_is_not_analysable() {
    let source = MemorySource::tone(220.0, 3.0).then_fail_at(10_000, "the device went away");
    assert_not_analysable(&test_engine(), source, "source_failed");
}

#[test]
fn the_message_of_a_failing_source_reaches_the_verdict() {
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    let source = MemorySource::tone(220.0, 3.0).then_fail_at(30_000, "the device went away");
    engine.attach_source(&take.id, Arc::new(source)).unwrap();
    let queued = engine.start_analysis(&take.id).unwrap();
    let done = wait_for_analysis(&engine, &queued.id);
    assert!(
        done.outcome_reason
            .unwrap()
            .message
            .contains("the device went away")
    );
}

#[test]
fn a_source_that_ends_before_its_announced_length_is_not_analysable() {
    let source = MemorySource::tone(220.0, 3.0).then_end_at(20_000);
    assert_not_analysable(&test_engine(), source, "source_failed");
}

#[test]
fn a_stream_one_sample_short_of_its_promise_is_not_analysable() {
    let mut source = Scripted::tone(3.0, 4096);
    source.chunks.last_mut().unwrap().pop();
    assert_not_analysable(&test_engine(), source, "source_failed");
}

#[test]
fn a_stream_one_sample_over_its_promise_is_not_analysable() {
    let mut source = Scripted::tone(3.0, 4096);
    source.chunks.last_mut().unwrap().push(0.1);
    assert_not_analysable(&test_engine(), source, "source_failed");
}

#[test]
fn a_stream_longer_than_the_limit_is_not_analysable_as_too_long() {
    // The description promises 1 s of a 2 s limit, and the stream delivers 3 s.
    let mut source = Scripted::tone(3.0, 4096);
    source.description_seconds = 1.0;
    source.exact_samples = None;
    source.announced = None;
    assert_not_analysable(&engine_with_limit(2), source, "too_long");
}

#[test]
fn a_stream_barely_over_the_limit_in_its_last_chunk_is_still_too_long() {
    // One chunk takes the stream past the cap, and the stream ends right after it.
    let limit_samples = 2 * SAMPLE_RATE as usize;
    let mut source = Scripted::tone(2.0, limit_samples);
    source.chunks[0].push(0.1);
    source.description_seconds = 1.0;
    source.exact_samples = None;
    source.announced = None;
    assert_not_analysable(&engine_with_limit(2), source, "too_long");
}

#[test]
fn a_stream_of_exactly_the_limit_is_accepted() {
    let engine = engine_with_limit(3);
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    let source = Scripted::tone(3.0, 4096);
    engine.attach_source(&take.id, Arc::new(source)).unwrap();
    let queued = engine.start_analysis(&take.id).unwrap();
    let done = wait_for_analysis(&engine, &queued.id);
    assert_ne!(
        done.outcome_reason.as_ref().map(|r| r.code.as_str()),
        Some("too_long")
    );
}

#[test]
fn a_description_over_the_limit_is_refused_at_attach() {
    let engine = engine_with_limit(2);
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    let e = engine
        .attach_source(&take.id, Arc::new(MemorySource::tone(220.0, 3.0)))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::TooLong);
    assert_eq!(engine.take(&take.id).unwrap().state, TakeState::Receiving);
}

#[test]
fn a_stream_in_the_wrong_format_is_not_analysable() {
    for format in [
        SeamFormat {
            sample_rate: 44_100,
            ..SEAM
        },
        SeamFormat {
            channels: 2,
            ..SEAM
        },
    ] {
        let mut source = Scripted::tone(3.0, 4096);
        source.format = format;
        assert_not_analysable(&test_engine(), source, "source_failed");
    }
}

#[test]
fn a_non_finite_sample_is_not_analysable() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut source = Scripted::tone(3.0, 4096);
        source.chunks[5][100] = bad;
        assert_not_analysable(&test_engine(), source, "source_failed");
    }
}

#[test]
fn an_empty_chunk_is_not_analysable() {
    let mut source = Scripted::tone(3.0, 4096);
    source.chunks.insert(3, Vec::new());
    assert_not_analysable(&test_engine(), source, "source_failed");
}

#[test]
fn a_take_whose_source_refuses_prepare_stays_receiving_with_the_mapped_error() {
    let table = [
        (SourceError::interrupted("cut off"), ErrorKind::Interrupted),
        (SourceError::stream_failed("lost"), ErrorKind::Interrupted),
        (SourceError::too_long("long"), ErrorKind::TooLong),
        (SourceError::internal("bug"), ErrorKind::Internal),
        (
            SourceError::still_capturing("recording"),
            ErrorKind::SourceNotFinished,
        ),
    ];
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    for (error, kind) in table {
        let take = engine.create_take(&score.id, None).unwrap();
        let e = engine
            .attach_source(&take.id, Arc::new(MemorySource::refusing(error)))
            .unwrap_err();
        assert_eq!(e.kind, kind);
        let take = engine.take(&take.id).unwrap();
        assert_eq!(take.state, TakeState::Receiving);
        assert!(take.media.is_none() && !take.media_in_progress);
        // The silence rule: nothing is analysable without a complete take.
        assert_eq!(
            engine.start_analysis(&take.id).unwrap_err().kind,
            ErrorKind::TakeNotComplete
        );
    }
}

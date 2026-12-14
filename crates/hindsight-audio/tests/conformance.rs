//! The checks an author of a source runs on it, applied to `MemorySource` and to deliberately
//! broken streams.

use hindsight_audio::*;

/// A stream that serves fixed chunks in an arbitrary format.
struct Scripted {
    info: StreamInfo,
    chunks: Vec<Vec<f32>>,
    next: usize,
}

impl Scripted {
    /// A seam-format stream that announces `announced` samples and serves `chunks` as given.
    fn seam(announced: Option<u64>, chunks: Vec<Vec<f32>>) -> Scripted {
        Scripted {
            info: StreamInfo {
                format: SEAM,
                decoder: "test".into(),
                announced_samples: announced,
            },
            chunks,
            next: 0,
        }
    }
}

impl AudioStream for Scripted {
    fn info(&self) -> &StreamInfo {
        &self.info
    }
    fn read(&mut self) -> Result<Option<&[f32]>, SourceError> {
        let chunk = self.chunks.get(self.next);
        self.next += 1;
        Ok(chunk.map(Vec::as_slice))
    }
}

/// A context whose limits never apply and whose store path is never written.
fn ctx() -> SourceContext {
    SourceContext {
        limits: Limits {
            max_bytes: u64::MAX,
            max_seconds: 3600,
        },
        store_path: std::env::temp_dir().join("unused.media"),
    }
}

/// Every sample of `stream`, concatenated.
fn drain(stream: &mut dyn AudioStream) -> Vec<f32> {
    let mut all = Vec::new();
    while let Some(c) = stream.read().unwrap() {
        all.extend_from_slice(c);
    }
    all
}

#[test]
fn a_memory_source_passes_verify_stream() {
    let source = MemorySource::tone(220.0, 1.5);
    let n = verify_stream(&mut *source.open().unwrap()).unwrap();
    assert_eq!(n, 33_075);
}

#[test]
fn the_description_of_a_memory_source_has_no_file_facts() {
    let d = MemorySource::tone(220.0, 2.0).prepare(&ctx()).unwrap();
    assert_eq!(d.kind, SourceKind::Memory);
    assert_eq!(d.container, "memory");
    assert_eq!(d.exact_samples, Some(44_100));
    assert!((d.duration_seconds - 2.0).abs() < 1e-9);
    assert!(d.stored.is_none() && d.audio_track.is_none());
    assert_eq!(MemorySource::tone(1.0, 1.0).decoder_version(), "none");
}

#[test]
fn a_tone_has_amplitude_one_half() {
    let source = MemorySource::tone(220.0, 0.5);
    let samples = drain(&mut *source.open().unwrap());
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!((peak - 0.5).abs() < 0.01, "{peak}");
}

#[test]
fn two_opens_return_identical_samples() {
    let source = MemorySource::tone(330.0, 1.0);
    let a = drain(&mut *source.open().unwrap());
    let b = drain(&mut *source.open().unwrap());
    assert!(!a.is_empty());
    assert_eq!(a, b);
}

#[test]
fn chunks_are_never_empty() {
    let source = MemorySource::tone(330.0, 1.0);
    let mut stream = source.open().unwrap();
    while let Some(c) = stream.read().unwrap() {
        assert!(!c.is_empty());
    }
}

#[test]
fn another_format_is_rejected() {
    let mut s = Scripted::seam(None, vec![vec![0.0; 10]]);
    s.info.format.sample_rate = 44_100;
    let e = verify_stream(&mut s).unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::FormatMismatch);
    let mut s = Scripted::seam(None, vec![vec![0.0; 10]]);
    s.info.format.channels = 2;
    assert!(verify_stream(&mut s).is_err());
}

#[test]
fn a_bad_chunk_is_rejected() {
    for chunk in [vec![0.0, f32::NAN], vec![f32::INFINITY], vec![]] {
        let mut s = Scripted::seam(None, vec![vec![0.0; 4], chunk]);
        let e = verify_stream(&mut s).unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::FormatMismatch);
    }
}

#[test]
fn an_early_end_is_stream_ended_early() {
    let source = MemorySource::tone(220.0, 1.0).then_end_at(1000);
    let e = verify_stream(&mut *source.open().unwrap()).unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::StreamEndedEarly);
    assert!(e.message.contains("1000"), "{}", e.message);
}

#[test]
fn an_overlong_end_is_rejected() {
    let mut s = Scripted::seam(Some(10), vec![vec![0.0; 6], vec![0.0; 6]]);
    let e = verify_stream(&mut s).unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::FormatMismatch);
}

#[test]
fn a_stream_without_an_announced_length_may_have_any_length() {
    let mut s = Scripted::seam(None, vec![vec![0.0; 3]]);
    assert_eq!(verify_stream(&mut s).unwrap(), 3);
}

#[test]
fn then_fail_at_yields_stream_failed_after_exactly_that_sample() {
    let source = MemorySource::tone(220.0, 1.0).then_fail_at(5000, "the disk went away");
    let mut stream = source.open().unwrap();
    let mut got = 0usize;
    let error = loop {
        match stream.read() {
            Ok(Some(c)) => got += c.len(),
            Ok(None) => panic!("the stream ended without failing"),
            Err(e) => break e,
        }
    };
    assert_eq!(got, 5000);
    assert_eq!(error.kind, SourceErrorKind::StreamFailed);
    assert!(error.message.contains("the disk went away"));
    assert!(stream.read().is_err(), "a failed stream stays failed");
}

#[test]
fn a_refusing_source_refuses_prepare_and_open() {
    let source = MemorySource::refusing(SourceError::no_audio_track("nothing to hear"));
    assert_eq!(
        source.prepare(&ctx()).unwrap_err().kind,
        SourceErrorKind::NoAudioTrack
    );
    assert_eq!(
        source.open().err().unwrap().kind,
        SourceErrorKind::NoAudioTrack
    );
}

#[test]
fn a_prepare_delay_is_observable() {
    let delay = std::time::Duration::from_millis(60);
    let source = MemorySource::tone(220.0, 0.1).with_prepare_delay(delay);
    let t = std::time::Instant::now();
    source.prepare(&ctx()).unwrap();
    assert!(t.elapsed() >= delay);
}

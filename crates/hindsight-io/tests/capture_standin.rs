//! A test-only capture backend proves that the interface carries a take from a device in another
//! format to the engine's analysis without any change to the engine.
//!
//! No audio device is involved: the backend plays back samples held in memory.
mod support;

use hindsight_core::*;
use hindsight_io::{
    AudioSource, CaptureSource, CaptureState, FileSource, Limits, SAMPLE_RATE, SourceContext,
    SourceErrorKind, verify_stream,
};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use support::standin::{Fault, Probe, StandIn};
use support::*;

/// Wait until `condition` holds, or panic.
fn wait_until(what: &str, condition: impl Fn() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Begin, wait until the backend has played everything, and end.
fn record(source: &CaptureSource, probe: &Probe) {
    source.begin().expect("begin");
    wait_until("the backend to deliver", || {
        probe.delivered_all.load(Ordering::SeqCst)
    });
    source.end().expect("end");
}

/// A context with a generous byte limit, `max_seconds`, and a store path that is never written.
fn context(max_seconds: u32) -> SourceContext {
    SourceContext {
        limits: Limits {
            max_bytes: 1 << 30,
            max_seconds,
        },
        store_path: std::env::temp_dir().join("never-written.media"),
    }
}

/// An engine with a scale imported and a take created for it.
fn engine_with_take() -> (Engine, Take) {
    let engine = test_engine();
    let score = import_hand(&engine, "scale_g_major.musicxml");
    let take = engine.create_take(&score.id, None).unwrap();
    (engine, take)
}

/// The scale fixture as the seam's samples, played back by the stand-in at 44.1 kHz in stereo.
fn scale_as_a_device_would_hear_it() -> StandIn {
    let source = FileSource::new(media_fixture("scale_g_major.m4a"));
    let dir = tempfile::tempdir().unwrap();
    source
        .prepare(&SourceContext {
            limits: Limits {
                max_bytes: 1 << 30,
                max_seconds: 600,
            },
            store_path: dir.path().join("scale.media"),
        })
        .unwrap();
    let seam = read_all(&source).unwrap();
    // Holding every sample twice doubles the rate without adding content
    // below the seam's Nyquist limit.
    let mono = seam.iter().flat_map(|&s| [s, s]).collect();
    StandIn::new(mono, SAMPLE_RATE * 2, 2)
}

// ---- through the engine like a file ------------------------------------------------------------

#[test]
fn a_captured_take_is_analysed_like_a_file_with_no_engine_change() {
    let (engine, file_take) = engine_with_take();
    engine
        .attach_file(&file_take.id, &media_fixture("scale_g_major.m4a"))
        .unwrap();
    let from_file = run_analysis(&engine, &file_take.id);

    let capture_take = engine.create_take(&file_take.score_id, None).unwrap();
    let backend = scale_as_a_device_would_hear_it();
    let probe = backend.probe();
    let source = Arc::new(CaptureSource::new(Box::new(backend)));
    assert_eq!(source.state(), CaptureState::Idle);
    record(&source, &probe);
    assert_eq!(source.state(), CaptureState::Ended);

    let attached = engine
        .attach_source(&capture_take.id, source.clone())
        .unwrap();
    assert_eq!(attached.state, TakeState::Complete);
    let media = attached.media.as_ref().expect("media after attach");
    assert_eq!(media.container, "capture");
    assert!(media.stored_path.is_none() && media.sha256.is_none());
    assert_serialises_valid("Take", &attached);

    let from_capture = run_analysis(&engine, &capture_take.id);
    assert_eq!(from_capture.state, AnalysisState::Succeeded);
    assert_eq!(from_file.outcome, Some(Outcome::Analysed));
    assert_eq!(from_capture.outcome, from_file.outcome);
    assert_serialises_valid("Analysis", &from_capture);
}

// ---- the seam format after conversion ----------------------------------------------------------

#[test]
fn the_stream_of_a_capture_is_in_the_seam_format_and_repeatable() {
    let backend = StandIn::tone(440.0, 1.0);
    let probe = backend.probe();
    let source = CaptureSource::new(Box::new(backend));
    record(&source, &probe);

    let described = source.prepare(&context(60)).unwrap();
    assert_eq!(described.container, "capture");
    assert!(described.stored.is_none());
    let samples = described
        .exact_samples
        .expect("a recording knows its length");
    assert!(
        (i64::try_from(samples).unwrap() - i64::from(SAMPLE_RATE)).abs() <= 8,
        "one second of audio is about {SAMPLE_RATE} samples, got {samples}"
    );

    assert_eq!(
        verify_stream(&mut *source.open().unwrap()).unwrap(),
        samples
    );
    let first = read_all(&source).unwrap();
    assert_eq!(
        first,
        read_all(&source).unwrap(),
        "every stream starts from the beginning"
    );
    let hz = zero_crossing_hz(&first[200..first.len() - 200]);
    assert!(
        (hz - 440.0).abs() < 5.0,
        "the tone keeps its pitch: {hz} Hz"
    );
    assert!(!source.decoder_version().is_empty());
}

#[test]
fn a_capture_longer_than_the_limit_is_too_long() {
    let backend = StandIn::tone(440.0, 2.0);
    let probe = backend.probe();
    let source = CaptureSource::new(Box::new(backend));
    record(&source, &probe);
    assert_eq!(
        source.prepare(&context(1)).unwrap_err().kind,
        SourceErrorKind::TooLong
    );
    assert!(source.prepare(&context(2)).is_ok());
}

// ---- silence while capturing -------------------------------------------------------------------

#[test]
fn nothing_is_available_before_end() {
    let (engine, take) = engine_with_take();
    let backend = StandIn::tone(440.0, 1.0);
    let probe = backend.probe();
    let source = Arc::new(CaptureSource::new(Box::new(backend)));
    assert_eq!(
        probe.starts.load(Ordering::SeqCst),
        0,
        "new() opens nothing"
    );

    let refuse_everything = |phase: &str| {
        let e = source.prepare(&context(60)).unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::StillCapturing, "{phase}: {e}");
        let e = source.open().map(|_| ()).unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::StillCapturing, "{phase}: {e}");
        let e = engine.attach_source(&take.id, source.clone()).unwrap_err();
        assert_eq!(e.kind, ErrorKind::SourceNotFinished, "{phase}: {e}");
        let t = engine.take(&take.id).unwrap();
        assert_eq!(t.state, TakeState::Receiving, "{phase}");
        assert!(t.media.is_none() && t.analysis_ids.is_empty(), "{phase}");
        assert!(!t.media_in_progress, "{phase}");
        assert!(t.last_media_error.is_none(), "{phase}");
        assert!(engine.start_analysis(&take.id).is_err(), "{phase}");
    };

    assert_eq!(source.state(), CaptureState::Idle);
    refuse_everything("idle");

    source.begin().unwrap();
    assert_eq!(source.state(), CaptureState::Capturing);
    wait_until("the backend to deliver", || {
        probe.delivered_all.load(Ordering::SeqCst)
    });
    refuse_everything("capturing, with samples already recorded");

    source.end().unwrap();
    assert!(
        probe.stopped.load(Ordering::SeqCst),
        "end stops the session"
    );
    let attached = engine.attach_source(&take.id, source.clone()).unwrap();
    assert_eq!(attached.state, TakeState::Complete);
}

#[test]
fn the_lifecycle_refuses_a_second_begin_and_an_end_before_begin() {
    let backend = StandIn::tone(440.0, 0.2);
    let probe = backend.probe();
    let source = CaptureSource::new(Box::new(backend));

    let e = source.end().unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::Internal, "{e}");
    assert_eq!(source.state(), CaptureState::Idle);

    source.begin().unwrap();
    let e = source.begin().unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::Internal, "{e}");
    assert_eq!(probe.starts.load(Ordering::SeqCst), 1);
    assert_eq!(source.state(), CaptureState::Capturing);

    source.end().unwrap();
    let e = source.begin().unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::Internal, "{e}");
    let e = source.end().unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::Internal, "{e}");
    assert_eq!(source.state(), CaptureState::Ended);
}

// ---- a device that fails -----------------------------------------------------------------------

#[test]
fn a_backend_that_fails_mid_capture_never_yields_a_complete_take() {
    let (engine, take) = engine_with_take();
    let backend = StandIn::tone(440.0, 1.0).with_fault(Fault::FailAfterBlocks(5));
    let source = Arc::new(CaptureSource::new(Box::new(backend)));
    source.begin().unwrap();
    wait_until("the failure to show", || {
        source.state() == CaptureState::Failed
    });

    let e = source.end().unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::StreamFailed, "{e}");
    assert!(e.message.contains("unplugged"), "{}", e.message);
    assert_eq!(source.state(), CaptureState::Failed);

    for e in [
        source.prepare(&context(60)).unwrap_err(),
        source.open().map(|_| ()).unwrap_err(),
    ] {
        assert_eq!(e.kind, SourceErrorKind::StreamFailed, "{e}");
        assert!(e.message.contains("unplugged"), "{}", e.message);
    }

    let e = engine.attach_source(&take.id, source).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Interrupted, "{e}");
    let t = engine.take(&take.id).unwrap();
    assert_eq!(t.state, TakeState::Receiving);
    assert!(t.media.is_none() && t.completed_at.is_none());
    assert!(engine.start_analysis(&take.id).is_err());
}

#[test]
fn a_backend_that_ends_by_itself_is_a_failure() {
    let backend = StandIn::tone(440.0, 1.0).with_fault(Fault::EndByItself);
    let source = CaptureSource::new(Box::new(backend));
    source.begin().unwrap();
    wait_until("the failure to show", || {
        source.state() == CaptureState::Failed
    });
    assert_eq!(
        source.prepare(&context(60)).unwrap_err().kind,
        SourceErrorKind::StreamFailed
    );
}

#[test]
fn a_backend_that_cannot_start_leaves_failed() {
    let backend = StandIn::tone(440.0, 1.0).with_fault(Fault::FailToStart);
    let source = CaptureSource::new(Box::new(backend));
    let e = source.begin().unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::StreamFailed, "{e}");
    assert!(e.message.contains("blocked"), "{}", e.message);
    assert_eq!(source.state(), CaptureState::Failed);
    let e = source.prepare(&context(60)).unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::StreamFailed, "{e}");
}

#[test]
fn a_device_format_that_cannot_be_converted_is_a_failure() {
    for (rate, channels) in [(0, 2), (44_100, 0)] {
        let source = CaptureSource::new(Box::new(StandIn::new(vec![0.1; 4000], rate, channels)));
        let e = source.begin().unwrap_err();
        assert_eq!(e.kind, SourceErrorKind::StreamFailed, "{e}");
        assert_eq!(
            source.state(),
            CaptureState::Failed,
            "{rate} Hz, {channels} ch"
        );
    }
}

// ---- no platform backend -----------------------------------------------------------------------

#[test]
fn the_native_source_is_unavailable() {
    let e = CaptureSource::native().expect_err("no backend is delivered");
    assert_eq!(e.kind, SourceErrorKind::Unavailable);
}

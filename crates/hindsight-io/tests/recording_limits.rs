//! A recording that meets its limit, loses its input, cannot start or cannot be written.
//!
//! No audio device is involved: the stand-in of `tests/support` plays a tone from memory.
mod support;

use hindsight_io::{Recording, RecordingState, SAMPLE_RATE, SourceErrorKind, StopReason};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use support::standin::{Fault, StandIn};
use support::*;

/// One Opus frame (20 ms) at the seam rate.
const OPUS_FRAME_AT_SEAM: usize = SAMPLE_RATE as usize / 50;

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

/// The samples of a saved file, read back at the seam rate.
fn read_back(path: &std::path::Path) -> Vec<f32> {
    let prepared = prepare_file(path).expect("the file is a source");
    read_all(&prepared.source).expect("read back")
}

#[test]
fn the_limit_stops_the_recording_by_itself_and_the_file_holds_no_more() {
    // Three seconds are on offer; one is the limit.
    let backend = StandIn::tone(440.0, 3.0);
    let probe = backend.probe();
    let recording = Recording::with_backend(Box::new(backend), Some(1));
    recording.start().expect("start");
    wait_until("the limit to be noticed", || {
        recording.state() == RecordingState::Stopped(StopReason::LimitReached)
    });
    assert!(
        probe.stopped.load(Ordering::SeqCst),
        "the session was stopped"
    );
    recording
        .stop()
        .expect("stopping what stopped itself is fine");
    assert_eq!(
        recording.state(),
        RecordingState::Stopped(StopReason::LimitReached)
    );

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("limited.opus");
    recording.save_to(&path).expect("save");
    let heard = read_back(&path);
    let limit = SAMPLE_RATE as usize;
    assert!(
        heard.len() <= limit + OPUS_FRAME_AT_SEAM,
        "{} samples, over the limit of {limit}",
        heard.len()
    );
    assert!(
        heard.len() + OPUS_FRAME_AT_SEAM >= limit,
        "{} samples, far under the limit of {limit}",
        heard.len()
    );
}

#[test]
fn a_lost_input_leaves_failed_with_the_samples_that_save_to_writes() {
    // The tone is 1 s long; the input is lost after 5 blocks of 1000 frames at 44.1 kHz.
    let backend = StandIn::tone(440.0, 1.0).with_fault(Fault::FailAfterBlocks(5));
    let recording = Recording::with_backend(Box::new(backend), None);
    recording.start().expect("start");
    wait_until("the failure to show", || {
        matches!(recording.state(), RecordingState::Failed(..))
    });
    let RecordingState::Failed(e, has_audio) = recording.state() else {
        unreachable!()
    };
    assert_eq!(e.kind, SourceErrorKind::StreamFailed, "{e}");
    assert!(e.message.contains("unplugged"), "{}", e.message);
    assert!(has_audio);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("partial.opus");
    recording.save_to(&path).expect("save what was captured");
    assert_eq!(recording.state(), RecordingState::Saved);
    let heard = read_back(&path);
    let expected = 5 * 1000 * SAMPLE_RATE as usize / 44_100;
    assert!(
        heard.len().abs_diff(expected) <= OPUS_FRAME_AT_SEAM,
        "{} samples, about {expected} were captured",
        heard.len()
    );
}

#[test]
fn an_input_lost_before_any_audio_has_nothing_to_save() {
    let backend = StandIn::tone(440.0, 1.0).with_fault(Fault::FailAfterBlocks(0));
    let recording = Recording::with_backend(Box::new(backend), None);
    recording.start().expect("start");
    wait_until("the failure to show", || {
        matches!(recording.state(), RecordingState::Failed(..))
    });
    assert!(matches!(
        recording.state(),
        RecordingState::Failed(_, false)
    ));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nothing.opus");
    assert!(recording.save_to(&path).is_err());
    assert!(!path.exists());
    recording.discard().expect("discard");
    assert_eq!(recording.state(), RecordingState::Discarded);
}

#[test]
fn an_input_that_ends_by_itself_fails_the_recording() {
    let backend = StandIn::tone(440.0, 1.0).with_fault(Fault::EndByItself);
    let recording = Recording::with_backend(Box::new(backend), None);
    recording.start().expect("start");
    wait_until("the failure to show", || {
        matches!(recording.state(), RecordingState::Failed(..))
    });
    assert!(recording.stop().is_err());
}

#[test]
fn an_input_that_cannot_start_leaves_the_recording_idle() {
    let backend = StandIn::tone(440.0, 1.0).with_fault(Fault::FailToStart);
    let recording = Recording::with_backend(Box::new(backend), None);
    let e = recording.start().unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::StreamFailed, "{e}");
    assert!(e.message.contains("blocked"), "{}", e.message);
    assert_eq!(recording.state(), RecordingState::Idle);
}

#[test]
fn without_an_opus_encoder_start_refuses_before_any_input_opens() {
    let backend = StandIn::tone(440.0, 1.0);
    let probe = backend.probe();
    let recording = Recording::with_backend(Box::new(backend), None).without_opus_encoder();
    let e = recording.start().unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::Unavailable, "{e}");
    assert!(e.message.contains("Opus"), "{}", e.message);
    assert_eq!(
        probe.starts.load(Ordering::SeqCst),
        0,
        "no input was opened"
    );
    assert_eq!(recording.state(), RecordingState::Idle);
}

#[test]
fn a_failing_write_keeps_the_state_and_the_samples() {
    let backend = StandIn::tone(440.0, 1.0);
    let probe = backend.probe();
    let recording = Recording::with_backend(Box::new(backend), None);
    recording.start().expect("start");
    wait_until("the backend to deliver", || {
        probe.delivered_all.load(Ordering::SeqCst)
    });
    recording.stop().expect("stop");

    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("no-such-directory").join("take.opus");
    let e = recording.save_to(&gone).unwrap_err();
    assert_eq!(e.kind, SourceErrorKind::Internal, "{e}");
    assert!(e.message.contains("take.opus"), "{}", e.message);
    assert_eq!(
        recording.state(),
        RecordingState::Stopped(StopReason::Player)
    );

    let path = dir.path().join("take.opus");
    recording.save_to(&path).expect("save somewhere else");
    assert_eq!(recording.state(), RecordingState::Saved);
    let heard = read_back(&path);
    assert!(heard.len().abs_diff(SAMPLE_RATE as usize) <= OPUS_FRAME_AT_SEAM);
}

#[test]
fn a_failing_write_after_a_lost_input_returns_to_failed() {
    let backend = StandIn::tone(440.0, 1.0).with_fault(Fault::FailAfterBlocks(5));
    let recording = Recording::with_backend(Box::new(backend), None);
    recording.start().expect("start");
    wait_until("the failure to show", || {
        matches!(recording.state(), RecordingState::Failed(..))
    });
    let before = recording.state();

    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("no-such-directory").join("take.opus");
    assert!(recording.save_to(&gone).is_err());
    assert_eq!(recording.state(), before);
    recording
        .save_to(&dir.path().join("take.opus"))
        .expect("the samples are intact");
}
